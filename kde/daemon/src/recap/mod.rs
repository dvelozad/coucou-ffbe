//! History and the weekly recap (docs/kde/FEATURES.md 3.8; DESIGN 6.1).
//!
//! The daemon records what the agents did, as it happens, in one line of JSON
//! per event: a session finishing (harness, machine, project, how long it
//! worked), an error, an approval decided, a question answered. Counts and
//! names only — never a prompt, a command, a path beyond the project's name, or
//! any text an agent wrote.
//!
//! Two feeds, both local:
//!
//! * the registry's `Change` stream (`registry.rs`), which says when a session
//!   starts working, blocks, finishes or fails;
//! * the daemon's own `org.coucou.Approvals1` signals, which say how a card was
//!   resolved. They are read from the bus rather than from the approvals
//!   module, so that package is not touched: the daemon already emits exactly
//!   the two signals needed, and a second listener costs nothing.
//!
//! `org.coucou.Recap1` serves the numbers for any surface: `Stats(range)` and
//! `Week(offset)`. Upstream's `recap.rs` is Tauri-bound (AppHandle, State,
//! commands, i18n) and its weekly aggregation lives in TypeScript; the small
//! rules that fit headless (the project is the cwd's last component, a turn is
//! the time between working and stopping) are reimplemented here instead of
//! dragging the whole file through `kde/core`. kde/work/recap.REPORT.md says
//! what was reused and what was not.

mod clock;
mod history;
mod iface;
mod stats;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::registry::{Change, Registry, Session, State};

use history::{Event, Store};

/// `~/.local/share/coucou/kde-history.jsonl`.
pub const FILE: &str = "kde-history.jsonl";
/// A session silent for this long stops counting at its last event (an agent
/// that crashed never sends Stop); the same rule as upstream's pruneStale.
const STALE_SECS: i64 = 2 * 3600;
/// Requests are answered within seconds; a bigger map is a leak, not a queue.
const MAX_REQUESTS: usize = 512;
/// Concurrent working sessions beyond this are not a desktop anymore.
const MAX_EPISODES: usize = 4096;
pub struct Recap {
    store: Store,
    registry: Arc<Registry>,
    inner: Mutex<Inner>,
    /// One warning for a file that cannot be written, not one per event.
    warned: AtomicBool,
}

#[derive(Default)]
struct Inner {
    events: Vec<Event>,
    /// One working session, keyed by its stable identity. A provisional
    /// `pane:` session is adopted when its native id becomes known.
    episodes: BTreeMap<String, Episode>,
    /// Requests the daemon has announced and not yet resolved.
    requests: HashMap<String, Pending>,
}

#[derive(Clone, Debug)]
struct Episode {
    /// The registry id at the last change, for `Removed`.
    session_id: String,
    pane: Option<String>,
    harness: String,
    machine: String,
    project: String,
    /// When this working episode began (epoch seconds).
    working_since: i64,
    last_seen: i64,
}

#[derive(Clone, Debug)]
struct Pending {
    kind: String,
    harness: String,
    machine: String,
    project: String,
    seen: i64,
}

impl Recap {
    /// A recap over a history file and a registry: the daemon's own in
    /// production, a throwaway pair in a test.
    pub fn at(path: PathBuf, registry: Arc<Registry>) -> Recap {
        // Before the first event is written: 0700 directory, 0600 file.
        let store = Store::open(path);
        let events = store.load();
        Recap {
            store,
            registry,
            inner: Mutex::new(Inner { events, ..Inner::default() }),
            warned: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Appends one event to the file and keeps it in memory. A file that cannot
    /// be written costs the restart's history, never the daemon or the event
    /// this run still reports. The lock serialises the two feeds' appends, so a
    /// line is never interleaved.
    fn record(&self, event: Event) {
        let mut inner = self.lock();
        if let Err(err) = self.store.append(&event) {
            if !self.warned.swap(true, Ordering::Relaxed) {
                eprintln!("recap: cannot write the history: {}", err.kind());
            }
        }
        inner.events.push(event);
    }

    // ── The registry feed ────────────────────────────────────────────────────

    /// One registry change. Public within the crate so the feed and the tests
    /// take the same path.
    fn observe_change(&self, change: Change, now: i64) {
        self.prune(now);
        match change {
            Change::Changed(_, value) => {
                let Ok(session) = serde_json::from_value::<Session>(value) else { return };
                self.on_session(&session, now);
            }
            Change::Removed(id) => self.on_removed(&id, now),
            // Machines and the pending list say nothing about a turn.
            Change::Topology(_) => {}
        }
    }

    fn on_session(&self, session: &Session, now: i64) {
        let key = key_of(session);
        let active = matches!(session.state, State::Working | State::Blocked);
        let mut ended = None;
        {
            let mut inner = self.lock();
            let mut episode = inner.episodes.remove(&key);
            if episode.is_none() {
                // A `pane:` session renamed to its native id keeps its clock.
                if let Some(pane) = session.pane.as_ref() {
                    let old = inner
                        .episodes
                        .iter()
                        .find(|(_, episode)| episode.pane.as_deref() == Some(pane.id.as_str()))
                        .map(|(key, _)| key.clone());
                    if let Some(old) = old {
                        episode = inner.episodes.remove(&old);
                    }
                }
            }
            if active {
                let mut episode = episode.unwrap_or_else(|| Episode {
                    session_id: session.id.clone(),
                    pane: session.pane.as_ref().map(|pane| pane.id.clone()),
                    harness: session.harness.clone(),
                    machine: session.machine.clone(),
                    project: project_of(session),
                    working_since: now,
                    last_seen: now,
                });
                episode.session_id = session.id.clone();
                episode.pane = session.pane.as_ref().map(|pane| pane.id.clone());
                episode.harness = session.harness.clone();
                episode.machine = session.machine.clone();
                episode.project = project_of(session);
                episode.last_seen = now;
                inner.episodes.insert(key, episode);
            } else if let Some(episode) = episode {
                ended = Some(ending(&episode, session.state == State::Error, now));
            }
        }
        if let Some(event) = ended {
            self.record(event);
        }
    }

    fn on_removed(&self, id: &str, now: i64) {
        let mut ended = None;
        {
            let mut inner = self.lock();
            // A provisional id being renamed: the following Changed carries its
            // pane and adopts the episode. A pane removed for good is closed by
            // the stale rule, not here.
            if id.contains("/pane:") {
                return;
            }
            let key = inner
                .episodes
                .iter()
                .find(|(key, episode)| key.as_str() == id || episode.session_id == id)
                .map(|(key, _)| key.clone());
            if let Some(episode) = key.and_then(|key| inner.episodes.remove(&key)) {
                ended = Some(ending(&episode, false, now));
            }
        }
        if let Some(event) = ended {
            self.record(event);
        }
    }

    /// Closes sessions that have been silent for two hours, and forgets
    /// requests nobody answered. Called before each change and each query, so a
    /// quiet daemon still records a crash.
    fn prune(&self, now: i64) {
        let due = {
            let mut inner = self.lock();
            let stale: Vec<String> = inner
                .episodes
                .iter()
                .filter(|(_, episode)| episode.last_seen < now - STALE_SECS)
                .map(|(key, _)| key.clone())
                .collect();
            let mut due = Vec::new();
            for key in stale {
                if let Some(episode) = inner.episodes.remove(&key) {
                    due.push(ending(&episode, false, episode.last_seen));
                }
            }
            inner.requests.retain(|_, request| request.seen >= now - STALE_SECS);
            while inner.episodes.len() > MAX_EPISODES {
                let Some(oldest) = inner
                    .episodes
                    .iter()
                    .min_by_key(|(_, episode)| episode.last_seen)
                    .map(|(key, _)| key.clone())
                else {
                    break;
                };
                inner.episodes.remove(&oldest);
            }
            due
        };
        for event in due {
            self.record(event);
        }
    }

    // ── The approvals feed (the daemon's own bus signals) ────────────────────

    /// One `Approvals1.Requested` payload: remember what the request is about,
    /// so its `Resolved` can be recorded with a harness and a project.
    fn note_requested(&self, request: &Value, now: i64) {
        let id = request.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
        let kind = request.get("kind").and_then(Value::as_str).unwrap_or_default();
        let Some(id) = id else { return };
        if !matches!(kind, "permission" | "question" | "plan") {
            return;
        }
        let session = request.get("session").and_then(Value::as_str).unwrap_or_default();
        let (harness, machine, project) = self.session_fields(session);
        let mut inner = self.lock();
        if inner.requests.len() >= MAX_REQUESTS {
            inner.requests.clear();
        }
        inner.requests.insert(
            id.to_string(),
            Pending { kind: kind.to_string(), harness, machine, project, seen: now },
        );
    }

    /// One `Approvals1.Resolved`: a click allowed or denied, a rule allowed, a
    /// card went to the terminal, or a question was answered. Never the text.
    fn note_resolved(&self, id: &str, outcome: &str, now: i64) {
        let pending = self.lock().requests.remove(id);
        let Some(pending) = pending else { return };
        let event = match pending.kind.as_str() {
            "question" if outcome == "answered" => {
                Some(Event::question(now, &pending.harness, &pending.machine, &pending.project))
            }
            "permission" | "plan"
                if matches!(outcome, "allow" | "deny" | "rule" | "terminal" | "expired" | "gone") =>
            {
                Some(Event::decision(now, outcome, &pending.harness, &pending.machine, &pending.project))
            }
            _ => None,
        };
        if let Some(event) = event {
            self.record(event);
        }
    }

    fn session_fields(&self, session_id: &str) -> (String, String, String) {
        if let Some(session) = self.registry.get(session_id) {
            return (session.harness.clone(), session.machine.clone(), project_of(&session));
        }
        // A request for a session the registry does not know (yet): the id
        // still names the machine and the harness.
        let mut parts = session_id.splitn(3, '/');
        let machine = parts.next().unwrap_or_default();
        let harness = parts.next().unwrap_or_default();
        (harness.to_string(), machine.to_string(), String::new())
    }

    // ── The numbers ──────────────────────────────────────────────────────────

    /// Every machine the registry knows, as (id, label), for the recap's words.
    fn machines(&self) -> Vec<(String, String)> {
        let snapshot = self.registry.snapshot();
        snapshot
            .get("machines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|machine| {
                Some((
                    machine.get("id")?.as_str()?.to_string(),
                    machine.get("label")?.as_str()?.to_string(),
                ))
            })
            .collect()
    }

    fn events(&self) -> Vec<Event> {
        self.lock().events.clone()
    }

    /// `Stats(range)`, as JSON. None only when libc cannot say what day it is.
    pub(crate) fn stats(&self, range: clock::Range) -> Option<String> {
        self.stats_at(range, clock::now_secs())
    }

    fn stats_at(&self, range: clock::Range, now: i64) -> Option<String> {
        self.prune(now);
        let window = clock::window(range, now)?;
        let events = self.events();
        // `all` draws from its first event; the other ranges start at their own
        // first day even when nothing happened.
        let first_day = if range == clock::Range::All {
            events
                .iter()
                .filter(|event| event.at >= window.from && event.at < window.to)
                .filter_map(|event| clock::local(event.at))
                .min_by_key(|day| clock::date_key(*day))
        } else {
            None
        };
        let summary = stats::summarize(&events, &window, range.as_str(), first_day, &self.machines());
        Some(summary.to_json())
    }

    /// `Week(offset)`: the same numbers for that Monday–Sunday week, plus two or
    /// three plain facts.
    pub(crate) fn week(&self, offset: u32) -> Option<String> {
        self.week_at(offset, clock::now_secs())
    }

    fn week_at(&self, offset: u32, now: i64) -> Option<String> {
        self.prune(now);
        let window = clock::week_window(offset, now)?;
        let events = self.events();
        let summary = stats::summarize(&events, &window, "week", None, &self.machines());
        let facts = summary.facts();
        Some(
            serde_json::json!({
                "weekStart": clock::date_key(window.from_date),
                "weekEnd": clock::date_key(window.to_date),
                "offset": offset,
                "stats": &summary,
                "facts": facts,
            })
            .to_string(),
        )
    }
}

/// Serves `org.coucou.Recap1`, watches the registry and the approvals signals,
/// and starts recording. Returns once the interface is registered.
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
    let path = coucou_core::platform::local_dir().join(FILE);
    let recap = Arc::new(Recap::at(path, registry.clone()));
    conn.object_server()
        .at(crate::OBJECT_PATH, iface::Recap1::new(recap.clone()))
        .await?;
    spawn_registry(registry, recap.clone());
    spawn_approvals(conn.clone(), recap);
    Ok(())
}

/// The identity a session keeps across a rename: its native id, else its pane,
/// else the registry id itself.
fn key_of(session: &Session) -> String {
    if let Some(native) = session.native_id.as_deref().filter(|native| !native.is_empty()) {
        return format!("native:{native}");
    }
    if let Some(pane) = &session.pane {
        return format!("pane:{}", pane.id);
    }
    session.id.clone()
}

/// The project's name: the project register's id when the session has one, else
/// the last component of its working folder. Never the path.
fn project_of(session: &Session) -> String {
    if let Some(project) = session.project.as_deref() {
        let clean = clean_name(project);
        if !clean.is_empty() {
            return clean;
        }
    }
    let cwd = session.cwd.as_deref().unwrap_or_default();
    let last = cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    clean_name(last)
}

fn clean_name(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(64).collect::<String>().trim().to_string()
}

fn ending(episode: &Episode, error: bool, at: i64) -> Event {
    let seconds = at.saturating_sub(episode.working_since).max(0);
    if error {
        Event::error(at, &episode.harness, &episode.machine, &episode.project, seconds)
    } else {
        Event::finish(at, &episode.harness, &episode.machine, &episode.project, seconds)
    }
}

/// Follows the registry for the daemon's lifetime. A lagging subscriber loses
/// intermediate states, never the daemon: the next change is still recorded.
fn spawn_registry(registry: Arc<Registry>, recap: Arc<Recap>) {
    tokio::spawn(async move {
        let mut changes = registry.subscribe();
        loop {
            match changes.recv().await {
                Ok(change) => recap.observe_change(change, clock::now_secs()),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(dropped)) => {
                    eprintln!("recap: registry changes fell behind by {dropped}");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
        }
    });
}

/// Follows the daemon's own `Approvals1` signals. The approvals module emits
/// `Requested`/`Resolved` already; listening on the bus observes them without
/// changing that package or asking it for a callback.
fn spawn_approvals(conn: zbus::Connection, recap: Arc<Recap>) {
    tokio::spawn(async move {
        let Some(destination) = conn.unique_name().map(|name| name.to_string()) else { return };
        let proxy = match zbus::Proxy::new(&conn, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Approvals1").await {
            Ok(proxy) => proxy,
            Err(err) => {
                eprintln!("recap: approvals signals unavailable: {err}");
                return;
            }
        };
        let mut requested = match proxy.receive_signal("Requested").await {
            Ok(stream) => stream,
            Err(err) => {
                eprintln!("recap: approvals signals unavailable: {err}");
                return;
            }
        };
        let mut resolved = match proxy.receive_signal("Resolved").await {
            Ok(stream) => stream,
            Err(err) => {
                eprintln!("recap: approvals signals unavailable: {err}");
                return;
            }
        };
        loop {
            tokio::select! {
                message = next_signal(&mut requested) => {
                    let Some(message) = message else { return };
                    // The request JSON is read for ids and names; it is never
                    // logged and never written.
                    if let Ok(json) = message.body().deserialize::<String>() {
                        if let Ok(value) = serde_json::from_str::<Value>(&json) {
                            recap.note_requested(&value, clock::now_secs());
                        }
                    }
                }
                message = next_signal(&mut resolved) => {
                    let Some(message) = message else { return };
                    if let Ok((id, outcome, _by)) = message.body().deserialize::<(String, String, String)>() {
                        recap.note_resolved(&id, &outcome, clock::now_secs());
                    }
                }
            }
        }
    });
}

/// One signal, as a future. zbus re-exports `futures_core` only, so the stream
/// is polled directly rather than through a `StreamExt` dependency.
async fn next_signal(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<zbus::Message> {
    use std::future::poll_fn;
    use std::pin::Pin;
    use zbus::export::futures_core::Stream;
    poll_fn(|context| Pin::new(&mut *stream).poll_next(context)).await
}
