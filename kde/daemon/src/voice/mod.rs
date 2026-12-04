//! `org.coucou.Voice1` through Hex (DESIGN.md 6.4; kde/work/voice.md).
//! Owner: Phase 1 worker "voice".
//!
//! Everything voice goes through Hex's command line (spike 5): a dictation is
//! `hex dictation start`, the user speaks, `hex dictation stop --print --json`
//! returns the text, and the daemon types it into a herdr pane without
//! submitting it (CONTRACT.md rule 9). Meetings are Hex's own recordings.
//!
//! Four jobs:
//!
//! * `hex` is the CLI behind one trait, plus the pure readers of its JSON;
//! * this file keeps what Hex cannot know (which target the daemon started) and
//!   polls status on the brief's schedule (2 s while something is happening or
//!   a UI asked recently, otherwise 30 s);
//! * `deliver` types a transcript into a pane (the herdr package's send-text is
//!   private to `Sessions1`, so this speaks the same socket call; see its doc);
//! * `iface` is `org.coucou.Voice1`, a thin adapter over this object.
//!
//! No transcript ever reaches a log or an error: errors carry Hex's code, and
//! `StateChanged` carries counts and states. Text leaves this module only in a
//! `StopDictation` reply (target `""` or `chat`), into the pane the user chose,
//! or in `Transcribed` for a file the user picked to transcribe.

mod deliver;
pub mod hex;
mod iface;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tokio::sync::Notify;
use zbus::object_server::SignalEmitter;

use crate::registry::Registry;

/// A dictation, a meeting or a transcription is under way: the UI should see
/// each step within a couple of seconds.
pub const FAST_POLL: Duration = Duration::from_secs(2);
/// Nothing is happening: one poll every half minute is enough to notice a
/// dictation the user started with Hex's own shortcut.
pub const SLOW_POLL: Duration = Duration::from_secs(30);
/// A UI that asked this recently keeps the fast poll, so the Voice page feels
/// live while it is open.
pub const UI_ATTENTION: Duration = Duration::from_secs(30);

/// The last states, kept so a test can look at what the bus would have heard.
const RECORDED: usize = 32;

/// Hex transcodes a file with the selected model; four at once is already more
/// than one person starts, and each is a model run. A UI bug must not turn into
/// a hundred of them.
pub const MAX_TRANSCRIPTIONS: usize = 4;

/// The running voice, so `Daemon1.Status` can report `hex.running` without
/// taking the whole object. Set once by [`start`].
static CURRENT: OnceLock<Arc<Voice>> = OnceLock::new();

/// Whether Hex answers now, for `Daemon1.Status` (`hex.running`). False before
/// the first poll, and false when Hex is stopped or missing.
// The companion's status JSON is the caller (see the report's diff); until that
// lands, nothing in the tree reads this.
pub fn hex_running() -> bool {
    CURRENT
        .get()
        .map(|voice| voice.lock().known.availability == hex::Availability::Running)
        .unwrap_or(false)
}

/// What can go wrong before it becomes a `org.coucou.Error.*` name
/// (CONTRACT.md, errors).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NotFound(String),
    // The caller check lives in `iface` and answers a bus error there; kept
    // with the contract's other names so this enum stays the whole set.
    #[allow(dead_code)]
    Refused(String),
    Invalid(String),
    Unavailable(String),
    // Part of the contract's error set; nothing here is stale by nature.
    #[allow(dead_code)]
    Stale(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Failure::NotFound(message)
            | Failure::Refused(message)
            | Failure::Invalid(message)
            | Failure::Unavailable(message)
            | Failure::Stale(message) => message,
        };
        f.write_str(message)
    }
}

type Result<T> = std::result::Result<T, Failure>;

/// Where a dictation's text goes when it stops. The target is the contract's
/// spelling: `""`, `chat`, `session:<id>`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Focus,
    Chat,
    Session(String),
}

impl Target {
    fn parse(raw: &str) -> Result<Target> {
        if raw.is_empty() {
            return Ok(Target::Focus);
        }
        if raw == "chat" {
            return Ok(Target::Chat);
        }
        if let Some(id) = raw.strip_prefix("session:") {
            if id.is_empty() {
                return Err(Failure::Invalid("session id is empty".into()));
            }
            return Ok(Target::Session(id.to_string()));
        }
        Err(Failure::Invalid(
            "target is \"\", \"chat\" or \"session:<id>\"".into(),
        ))
    }

    fn as_id(&self) -> String {
        match self {
            Target::Focus => String::new(),
            Target::Chat => "chat".to_string(),
            Target::Session(id) => format!("session:{id}"),
        }
    }
}

struct Dictation {
    target: Target,
}

/// The last answer from Hex, plus the model and shortcut from the last time it
/// was running: a stopped Hex must not wipe what the Voice page shows.
struct Known {
    availability: hex::Availability,
    capture: hex::Capture,
    model: String,
    shortcut: String,
    meeting: hex::Meeting,
    meeting_title: Option<String>,
    meeting_elapsed: Option<u64>,
}

impl Default for Known {
    fn default() -> Self {
        Known {
            availability: hex::Availability::Stopped,
            capture: hex::Capture::Idle,
            model: String::new(),
            shortcut: String::new(),
            meeting: hex::Meeting::Idle,
            meeting_title: None,
            meeting_elapsed: None,
        }
    }
}

impl Known {
    fn busy(&self) -> bool {
        self.capture.busy() || self.meeting.busy()
    }
}

#[derive(Default)]
struct Inner {
    dictation: Option<Dictation>,
    known: Known,
    last_ask: Option<Instant>,
}

pub struct Voice {
    hex: Arc<dyn hex::Hex>,
    registry: Arc<Registry>,
    link: deliver::Link,
    /// Absent in tests: the states are the same code path, only the signal is
    /// skipped.
    emitter: Option<SignalEmitter<'static>>,
    inner: Mutex<Inner>,
    /// Wakes the poll loop when a UI asks, so the next poll is now rather than
    /// at the end of a 30 s sleep.
    kick: Notify,
    /// The last status announced, so `StateChanged` only fires on a change.
    announced: Mutex<Option<String>>,
    /// The last announced states, for the tests.
    recorded: Mutex<Vec<String>>,
    /// Transcriptions Hex is running now. Shared with their tasks, which clear
    /// their id when the reply arrives.
    jobs: Arc<Mutex<HashSet<String>>>,
    /// Finished transcriptions waiting to be read by the UI that started them:
    /// job -> payload with the text. The signal carries no text (anyone on the
    /// session bus can listen); the text is fetched by a caller-checked call.
    results: Arc<Mutex<std::collections::HashMap<String, (std::time::Instant, String)>>>,
    next_job: AtomicU64,
    /// What each finished transcription would have signalled, for the tests.
    #[cfg(test)]
    transcribed: Arc<Mutex<Vec<(String, String)>>>,
}

impl Voice {
    fn with_emitter(
        hex: Arc<dyn hex::Hex>,
        registry: Arc<Registry>,
        link: deliver::Link,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Self {
        Voice {
            hex,
            registry,
            link,
            emitter,
            inner: Mutex::new(Inner::default()),
            kick: Notify::new(),
            announced: Mutex::new(None),
            recorded: Mutex::new(Vec::new()),
            jobs: Arc::new(Mutex::new(HashSet::new())),
            results: Arc::new(Mutex::new(std::collections::HashMap::new())),
            next_job: AtomicU64::new(0),
            #[cfg(test)]
            transcribed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// No bus and a socket the test owns: nothing here can reach the user's
    /// Hex, herdr or session bus.
    #[cfg(test)]
    pub fn new(hex: Arc<dyn hex::Hex>, registry: Arc<Registry>, link: deliver::Link) -> Arc<Self> {
        Arc::new(Voice::with_emitter(hex, registry, link, None))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Test-only window into what `StateChanged` carried.
    #[cfg(test)]
    pub(crate) fn emissions(&self) -> Vec<String> {
        self.recorded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Test-only window into what `Transcribed` carried.
    #[cfg(test)]
    pub(crate) fn transcribed(&self) -> Vec<(String, String)> {
        self.transcribed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    // ── Status and polling ────────────────────────────────────────────────────

    /// Marks that a UI is looking, and asks the poll loop to refresh now.
    fn note_ask(&self) {
        self.kick.notify_one();
        let mut inner = self.lock();
        inner.last_ask = Some(Instant::now());
    }

    /// The contract's VoiceStatus (CONTRACT.md). Never carries transcript text.
    pub fn status_json(&self) -> String {
        let inner = self.lock();
        let target = inner
            .dictation
            .as_ref()
            .map(|dictation| dictation.target.as_id())
            .unwrap_or_default();
        json!({
            "hex": inner.known.availability.as_str(),
            "state": inner.known.capture.as_str(),
            "target": target,
            "model": &inner.known.model,
            "shortcut": &inner.known.shortcut,
            "meeting": {
                "state": inner.known.meeting.as_str(),
                "title": &inner.known.meeting_title,
                "elapsedSeconds": inner.known.meeting_elapsed,
            },
        })
        .to_string()
    }

    /// A fresh `hex status`, recorded and announced. A UI calling `Status` gets
    /// an answer from Hex itself, not from a cache up to 30 s old.
    pub async fn status(&self) -> String {
        self.note_ask();
        self.poll().await;
        self.status_json()
    }

    async fn probe(&self) -> hex::Status {
        match self.hex.run(vec!["status".into(), "--json".into()]).await {
            Ok(output) => hex::parse_status(&output),
            Err(hex::Error::Missing) => hex::Status::down(hex::Availability::Missing),
            Err(error) => {
                // The kind only: Hex's stderr could quote the user.
                eprintln!("voice: hex status failed: {error}");
                hex::Status::down(hex::Availability::Stopped)
            }
        }
    }

    async fn poll(&self) {
        let status = self.probe().await;
        self.store(&status);
        self.publish().await;
    }

    fn store(&self, status: &hex::Status) {
        let mut inner = self.lock();
        inner.known.availability = status.availability;
        match status.availability {
            hex::Availability::Running => {
                inner.known.capture = status.capture;
                inner.known.meeting = status.meeting;
                inner.known.meeting_title = status.meeting_title.clone();
                inner.known.meeting_elapsed = status.meeting_elapsed;
                if let Some(model) = &status.model {
                    inner.known.model = model.clone();
                }
                if let Some(shortcut) = &status.shortcut {
                    inner.known.shortcut = shortcut.clone();
                }
            }
            // A stopped Hex is not recording; the saved model stays visible.
            _ => {
                inner.known.capture = hex::Capture::Idle;
                inner.known.meeting = hex::Meeting::Idle;
                inner.known.meeting_title = None;
                inner.known.meeting_elapsed = None;
            }
        }
    }

    /// Announces the current status if it differs from the last one. Signals
    /// carry no text, so a chatty meeting title cannot leak a transcript.
    async fn publish(&self) {
        let json = self.status_json();
        {
            let mut announced = self
                .announced
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if announced.as_deref() == Some(json.as_str()) {
                return;
            }
            *announced = Some(json.clone());
        }
        {
            let mut recorded = self
                .recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if recorded.len() >= RECORDED {
                recorded.remove(0);
            }
            recorded.push(json.clone());
        }
        if let Some(emitter) = &self.emitter {
            if let Err(error) = iface::Voice1::state_changed(emitter, &json).await {
                eprintln!("voice: StateChanged not emitted: {error}");
            }
        }
    }

    fn next_interval(&self) -> Duration {
        let inner = self.lock();
        let asked = inner
            .last_ask
            .map(|at| at.elapsed())
            .unwrap_or(Duration::MAX);
        interval_for(inner.dictation.is_some() || inner.known.busy(), asked)
    }

    // ── Dictation ─────────────────────────────────────────────────────────────

    pub async fn start_dictation(&self, target: &str) -> Result<()> {
        self.note_ask();
        let target = Target::parse(target)?;
        if let Some(session) = self.check_session(&target) {
            session?;
        }
        if self.lock().dictation.is_some() {
            return Err(Failure::Invalid(
                "a dictation is already in progress".into(),
            ));
        }

        self.poll().await;
        let (availability, capture) = {
            let inner = self.lock();
            (inner.known.availability, inner.known.capture)
        };
        match availability {
            hex::Availability::Running => {}
            hex::Availability::Stopped => {
                return Err(Failure::Unavailable("hex-not-running".into()))
            }
            hex::Availability::Missing => return Err(Failure::Unavailable("hex-missing".into())),
        }
        // Hex's start is idempotent, and `stop --print` takes whatever is
        // recording. Refusing here keeps Coucou from stealing a dictation the
        // user started with Hex's own shortcut.
        if capture.busy() {
            return Err(Failure::Invalid(
                "another dictation is already in progress".into(),
            ));
        }

        let output = self
            .run(vec!["dictation".into(), "start".into(), "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "dictation start"));
        }
        self.lock().dictation = Some(Dictation { target });
        self.publish().await;
        Ok(())
    }

    /// `Some(Err(..))` when a `session:` target names something that cannot
    /// receive text: the dictation is refused before it starts, not after the
    /// user has spoken.
    fn check_session(&self, target: &Target) -> Option<Result<()>> {
        let Target::Session(id) = target else {
            return None;
        };
        let Some(session) = self.registry.get(id) else {
            return Some(Err(Failure::NotFound("no such session".into())));
        };
        if session.pane.is_none() {
            return Some(Err(Failure::Invalid("the session has no pane".into())));
        }
        if session.machine != "local" {
            return Some(Err(Failure::Unavailable(
                "remote session delivery is not available yet".into(),
            )));
        }
        Some(Ok(()))
    }

    /// Stops and delivers. Always answers a VoiceResult, even when Hex refused:
    /// the UI needs to know whether the text arrived.
    pub async fn stop_dictation(&self) -> String {
        self.note_ask();
        let Some(dictation) = self.lock().dictation.take() else {
            return voice_result(false, "", 0, "none", Some("not-recording"), None);
        };
        let target = dictation.target.as_id();
        let result = match &dictation.target {
            // Hex pastes at the focus itself, as its shortcut does. There is no
            // text to return: the paste is the delivery.
            Target::Focus => self.stop_to_focus(&target).await,
            Target::Chat | Target::Session(_) => match self.stop_and_transcribe().await {
                Err(code) => voice_result(false, &target, 0, "none", Some(&code), None),
                Ok(text) => {
                    let chars = text.chars().count() as u64;
                    match &dictation.target {
                        // The dictation becomes a chat turn in the main
                        // conversation. Without a running chat (tests) the
                        // text comes back to the caller instead.
                        Target::Chat => match crate::chat::current() {
                            Some(chat) => match chat.send("", text.clone(), Vec::new(), "").await {
                                Ok(_turn) => voice_result(true, &target, chars, "chat", None, None),
                                Err(_) => voice_result(
                                    false,
                                    &target,
                                    chars,
                                    "none",
                                    Some("chat-refused"),
                                    Some(&text),
                                ),
                            },
                            None => voice_result(
                                true,
                                &target,
                                chars,
                                "none",
                                Some("chat-unavailable"),
                                Some(&text),
                            ),
                        },
                        Target::Session(id) => {
                            self.deliver_to_session(id, &target, &text, chars).await
                        }
                        Target::Focus => {
                            voice_result(false, &target, 0, "none", Some("invalid"), None)
                        }
                    }
                }
            },
        };
        self.poll().await;
        result
    }

    async fn stop_to_focus(&self, target: &str) -> String {
        match self
            .run(vec!["dictation".into(), "stop".into(), "--json".into()])
            .await
        {
            Ok(output) if output.code == 0 => voice_result(true, target, 0, "pasted", None, None),
            Ok(output) => {
                let code = hex_error_code(&output);
                voice_result(false, target, 0, "none", Some(code.as_str()), None)
            }
            Err(error) => {
                let code = failure_code(&error);
                voice_result(false, target, 0, "none", Some(code.as_str()), None)
            }
        }
    }

    /// `dictation stop --print --json`: the text, or Hex's code for why there is
    /// none (`no-speech`, `not-recording`, …).
    async fn stop_and_transcribe(&self) -> std::result::Result<String, String> {
        match self
            .run(vec![
                "dictation".into(),
                "stop".into(),
                "--print".into(),
                "--json".into(),
            ])
            .await
        {
            Ok(output) if output.code == 0 => {
                let text = hex::transcript_text(&output).unwrap_or_default();
                if text.is_empty() {
                    Err("no-speech".to_string())
                } else {
                    Ok(text)
                }
            }
            Ok(output) => Err(hex_error_code(&output)),
            Err(error) => Err(failure_code(&error)),
        }
    }

    async fn deliver_to_session(&self, id: &str, target: &str, text: &str, chars: u64) -> String {
        let Some(session) = self.registry.get(id) else {
            return voice_result(false, target, chars, "none", Some("no-session"), None);
        };
        let Some(pane) = session.pane.map(|pane| pane.id) else {
            return voice_result(false, target, chars, "none", Some("no-pane"), None);
        };
        match self.link.send_text(&pane, text).await {
            Ok(()) => voice_result(true, target, chars, "session", None, None),
            Err(error) => {
                // The code only: a pane id is topology, and nothing said here
                // belongs in a log.
                eprintln!("voice: pane delivery failed: {}", error.code());
                voice_result(false, target, chars, "none", Some(error.code()), None)
            }
        }
    }

    pub async fn cancel_dictation(&self) -> Result<()> {
        self.note_ask();
        self.lock().dictation = None;
        let output = self
            .run(vec!["dictation".into(), "cancel".into(), "--json".into()])
            .await?;
        match output.code {
            // 3: Hex is not running, so nothing keeps recording; cancel is
            // idempotent and the daemon has forgotten its target either way.
            0 | 3 => {
                self.poll().await;
                Ok(())
            }
            _ => Err(command_failure(&output, "dictation cancel")),
        }
    }

    // ── Vocabulary, models, paste, transcribe (2.0) ──────────────────────────

    /// `hex vocabulary list --json`, reduced to the contract's `Vocabulary`.
    pub async fn vocabulary(&self) -> Result<String> {
        self.note_ask();
        let output = self
            .run(vec!["vocabulary".into(), "list".into(), "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "vocabulary list"));
        }
        let items = hex::parse_vocabulary(&output)
            .map_err(|_| Failure::Unavailable("hex returned an unreadable vocabulary".into()))?;
        serde_json::to_string(&items)
            .map_err(|_| Failure::Unavailable("vocabulary could not be encoded".into()))
    }

    pub async fn add_word(&self, word: &str) -> Result<bool> {
        self.note_ask();
        let word = plain_argument(word, "word")?;
        let output = self
            .run(vec![
                "vocabulary".into(),
                "add".into(),
                word,
                "--json".into(),
            ])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "vocabulary add"));
        }
        Ok(true)
    }

    pub async fn remove_word(&self, word: &str) -> Result<bool> {
        self.note_ask();
        let word = plain_argument(word, "word")?;
        let output = self
            .run(vec![
                "vocabulary".into(),
                "remove".into(),
                word,
                "--json".into(),
            ])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "vocabulary remove"));
        }
        Ok(true)
    }

    /// `hex model list --json`: what the page can offer, and whether Hex has it.
    pub async fn models(&self) -> Result<String> {
        self.note_ask();
        let output = self
            .run(vec!["model".into(), "list".into(), "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "model list"));
        }
        let items = hex::parse_models(&output)
            .map_err(|_| Failure::Unavailable("hex returned an unreadable model list".into()))?;
        serde_json::to_string(&items)
            .map_err(|_| Failure::Unavailable("the models could not be encoded".into()))
    }

    /// `hex model use <id> --json`. Hex refuses a model it has not installed;
    /// only an installed one is offered by the page, and Hex has the last word.
    pub async fn set_model(&self, id: &str) -> Result<bool> {
        self.note_ask();
        let id = plain_argument(id, "model")?;
        let output = self
            .run(vec!["model".into(), "use".into(), id, "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "model use"));
        }
        // The next Status carries the chosen model; the page should not wait a
        // poll interval to see it.
        self.poll().await;
        Ok(true)
    }

    /// The dictation shortcut, read only. Hex's `status` reports the bound
    /// shortcut; on X11 it omits the listener's list, so the stored setting is
    /// the fallback. Never an error: a page shows "" rather than a failed read.
    pub async fn shortcut(&self) -> String {
        self.note_ask();
        let known = self.lock().known.shortcut.clone();
        if !known.is_empty() {
            return known;
        }
        match self
            .run(vec![
                "settings".into(),
                "get".into(),
                "dictation_hotkey".into(),
                "--json".into(),
            ])
            .await
        {
            Ok(output) if output.code == 0 => {
                hex::setting_value(&output, "dictation_hotkey").unwrap_or_default()
            }
            Ok(output) => {
                eprintln!(
                    "voice: shortcut unreadable: {}",
                    command_failure(&output, "settings get")
                );
                String::new()
            }
            Err(error) => {
                eprintln!("voice: shortcut unreadable: {error}");
                String::new()
            }
        }
    }

    /// Paste Hex's last dictation at the focus, as its own shortcut does.
    pub async fn paste_last(&self) -> Result<bool> {
        self.note_ask();
        let output = self.run(vec!["paste-last".into(), "--json".into()]).await?;
        if output.code != 0 {
            return Err(command_failure(&output, "paste-last"));
        }
        Ok(true)
    }

    /// Starts `hex transcribe <file>` and answers its job id at once; the text
    /// follows in `Transcribed(job, json)`. Caller-checked at the bus.
    pub async fn transcribe(&self, path: &str) -> Result<String> {
        self.note_ask();
        let path = transcribe_file(path)?;
        let job = format!("tr-{}", self.next_job.fetch_add(1, Ordering::Relaxed) + 1);
        {
            let mut jobs = self
                .jobs
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if jobs.len() >= MAX_TRANSCRIPTIONS {
                return Err(Failure::Unavailable(
                    "too many transcriptions are already running".into(),
                ));
            }
            jobs.insert(job.clone());
        }

        let hex = self.hex.clone();
        let emitter = self.emitter.clone();
        let jobs = self.jobs.clone();
        let spawned = job.clone();
        let results = self.results.clone();
        #[cfg(test)]
        let log = self.transcribed.clone();
        tokio::spawn(async move {
            let args = vec![
                "transcribe".to_string(),
                path.to_string_lossy().into_owned(),
                "--json".to_string(),
            ];
            let payload = transcription_payload(hex.run(args).await);
            jobs.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .remove(&spawned);
            #[cfg(test)]
            log.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((spawned.clone(), payload.clone()));
            // The text stays here for the UI to fetch; the signal says only how it went.
            let announced = without_text(&payload);
            {
                let mut kept = results.lock().unwrap_or_else(|poison| poison.into_inner());
                kept.retain(|_, (at, _)| at.elapsed() < std::time::Duration::from_secs(1800));
                kept.insert(spawned.clone(), (std::time::Instant::now(), payload.clone()));
            }
            if let Some(emitter) = &emitter {
                if let Err(error) = iface::Voice1::transcribed(emitter, &spawned, &announced).await {
                    eprintln!("voice: Transcribed not emitted: {error}");
                }
            }
        });
        Ok(job)
    }

    /// The finished transcription of `job`, with its text, once (contract 1.10).
    /// Kept for 30 minutes after it finished. Caller-checked at the bus.
    pub fn transcription(&self, job: &str) -> Result<String> {
        let mut kept = self.results.lock().unwrap_or_else(|poison| poison.into_inner());
        kept.remove(job)
            .map(|(_, payload)| payload)
            .ok_or_else(|| Failure::NotFound("no finished transcription by that id".into()))
    }

    /// `hex meetings search`, ranked, as the contract's Meeting rows.
    pub async fn search_meetings(&self, query: &str) -> Result<String> {
        self.note_ask();
        let query = query.trim();
        if query.is_empty() {
            return Err(Failure::Invalid("no search text".into()));
        }
        let items = self.ranked_meetings(query, 20).await?;
        serde_json::to_string(&items)
            .map_err(|_| Failure::Unavailable("meetings could not be encoded".into()))
    }

    // ── History and meetings ──────────────────────────────────────────────────

    pub async fn history(&self, query: &str, limit: u32, with_text: bool) -> Result<String> {
        self.note_ask();
        let limit = limit.clamp(1, 10_000);
        let mut args = vec![
            "history".to_string(),
            "--json".to_string(),
            "--limit".to_string(),
            limit.to_string(),
        ];
        // `--grep` is Hex's literal, case-insensitive filter over the final and
        // raw text; `--search` would rank by relevance and is for a later UI.
        let query = query.trim();
        if !query.is_empty() {
            args.push("--grep".to_string());
            args.push(query.to_string());
        }
        let output = self.run(args).await?;
        if output.code != 0 {
            return Err(command_failure(&output, "history"));
        }
        let items = hex::parse_history(&output, with_text)
            .map_err(|_| Failure::Unavailable("hex returned an unreadable history".into()))?;
        serde_json::to_string(&items)
            .map_err(|_| Failure::Unavailable("history could not be encoded".into()))
    }

    pub async fn meetings(&self, query: &str, limit: u32) -> Result<String> {
        self.note_ask();
        let limit = limit.clamp(1, 200) as usize;
        let query = query.trim();
        let items = if query.is_empty() {
            self.list_meetings(limit).await?
        } else {
            self.ranked_meetings(query, limit).await?
        };
        serde_json::to_string(&items)
            .map_err(|_| Failure::Unavailable("meetings could not be encoded".into()))
    }

    async fn list_meetings(&self, limit: usize) -> Result<Vec<hex::MeetingItem>> {
        let output = self
            .run(vec![
                "meetings".into(),
                "list".into(),
                "--json".into(),
                "--limit".into(),
                limit.clamp(1, 200).to_string(),
            ])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "meetings list"));
        }
        hex::parse_meetings(&output)
            .map_err(|_| Failure::Unavailable("hex returned an unreadable meeting list".into()))
    }

    /// `hex meetings search` prints text, not JSON (Hex's own design), but every
    /// hit and every "By meeting" line carries the meeting id. The ids select
    /// and order rows from the structured list; when the text carries no id
    /// this build recognises, the title is the only field left to match.
    async fn ranked_meetings(&self, query: &str, limit: usize) -> Result<Vec<hex::MeetingItem>> {
        let output = self
            .run(vec![
                "meetings".into(),
                "search".into(),
                "--limit".into(),
                limit.clamp(1, 50).to_string(),
                "--".into(),
                query.to_string(),
            ])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "meetings search"));
        }
        let ids = hex::search_ids(&output.stdout);
        let all = self.list_meetings(200).await?;
        if ids.is_empty() {
            let needle = query.to_lowercase();
            return Ok(all
                .into_iter()
                .filter(|meeting| meeting.title.to_lowercase().contains(&needle))
                .take(limit)
                .collect());
        }
        let mut picked = Vec::new();
        for id in ids {
            if let Some(meeting) = all.iter().find(|meeting| meeting.id == id) {
                picked.push(meeting.clone());
                if picked.len() == limit {
                    break;
                }
            }
        }
        Ok(picked)
    }

    pub async fn record_meeting(&self) -> Result<()> {
        self.note_ask();
        let output = self
            .run(vec!["meetings".into(), "record".into(), "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "meetings record"));
        }
        self.poll().await;
        Ok(())
    }

    pub async fn stop_meeting(&self) -> Result<()> {
        self.note_ask();
        let output = self
            .run(vec!["meetings".into(), "stop".into(), "--json".into()])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "meetings stop"));
        }
        self.poll().await;
        Ok(())
    }

    /// Export the transcript as Markdown to a temp file, then hand it to
    /// `Storage1.FileTo` (into the project's `Meetings` folder). Without a
    /// running storage module the export is removed and the caller gets
    /// `org.coucou.Error.Unavailable`.
    pub async fn meeting_to_project(&self, meeting: &str, project: &str) -> Result<String> {
        self.note_ask();
        let meeting = meeting.trim();
        let project = project.trim();
        if meeting.is_empty() {
            return Err(Failure::Invalid("no meeting".into()));
        }
        if project.is_empty() {
            return Err(Failure::Invalid("no project".into()));
        }
        let path = self.export_meeting(meeting).await?;
        let Some(storage) = crate::storage::current() else {
            // No storage in this process (tests): nothing would move the file.
            let _ = tokio::fs::remove_file(&path).await;
            return Err(Failure::Unavailable(
                "the storage module (Storage1.FileTo) is not running".into(),
            ));
        };
        let source = path.to_string_lossy().into_owned();
        match storage.file_to(&[source], project, "Meetings", "{}").await {
            Ok(job) => {
                // The copy runs in the background and reads the export; the
                // private (0600) temp file goes once it is surely done.
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                    let _ = tokio::fs::remove_file(&path).await;
                });
                Ok(job)
            }
            Err(err) => {
                let _ = tokio::fs::remove_file(&path).await;
                Err(Failure::Unavailable(format!(
                    "storage refused the transcript: {err:?}"
                )))
            }
        }
    }

    async fn export_meeting(&self, meeting: &str) -> Result<PathBuf> {
        let output = self
            .run(vec![
                "meetings".into(),
                "show".into(),
                meeting.to_string(),
                "--md".into(),
            ])
            .await?;
        if output.code != 0 {
            return Err(command_failure(&output, "meetings show"));
        }
        if output.stdout.trim().is_empty() {
            return Err(Failure::Unavailable(
                "hex returned an empty transcript".into(),
            ));
        }
        let path = export_path(meeting);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&path)
            .map_err(|_| Failure::Unavailable("cannot write the export".into()))?;
        use std::io::Write;
        let written = file
            .write_all(output.stdout.as_bytes())
            .and_then(|()| file.sync_all());
        if written.is_err() {
            let _ = std::fs::remove_file(&path);
            return Err(Failure::Unavailable("cannot write the export".into()));
        }
        Ok(path)
    }

    // ── Hex's own window ──────────────────────────────────────────────────────

    pub async fn open_hex(&self, pane: &str) -> Result<()> {
        self.note_ask();
        let mut args = vec!["window".to_string(), "show".to_string()];
        let pane = pane.trim();
        if !pane.is_empty() {
            args.push(pane.to_string());
        }
        args.push("--json".to_string());
        let output = self.run(args).await?;
        if output.code == 3 {
            // Hex's window is part of Hex: opening it starts Hex when it is not
            // running, then opens the requested pane.
            let started = self.run(vec!["start".into(), "--json".into()]).await?;
            if started.code != 0 {
                return Err(command_failure(&started, "hex start"));
            }
            let mut retry = vec!["window".to_string(), "show".to_string()];
            if !pane.is_empty() {
                retry.push(pane.to_string());
            }
            retry.push("--json".to_string());
            let output = self.run(retry).await?;
            if output.code != 0 {
                return Err(command_failure(&output, "hex window show"));
            }
            self.poll().await;
            return Ok(());
        }
        if output.code != 0 {
            return Err(command_failure(&output, "hex window show"));
        }
        Ok(())
    }

    // ── Plumbing ──────────────────────────────────────────────────────────────

    async fn run(&self, args: Vec<String>) -> Result<hex::Output> {
        self.hex
            .run(args)
            .await
            .map_err(|error| Failure::Unavailable(error.to_string()))
    }
}

/// A word or a model id, as one argument Hex never has to disambiguate: not
/// empty, not something clap would read as a flag, no control characters, and
/// short enough for a chip.
fn plain_argument(raw: &str, what: &str) -> Result<String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(Failure::Invalid(format!("no {what}")));
    }
    if value.chars().count() > 200 {
        return Err(Failure::Invalid(format!("the {what} is too long")));
    }
    if value.starts_with('-') {
        return Err(Failure::Invalid(format!("a {what} cannot start with -")));
    }
    if value.chars().any(char::is_control) {
        return Err(Failure::Invalid(format!(
            "the {what} has a control character"
        )));
    }
    Ok(value.to_string())
}

/// The extensions Hex's `transcribe` reads (`hex transcribe --help`): audio and
/// video containers, nothing else. The contract names the same list.
const MEDIA_EXTENSIONS: &[&str] = &[
    "wav", "m4a", "mp4", "mov", "caf", "aiff", "aif", "mp3", "flac", "ogg", "oga", "opus", "webm",
];

fn audio_video(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            MEDIA_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// The file must be one Hex can read, and it must be there now: a job that
/// starts on a missing path can only fail later, after the UI has said "sent".
fn transcribe_file(raw: &str) -> Result<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(Failure::Invalid("no file".into()));
    }
    let path = PathBuf::from(raw);
    // The daemon's own folder is not the caller's; a relative path would point
    // at nothing the user chose.
    if !path.is_absolute() {
        return Err(Failure::Invalid("the file must be an absolute path".into()));
    }
    if !audio_video(&path) {
        return Err(Failure::Invalid(
            "the file is not audio or video Hex can read".into(),
        ));
    }
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => Ok(path),
        Ok(_) => Err(Failure::Invalid("that path is not a regular file".into())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(Failure::NotFound("no such file".into()))
        }
        Err(_) => Err(Failure::Invalid("the file cannot be read".into())),
    }
}

/// The payload as the signal carries it: everything but the text.
fn without_text(payload: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(payload) {
        Ok(mut value) => {
            if let Some(map) = value.as_object_mut() {
                map.remove("text");
            }
            value.to_string()
        }
        Err(_) => json!({ "ok": false, "chars": 0, "error": "unreadable" }).to_string(),
    }
}

/// One `Transcribed` payload. The text is here because the caller asked for a
/// file the user picked; it is never logged.
fn transcription_payload(result: std::result::Result<hex::Output, hex::Error>) -> String {
    match result {
        Ok(output) if output.code == 0 => match hex::transcript_text(&output) {
            Some(text) if !text.trim().is_empty() => json!({
                "ok": true,
                "chars": text.chars().count(),
                "text": text,
                "error": null,
            })
            .to_string(),
            _ => json!({ "ok": false, "chars": 0, "error": "no-speech" }).to_string(),
        },
        Ok(output) => json!({
            "ok": false,
            "chars": 0,
            "error": hex_error_code(&output),
        })
        .to_string(),
        Err(error) => json!({
            "ok": false,
            "chars": 0,
            "error": hex_failure_code(&error),
        })
        .to_string(),
    }
}

/// A short code for a Hex process that never answered. The kind only: the
/// error's Display never carries a path or a transcript.
fn hex_failure_code(error: &hex::Error) -> &'static str {
    match error {
        hex::Error::Missing => "hex-missing",
        hex::Error::Timeout => "hex-timeout",
        hex::Error::Io(_) => "hex-io",
    }
}

/// Whether the status is fast or slow. Pure, so the schedule is a test rather
/// than a sleep.
fn interval_for(busy: bool, asked_ago: Duration) -> Duration {
    if busy || asked_ago < UI_ATTENTION {
        FAST_POLL
    } else {
        SLOW_POLL
    }
}

/// A `VoiceResult` (CONTRACT.md) as JSON. `text` is the additive field the
/// contract's 1.1 behaviour allows for the `chat` target, never for a session.
fn voice_result(
    ok: bool,
    target: &str,
    chars: u64,
    delivered: &str,
    error: Option<&str>,
    text: Option<&str>,
) -> String {
    let mut value = json!({
        "ok": ok,
        "target": target,
        "chars": chars,
        "delivered": delivered,
        "error": error,
    });
    if let (Some(map), Some(text)) = (value.as_object_mut(), text) {
        map.insert("text".to_string(), Value::String(text.to_string()));
    }
    value.to_string()
}

/// A Hex error reply reduced to a short `VoiceResult.error` code. The message
/// is never used.
fn hex_error_code(output: &hex::Output) -> String {
    hex::error_code(output).unwrap_or_else(|| format!("hex-exit-{}", output.code))
}

fn failure_code(error: &Failure) -> String {
    match error {
        Failure::Unavailable(code) | Failure::Stale(code) => code.clone(),
        Failure::NotFound(_) => "not-found".to_string(),
        Failure::Invalid(_) => "invalid".to_string(),
        Failure::Refused(_) => "refused".to_string(),
    }
}

/// A non-zero exit becomes one contract error. Hex's exit codes are part of its
/// contract: 2 usage, 3 not running, 4 no speech, 1 refused or failed.
fn command_failure(output: &hex::Output, what: &str) -> Failure {
    match output.code {
        2 => Failure::Invalid(format!("{what}: hex rejected the arguments")),
        3 => Failure::Unavailable("hex-not-running".into()),
        _ => Failure::Unavailable(format!("{what}: {}", hex_error_code(output))),
    }
}

/// A temp path that cannot collide, holds only the meeting id (never text) and
/// is created 0600 by its caller.
fn export_path(meeting: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let safe: String = meeting
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    let name: &str = if safe.is_empty() {
        "meeting"
    } else {
        safe.as_str()
    };
    std::env::temp_dir().join(format!(
        "coucou-meeting-{name}-{}-{nonce}.md",
        std::process::id()
    ))
}

/// Registers `org.coucou.Voice1` and starts the status loop. Returns once the
/// interface is in place; the name is claimed later by `dbus::claim_name`.
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let hex: Arc<dyn hex::Hex> = Arc::new(hex::Real::discover());
    let voice = Arc::new(Voice::with_emitter(
        hex,
        registry,
        deliver::Link::local(),
        Some(emitter),
    ));
    let _ = CURRENT.set(voice.clone());
    conn.object_server()
        .at(crate::OBJECT_PATH, iface::Voice1::new(voice.clone()))
        .await?;
    tokio::spawn(async move {
        loop {
            voice.poll().await;
            let wait = voice.next_interval();
            // A UI asking wakes the sleep, so `Status` right after a click is
            // followed by a 2 s cadence rather than the rest of 30 s.
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = voice.kick.notified() => {}
            }
        }
    });
    Ok(())
}
