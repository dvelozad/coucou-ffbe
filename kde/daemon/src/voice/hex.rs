//! Hex's command line behind one trait, and the pure readers of its JSON
//! (kde/spikes/5-hex/REPORT.md; Hex 3.5 `docs/cli.md` and
//! `docs/transcript-cli.md`, copied shapes from the real commands).
//!
//! Nothing here logs or returns a transcript by accident: an error carries
//! Hex's error code, never its message, because that message can quote what was
//! said or name a file. The test fakes feed the same shapes the real commands
//! print, with synthetic text.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

use crate::herdr::iso_from_secs;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// `hex` answers in milliseconds when Hex is up; five seconds is a stalled
/// socket, and a status poll must never hold a UI.
pub const STATUS_TIMEOUT: Duration = Duration::from_secs(5);
/// `hex start` waits until a cold Hex answers (model load included); the extra
/// room is for the first launch after a login.
pub const START_TIMEOUT: Duration = Duration::from_secs(30);
/// Every other command: Hex's own CLI waits 15 s for the app.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(15);
/// `dictation stop --print` waits up to 60 s for the transcript; its CLI waits
/// 70 s. The daemon must outwait the CLI, or a slow model looks like a failure.
pub const PRINT_TIMEOUT: Duration = Duration::from_secs(75);
/// `hex transcribe` works on a file, not a microphone: a long meeting can take
/// a while, and the contract promises a 30-minute limit rather than a stalled
/// job forever.
pub const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    /// A successful reply, for the tests' canned answers.
    #[cfg(test)]
    pub fn ok(stdout: impl Into<String>) -> Self {
        Output {
            code: 0,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    #[cfg(test)]
    pub fn failed(code: i32, reply: impl Into<String>) -> Self {
        Output {
            code,
            stdout: String::new(),
            stderr: reply.into(),
        }
    }
}

/// Why the command could not be run at all. A non-zero exit is not an error
/// here: Hex uses exit codes as answers (3 not running, 4 no speech), and the
/// caller must read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The `hex` binary is not on this machine.
    Missing,
    Timeout,
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing => f.write_str("hex-missing"),
            Error::Timeout => f.write_str("hex-timeout"),
            Error::Io(kind) => write!(f, "hex-io ({kind})"),
        }
    }
}

/// The one seam the fake replaces. `args` are the command and its flags, never
/// a shell line: nothing here is interpreted by a shell.
pub trait Hex: Send + Sync {
    fn run(&self, args: Vec<String>) -> BoxFuture<'_, Result<Output, Error>>;
}

/// The installed `hex`. Cheap to clone; every call is one process.
#[derive(Clone, Debug)]
pub struct Real {
    bin: PathBuf,
}

impl Real {
    /// `$HEX_BIN` (tests), then `~/.local/bin/hex` (where the Linux installer
    /// puts it and where a user service's minimal PATH may not look), then
    /// whatever `$PATH` resolves at spawn time.
    pub fn discover() -> Self {
        Real::locate(
            std::env::var_os("HEX_BIN"),
            std::env::var_os("HOME"),
            std::env::var_os("PATH"),
        )
    }

    /// The same order, with the three environment values given. Split out so a
    /// test can put a fake `hex` on a throwaway PATH without mutating the
    /// process's environment, which other tests share.
    fn locate(
        hex_bin: Option<std::ffi::OsString>,
        home: Option<std::ffi::OsString>,
        path: Option<std::ffi::OsString>,
    ) -> Self {
        if let Some(bin) = hex_bin {
            return Real {
                bin: PathBuf::from(bin),
            };
        }
        if let Some(home) = home {
            let candidate = PathBuf::from(home).join(".local/bin/hex");
            if candidate.is_file() {
                return Real { bin: candidate };
            }
        }
        if let Some(path) = path {
            for directory in std::env::split_paths(&path) {
                let candidate = directory.join("hex");
                if candidate.is_file() {
                    return Real { bin: candidate };
                }
            }
        }
        Real {
            bin: PathBuf::from("hex"),
        }
    }

    /// A script or binary at a known path, for the test that runs a fake
    /// `hex` as a real child process. `discover`'s environment lookups are
    /// deliberately not exercised: they are process-global and the suite runs
    /// in parallel.
    #[cfg(test)]
    pub fn at(bin: impl Into<PathBuf>) -> Self {
        Real { bin: bin.into() }
    }
}

impl Hex for Real {
    fn run(&self, args: Vec<String>) -> BoxFuture<'_, Result<Output, Error>> {
        Box::pin(async move {
            let mut command = Command::new(&self.bin);
            command
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                // A timed-out Hex CLI must not keep waiting in the background.
                .kill_on_drop(true);
            let output = match timeout(limit(&args), command.output()).await {
                Err(_) => return Err(Error::Timeout),
                Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(Error::Missing)
                }
                Ok(Err(error)) => return Err(Error::Io(error.kind().to_string())),
                Ok(Ok(output)) => output,
            };
            Ok(Output {
                code: output.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        })
    }
}

/// How long this command may take. `dictation stop --print` is the one that
/// waits for a model to finish transcribing.
fn limit(args: &[String]) -> Duration {
    let is = |a: &str| args.iter().any(|arg| arg == a);
    match args.first().map(String::as_str) {
        Some("status") => STATUS_TIMEOUT,
        Some("start") => START_TIMEOUT,
        Some("dictation") if is("stop") && is("--print") => PRINT_TIMEOUT,
        Some("transcribe") => TRANSCRIBE_TIMEOUT,
        _ => RUN_TIMEOUT,
    }
}

// ── `hex status --json` ──────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Running,
    Stopped,
    Missing,
}

impl Availability {
    pub fn as_str(self) -> &'static str {
        match self {
            Availability::Running => "running",
            Availability::Stopped => "stopped",
            Availability::Missing => "missing",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    Idle,
    Recording,
    Transcribing,
}

impl Capture {
    pub fn as_str(self) -> &'static str {
        match self {
            Capture::Idle => "idle",
            Capture::Recording => "recording",
            Capture::Transcribing => "transcribing",
        }
    }

    pub fn busy(self) -> bool {
        self != Capture::Idle
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meeting {
    Idle,
    Starting,
    Recording,
    Stopping,
    Transcribing,
}

impl Meeting {
    pub fn as_str(self) -> &'static str {
        match self {
            Meeting::Idle => "idle",
            Meeting::Starting => "starting",
            Meeting::Recording => "recording",
            Meeting::Stopping => "stopping",
            Meeting::Transcribing => "transcribing",
        }
    }

    pub fn busy(self) -> bool {
        self != Meeting::Idle
    }
}

/// What `hex status --json` says, reduced to the contract's VoiceStatus fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub availability: Availability,
    pub capture: Capture,
    pub model: Option<String>,
    pub shortcut: Option<String>,
    pub meeting: Meeting,
    pub meeting_title: Option<String>,
    pub meeting_elapsed: Option<u64>,
}

impl Status {
    pub fn down(availability: Availability) -> Self {
        Status {
            availability,
            capture: Capture::Idle,
            model: None,
            shortcut: None,
            meeting: Meeting::Idle,
            meeting_title: None,
            meeting_elapsed: None,
        }
    }
}

/// Reads one `hex status --json` answer. Exit 3 is Hex's "isn't running"; any
/// other non-zero exit means the CLI could not reach a Hex this build can use,
/// which for a UI is the same thing. Exit 0 with a shape we do not know still
/// means Hex is running; the state is left at idle rather than invented.
pub fn parse_status(output: &Output) -> Status {
    if output.code != 0 {
        return Status::down(Availability::Stopped);
    }
    let Ok(value) = serde_json::from_str::<Value>(&output.stdout) else {
        return Status::down(Availability::Running);
    };
    Status {
        availability: Availability::Running,
        capture: capture_state(&value),
        model: nested_str(&value, &["model", "name"]),
        shortcut: shortcut(&value),
        meeting: meeting_state(&value),
        meeting_title: nested_str(&value, &["meeting", "title"]),
        meeting_elapsed: value
            .get("meeting")
            .and_then(|meeting| meeting.get("elapsed_seconds"))
            .and_then(Value::as_u64),
    }
}

fn capture_state(value: &Value) -> Capture {
    match nested_str(value, &["capture", "state"]).as_deref() {
        Some("recording") => Capture::Recording,
        Some("transcribing") => Capture::Transcribing,
        // `unknown` means the listener did not answer; the contract has no
        // such state, and saying "recording" would be a lie. Idle is the least
        // wrong, and the next poll corrects it.
        _ => Capture::Idle,
    }
}

fn meeting_state(value: &Value) -> Meeting {
    match nested_str(value, &["meeting", "state"]).as_deref() {
        Some("starting") => Meeting::Starting,
        Some("recording") => Meeting::Recording,
        Some("stopping") => Meeting::Stopping,
        Some("transcribing") => Meeting::Transcribing,
        _ => Meeting::Idle,
    }
}

/// The Dictation row of `listener.shortcuts`. On X11 Hex omits the list; then
/// the UI shows "" rather than a shortcut that is not actually bound.
fn shortcut(value: &Value) -> Option<String> {
    value
        .get("listener")?
        .get("shortcuts")?
        .as_array()?
        .iter()
        .find(|row| {
            row.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case("Dictation"))
        })
        .and_then(|row| row.get("trigger"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn nested_str(value: &Value, path: &[&str]) -> Option<String> {
    let mut cursor = value;
    for key in path {
        cursor = cursor.get(*key)?;
    }
    cursor
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

// ── `hex history --json` ─────────────────────────────────────────────────────

/// The contract's History row: counts always, the text only when the Voice page
/// asked for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub at: String,
    pub app: Option<String>,
    pub chars: u64,
    pub words: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Hex's `entries` reduced to the contract. `with_text` is what keeps a history
/// list from carrying every transcript to a widget that shows only counts.
pub fn parse_history(output: &Output, with_text: bool) -> Result<Vec<HistoryItem>, ()> {
    let value: Value = serde_json::from_str(&output.stdout).map_err(|_| ())?;
    let entries = value.get("entries").and_then(Value::as_array).ok_or(())?;
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let timestamp = entry
            .get("timestamp_ms")
            .and_then(Value::as_u64)
            .ok_or(())?;
        let final_text = entry
            .get("final_text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        items.push(HistoryItem {
            at: iso_from_secs(timestamp / 1_000),
            app: entry
                .get("application")
                .and_then(Value::as_str)
                .map(str::to_string),
            chars: final_text.chars().count() as u64,
            words: final_text.split_whitespace().count() as u64,
            text: with_text.then(|| final_text.to_string()),
        });
    }
    Ok(items)
}

// ── `hex meetings list --json` ───────────────────────────────────────────────

/// The contract's Meetings row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingItem {
    pub id: String,
    pub title: String,
    pub started_at: String,
    pub minutes: u64,
}

pub fn parse_meetings(output: &Output) -> Result<Vec<MeetingItem>, ()> {
    let value: Value = serde_json::from_str(&output.stdout).map_err(|_| ())?;
    let meetings = value.get("meetings").and_then(Value::as_array).ok_or(())?;
    let mut items = Vec::with_capacity(meetings.len());
    for meeting in meetings {
        let id = meeting.get("id").and_then(Value::as_str).ok_or(())?;
        let timestamp = meeting
            .get("timestamp_ms")
            .and_then(Value::as_u64)
            .ok_or(())?;
        let duration = meeting
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        items.push(MeetingItem {
            id: id.to_string(),
            title: meeting
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            started_at: iso_from_secs(timestamp / 1_000),
            // Nearest whole minute, the unit the contract promises.
            minutes: (duration + 30_000) / 60_000,
        });
    }
    Ok(items)
}

/// Meeting ids in the text `hex meetings search` prints. Search is text-only by
/// Hex's design; every hit line and every "By meeting" line carries the id
/// (`[1] 1790000500000-1002 "…" · …`), and ids are `digits-digits`.
pub fn search_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for token in text.split(|c: char| !(c.is_ascii_digit() || c == '-')) {
        let Some((left, right)) = token.split_once('-') else {
            continue;
        };
        if left.len() < 6
            || right.is_empty()
            || !left.bytes().all(|b| b.is_ascii_digit())
            || !right.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let id = token.to_string();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

// ── `hex vocabulary list --json` ─────────────────────────────────────────────

/// One vocabulary term. Hex stores "sounds like" spellings (its own snake_case
/// `sounds_like`); the contract's JSON is camelCase like the rest of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyItem {
    pub term: String,
    pub sounds_like: Vec<String>,
}

/// Hex's `entries`. A row without a term is skipped rather than failing the
/// whole list: a vocabulary with one odd entry is still useful to show.
pub fn parse_vocabulary(output: &Output) -> Result<Vec<VocabularyItem>, ()> {
    let value: Value = serde_json::from_str(&output.stdout).map_err(|_| ())?;
    let entries = value.get("entries").and_then(Value::as_array).ok_or(())?;
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(term) = entry.get("term").and_then(Value::as_str) else {
            continue;
        };
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        let sounds_like = entry
            .get("sounds_like")
            .or_else(|| entry.get("soundsLike"))
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|word| !word.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        items.push(VocabularyItem {
            term: term.to_string(),
            sounds_like,
        });
    }
    Ok(items)
}

// ── `hex model list --json` ──────────────────────────────────────────────────

/// What the Voice page needs to offer a model and say whether it can be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelItem {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
    pub size: String,
    pub installed: bool,
    pub selected: bool,
}

pub fn parse_models(output: &Output) -> Result<Vec<ModelItem>, ()> {
    let value: Value = serde_json::from_str(&output.stdout).map_err(|_| ())?;
    let models = value.get("models").and_then(Value::as_array).ok_or(())?;
    let mut items = Vec::with_capacity(models.len());
    for model in models {
        let Some(id) = model.get("id").and_then(Value::as_str) else {
            continue;
        };
        if id.trim().is_empty() {
            continue;
        }
        let languages = model
            .get("languages")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        items.push(ModelItem {
            id: id.to_string(),
            name: model
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_string(),
            languages,
            size: model
                .get("size")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            installed: model
                .get("installed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            selected: model
                .get("selected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    Ok(items)
}

/// `hex settings get <key> --json`: the one row's value, when it is a string.
/// Only used for the dictation shortcut, which Hex reports through the
/// listener's bound shortcuts when it can, but not on X11.
pub fn setting_value(output: &Output, key: &str) -> Option<String> {
    let value: Value = serde_json::from_str(&output.stdout).ok()?;
    let rows = value.get("settings")?.as_array()?;
    rows.iter()
        .find(|row| row.get("key").and_then(Value::as_str) == Some(key))
        .and_then(|row| row.get("value"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

// ── Replies ──────────────────────────────────────────────────────────────────

/// `dictation stop --print --json`'s text, when the reply is the transcript.
pub fn transcript_text(output: &Output) -> Option<String> {
    let value: Value = serde_json::from_str(&output.stdout).ok()?;
    if value.get("status").and_then(Value::as_str) != Some("transcript") {
        return None;
    }
    value
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Hex's own error code (`no-speech`, `not-recording`, `feature-off`, …), from
/// a JSON reply on either stream. Only the code is ever used: the message can
/// quote the user.
pub fn error_code(output: &Output) -> Option<String> {
    for stream in [&output.stdout, &output.stderr] {
        let Ok(value) = serde_json::from_str::<Value>(stream.trim()) else {
            continue;
        };
        if let Some(code) = value.get("code").and_then(Value::as_str) {
            if !code.is_empty()
                && code.len() <= 40
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return Some(code.to_string());
            }
        }
    }
    match output.code {
        3 => Some("not-running".to_string()),
        4 => Some("no-speech".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNNING: &str = r#"{
      "version": 4, "status": "status", "app_version": "3.5.2", "pid": 1,
      "listener": {"running": true, "status": "Enabled",
                   "shortcuts": [{"name": "Dictation", "trigger": "Ctrl+Alt+Space"}]},
      "capture": {"state": "recording", "recording": "service", "pending_jobs": 0},
      "meeting": {"state": "idle", "title": null, "elapsed_seconds": null},
      "model": {"id": "test_model", "name": "Test Model", "language": "en"},
      "window": {"open": false, "pane": null}
    }"#;

    #[test]
    fn a_running_hex_reports_its_state_model_and_shortcut() {
        let status = parse_status(&Output::ok(RUNNING));
        assert_eq!(status.availability, Availability::Running);
        assert_eq!(status.capture, Capture::Recording);
        assert_eq!(status.model.as_deref(), Some("Test Model"));
        assert_eq!(status.shortcut.as_deref(), Some("Ctrl+Alt+Space"));
        assert_eq!(status.meeting, Meeting::Idle);
        assert!(status.meeting_title.is_none());
        assert!(status.capture.busy());
    }

    #[test]
    fn a_stopped_hex_is_exit_three_and_an_unknown_capture_state_is_idle() {
        assert_eq!(
            parse_status(&Output::failed(3, "")).availability,
            Availability::Stopped
        );
        let unknown = RUNNING.replace("\"recording\"", "\"unknown\"");
        assert_eq!(parse_status(&Output::ok(unknown)).capture, Capture::Idle);
        // Hex answered, so it runs; a shape this build does not know must not
        // turn into "recording".
        let broken = parse_status(&Output::ok("not json"));
        assert_eq!(broken.availability, Availability::Running);
        assert_eq!(broken.capture, Capture::Idle);
        assert!(broken.model.is_none());
    }

    #[test]
    fn the_meeting_substates_pass_through() {
        for (name, expected) in [
            ("starting", Meeting::Starting),
            ("recording", Meeting::Recording),
            ("stopping", Meeting::Stopping),
            ("transcribing", Meeting::Transcribing),
            ("idle", Meeting::Idle),
            ("something-new", Meeting::Idle),
        ] {
            let json = RUNNING.replace(
                r#""meeting": {"state": "idle", "title": null, "elapsed_seconds": null}"#,
                &format!(
                    r#""meeting": {{"state": "{name}", "title": "Test sync", "elapsed_seconds": 723}}"#
                ),
            );
            let status = parse_status(&Output::ok(json));
            assert_eq!(status.meeting, expected, "{name}");
            assert_eq!(status.meeting_elapsed, Some(723), "{name}");
            assert_eq!(status.meeting_title.as_deref(), Some("Test sync"));
        }
    }

    #[test]
    fn history_counts_without_carrying_text_unless_asked() {
        let json = r#"{"version": 1, "retention": "week", "truncated": false,
          "entries": [
            {"id": 1, "timestamp_ms": 1790000500000, "application": "Test App",
             "mode": null, "kind": "dictation", "final_text": "hello there"},
            {"id": 2, "timestamp_ms": 1790000600000, "application": null,
             "mode": null, "kind": "printed", "final_text": ""}
          ]}"#;
        let quiet = parse_history(&Output::ok(json), false).expect("history");
        assert_eq!(quiet.len(), 2);
        assert_eq!(quiet[0].at, "2026-09-21T14:21:40Z");
        assert_eq!(quiet[0].app.as_deref(), Some("Test App"));
        assert_eq!(quiet[0].chars, 11);
        assert_eq!(quiet[0].words, 2);
        assert!(quiet[0].text.is_none());
        assert_eq!(quiet[1].chars, 0);
        assert!(quiet[1].app.is_none());

        let with_text = parse_history(&Output::ok(json), true).expect("history");
        assert_eq!(with_text[0].text.as_deref(), Some("hello there"));
        assert!(parse_history(&Output::ok("{}"), false).is_err());
    }

    #[test]
    fn meetings_carry_ids_titles_and_whole_minutes() {
        let json = r#"{"version": 1, "skipped": [], "truncated": false,
          "meetings": [
            {"id": "1790000500000-1002", "title": "Test sync",
             "timestamp_ms": 1790000500000, "duration_ms": 1860000,
             "status": "complete"},
            {"id": "1790000600000-1003", "title": "",
             "timestamp_ms": 1790000600000, "duration_ms": 40000,
             "status": "recording"}
          ]}"#;
        let items = parse_meetings(&Output::ok(json)).expect("meetings");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "1790000500000-1002");
        assert_eq!(items[0].title, "Test sync");
        assert_eq!(items[0].minutes, 31);
        assert_eq!(items[0].started_at, "2026-09-21T14:21:40Z");
        assert_eq!(items[1].minutes, 1);
        assert!(parse_meetings(&Output::ok("[]")).is_err());
    }

    #[test]
    fn search_ids_come_out_of_hexs_text_without_titles_or_dates() {
        let text = "3 matching passages for board (stemmed, fuzzy) in 2 meetings.\n\
                    By meeting:\n\
                    - 1790000500000-1002 \"Test sync\" · 2 passages · best 4.2\n\
                    - 1790000600000-1003 \"2026-12-04 review\" · 1 passages · best 1.0\n\
                    \n[1] 1790000500000-1002 \"Test sync\" · 0:12 @ 2026-09-20T13:41:52 · You · score 4.2 · matched board\n\
                    [2] 1790000500000-1002 \"Test sync\" · 1:03 @ 2026-09-20T13:42:43 · Them · score 2.0 · matched board\n";
        assert_eq!(
            search_ids(text),
            vec![
                "1790000500000-1002".to_string(),
                "1790000600000-1003".to_string()
            ]
        );
        assert!(search_ids("0 matching passages for zzz in 0 meetings.").is_empty());
        assert!(search_ids("2026-12-04").is_empty());
    }

    #[test]
    fn replies_are_read_by_code_never_by_message() {
        let printed = Output::ok(r#"{"version": 4, "status": "transcript", "text": "Ship it."}"#);
        assert_eq!(transcript_text(&printed).as_deref(), Some("Ship it."));
        let done = Output::ok(r#"{"version": 4, "status": "done", "changed": true}"#);
        assert!(transcript_text(&done).is_none());

        let no_speech = Output::failed(4, "");
        assert_eq!(error_code(&no_speech).as_deref(), Some("no-speech"));
        let refusal = Output::failed(
            1,
            r#"{"version": 4, "status": "error", "code": "feature-off", "message": "Meetings are off"}"#,
        );
        assert_eq!(error_code(&refusal).as_deref(), Some("feature-off"));
        // A hostile or broken code is not passed on as an error name.
        let bad = Output::failed(1, r#"{"code": "Bad Code!"}"#);
        assert!(error_code(&bad).is_none());
    }

    #[test]
    fn the_long_wait_belongs_to_print_stop_and_transcribe() {
        let commands = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(
            limit(&commands(&["dictation", "stop", "--print", "--json"])),
            PRINT_TIMEOUT
        );
        assert_eq!(
            limit(&commands(&["dictation", "stop", "--json"])),
            RUN_TIMEOUT
        );
        assert_eq!(limit(&commands(&["status", "--json"])), STATUS_TIMEOUT);
        assert_eq!(limit(&commands(&["start", "--json"])), START_TIMEOUT);
        assert_eq!(
            limit(&commands(&["transcribe", "/tmp/x.wav", "--json"])),
            TRANSCRIBE_TIMEOUT
        );
    }
    #[test]
    fn vocabulary_entries_keep_their_sounds_like_spellings() {
        let output = Output::ok(
            serde_json::json!({
                "entries": [
                    {"term": "Coucou", "sounds_like": ["cuckoo", " kookoo "]},
                    {"term": "  Kokkos  ", "soundsLike": ["kokos"]},
                    {"term": "", "sounds_like": ["nothing"]},
                    {"sounds_like": ["no term"]}
                ]
            })
            .to_string(),
        );
        let items = parse_vocabulary(&output).expect("vocabulary");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].term, "Coucou");
        assert_eq!(items[0].sounds_like, ["cuckoo", "kookoo"]);
        assert_eq!(items[1].term, "Kokkos");
        assert_eq!(items[1].sounds_like, ["kokos"]);
        let out = serde_json::to_value(&items[0]).expect("JSON");
        assert_eq!(out["soundsLike"][0], "cuckoo");
        assert!(parse_vocabulary(&Output::ok("{}")).is_err());
    }

    #[test]
    fn the_model_list_carries_what_can_be_chosen() {
        let output = Output::ok(
            serde_json::json!({
                "models": [
                    {"id": "test_model", "name": "Test Model", "languages": ["en"],
                     "size": "731 MB", "installed": true, "selected": true},
                    {"id": "other", "languages": ["fr", "de"], "size": "1.2 GB",
                     "installed": false, "selected": false},
                    {"name": "no id", "installed": true}
                ]
            })
            .to_string(),
        );
        let items = parse_models(&output).expect("models");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "test_model");
        assert_eq!(items[0].name, "Test Model");
        assert!(items[0].installed);
        assert!(items[0].selected);
        // A model without a literal name is still a row, named by its id.
        assert_eq!(items[1].name, "other");
        assert_eq!(items[1].languages, ["fr", "de"]);
        assert!(!items[1].installed);
        assert!(parse_models(&Output::ok("[]")).is_err());
    }

    #[test]
    fn a_setting_row_is_read_by_key_and_only_as_a_string() {
        let output = Output::ok(
            serde_json::json!({
                "settings": [
                    {"key": "dictation_hotkey", "value": "control+option+space",
                     "kind": "shortcut"},
                    {"key": "sound_effects", "value": true, "kind": "bool"}
                ]
            })
            .to_string(),
        );
        assert_eq!(
            setting_value(&output, "dictation_hotkey").as_deref(),
            Some("control+option+space")
        );
        assert!(setting_value(&output, "sound_effects").is_none());
        assert!(setting_value(&output, "missing").is_none());
        assert!(setting_value(&Output::failed(3, ""), "dictation_hotkey").is_none());
    }

    /// PATH discovery without touching the process's environment: a fake `hex`
    /// in a throwaway home and PATH is found in the documented order.
    #[test]
    fn a_fake_hex_on_a_throwaway_path_is_found() {
        let dir = std::env::temp_dir().join(format!(
            "coucou-hex-locate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let home = dir.join("home");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("a bin dir");
        std::fs::create_dir_all(home.join(".local/bin")).expect("a home bin dir");
        let on_path = bin.join("hex");
        std::fs::write(&on_path, "#!/bin/sh\nexit 0\n").expect("the path script");
        let in_home = home.join(".local/bin/hex");
        std::fs::write(&in_home, "#!/bin/sh\nexit 0\n").expect("the home script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&on_path, std::fs::Permissions::from_mode(0o700))
                .expect("chmod");
        }

        // The installer's location wins over PATH.
        let found = Real::locate(None, Some(home.clone().into()), Some(bin.clone().into()));
        assert_eq!(found.bin, in_home);
        // Without it, PATH is used.
        std::fs::remove_file(&in_home).expect("remove the home script");
        let found = Real::locate(None, Some(home.into()), Some(bin.into()));
        assert_eq!(found.bin, on_path);
        // HEX_BIN wins over both.
        let explicit = dir.join("explicit-hex");
        let found = Real::locate(
            Some(explicit.clone().into()),
            Some(dir.join("home").into()),
            Some(dir.join("bin").into()),
        );
        assert_eq!(found.bin, explicit);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real process path, with a script standing in for `hex`: arguments
    /// reach it as separate words (never through a shell) and exit codes and
    /// streams come back as they are.
    #[tokio::test]
    async fn a_script_is_run_with_its_arguments_intact() {
        let dir = std::env::temp_dir().join(format!(
            "coucou-hex-script-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("a temp dir");
        let marker = dir.join("word.txt");
        let script = dir.join("hex");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"vocabulary\" ] && [ \"$2\" = \"add\" ]; then\n  printf '%s' \"$3\" > '{}'\n  exit 0\nfi\nexit 2\n",
            marker.display()
        );
        std::fs::write(&script, body).expect("the script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
                .expect("chmod");
        }
        let hex = Real::at(&script);
        // Shell metacharacters must stay part of one argument, not run.
        let word = "O'Brien $(touch /tmp/coucou-must-not-exist)";
        let output = hex
            .run(vec![
                "vocabulary".to_string(),
                "add".to_string(),
                word.to_string(),
                "--json".to_string(),
            ])
            .await
            .expect("the script runs");
        assert_eq!(output.code, 0);
        assert_eq!(std::fs::read_to_string(&marker).expect("the marker"), word);
        assert!(!std::path::Path::new("/tmp/coucou-must-not-exist").exists());

        let missing = Real::at(dir.join("not-there"));
        assert_eq!(
            missing.run(vec!["status".to_string()]).await,
            Err(Error::Missing)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
