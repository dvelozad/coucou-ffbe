//! The relay server and the approval queue (DESIGN.md 5.3; spike 4).
//! Owner: Phase 1 worker "approvals". Feeds the registry; serves Approvals1.
//!
//! Three jobs, in three files:
//!
//! * `relay.rs` — the Unix socket `coucou-hook` writes to, and the one line it
//!   reads back;
//! * `queue.rs` — the rules that end a request (one answer wins, nobody blocks an
//!   agent, nothing is approved without a click);
//! * `iface.rs` — `org.coucou.Approvals1`, a thin adapter over the queue.
//!
//! This file is the seam: it turns hook events into registry updates, keeps the
//! sessions' `blocked` state and the pending list in step with the queue, and
//! emits `Requested`/`Resolved`.
//!
//! **Why not upstream's `pipe.rs`.** It is reachable (`coucou-core::pipe`) and its
//! wire protocol is what the relay speaks, but it is the *app's* half of the
//! protocol: it expects a webview to acknowledge a card, keeps its own pending map
//! keyed by an id it invents, and emits `hook`/`approval-expired` on the shim bus.
//! Reusing it would put the 800 ms / 108 s / one-answer rules in two places (the
//! presenter queue here and its own `wait_for_decision`), drag three subsystems
//! owned by other packages into the approvals path (`herdr::observe`, `recap`,
//! `session_window`), and give every request two ids. The protocol it would save
//! us from writing is thirteen lines (`read_payload` and `write_line`), and the
//! end-to-end test runs the real relay binary, so a protocol change upstream is
//! caught by the test rather than by a merge.

pub mod iface;
mod queue;
mod relay;
mod timefmt;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tokio::sync::oneshot;
use zbus::object_server::SignalEmitter;

use crate::registry::{
    session_id, BlockedOn, PaneRef, Registry, Session, State, Step, Update,
};

use queue::{Event, Incoming, Kind, Now, Outcome, Signal, Timings};

/// The one-line step summary: enough to see what an agent is doing, never the
/// file's contents or the prompt.
const MAX_STEP: usize = 120;
/// The relay caps every field at 2,000 chars; a native client may not, so this is
/// the daemon's own bound. The command stays verbatim below it (newlines and all).
const MAX_COMMAND: usize = 2_000;
const RECORDED: usize = 256;

/// The running queue, so a bus adapter that needs a figure can ask for it
/// (`Daemon1.Status` wants the presenter count). Set once by `start`.
static CURRENT: std::sync::OnceLock<Arc<Approvals>> = std::sync::OnceLock::new();

pub fn current() -> Option<Arc<Approvals>> {
    CURRENT.get().cloned()
}

pub struct Approvals {
    queue: queue::Queue,
    registry: Arc<Registry>,
    /// Absent in tests: the queue and the registry are the same code path, only
    /// the signals are skipped.
    emitter: Option<SignalEmitter<'static>>,
    /// The last signals, so a test can look at them after the fact.
    recorded: Mutex<Vec<Signal>>,
}

impl Approvals {
    /// Tests build the queue and the registry without a bus; production goes
    /// through `with_emitter` below.
    #[cfg(test)]
    pub fn new(registry: Arc<Registry>, timings: Timings) -> Self {
        Approvals {
            queue: queue::Queue::new(timings),
            registry,
            emitter: None,
            recorded: Mutex::new(Vec::new()),
        }
    }

    fn with_emitter(registry: Arc<Registry>, timings: Timings, emitter: SignalEmitter<'static>) -> Self {
        Approvals {
            queue: queue::Queue::new(timings),
            registry,
            emitter: Some(emitter),
            recorded: Mutex::new(Vec::new()),
        }
    }

    /// Test-only window into what the bus would have heard.
    #[cfg(test)]
    pub(crate) fn signals(&self) -> Vec<Signal> {
        self.recorded.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    // ── Hook events into the registry ─────────────────────────────────────────

    /// One relay event that needs no answer.
    pub(crate) async fn on_hook(&self, payload: &Value) {
        let Some(event) = payload.get("hook_event_name").and_then(Value::as_str) else { return };
        let Some(native) = native_id(payload) else { return };
        self.apply_event(payload, event, native);
    }

    /// A permission request, a question, or both: the relay waits for the line.
    /// Returns the request id, or None when there is no session to attach it to
    /// (the reply sender is dropped, which closes the connection: terminal asks).
    pub(crate) async fn permission(
        &self,
        payload: &Value,
        reply: oneshot::Sender<Option<String>>,
    ) -> Option<String> {
        self.on_hook(payload).await;
        let native = native_id(payload)?;
        let harness = harness_of(payload);
        let (kind, tool, command, questions) = request_parts(payload);
        let incoming = Incoming {
            session: session_id("local", &harness, native),
            kind,
            tool,
            command,
            questions,
            reply,
        };
        let mut signals = Vec::new();
        let id = self.queue.enqueue(Now::now(), incoming, &mut signals);
        self.apply(signals).await;
        Some(id)
    }

    fn apply_event(&self, payload: &Value, event: &str, native: &str) {
        let harness = harness_of(payload);
        let kind = kind_of(&harness);
        let id = session_id("local", &harness, native);
        let now = timefmt::rfc3339(SystemTime::now());

        if event == "SessionEnd" {
            match self.registry.get(&id) {
                // herdr still sees the pane: the session is not ours to delete.
                Some(session) if session.sources.iter().any(|s| s == "herdr") => {
                    let when = now.clone();
                    self.registry.apply(Update::Edit(
                        id,
                        Box::new(move |s| {
                            s.state = State::Gone;
                            s.blocked_on = None;
                            s.last_activity = Some(when);
                        }),
                    ));
                }
                Some(_) => self.registry.apply(Update::Remove(id)),
                None => {}
            }
            return;
        }

        let state = state_of(event);
        let blocked = blocked_of(event, payload);
        let step = step_of(payload, event, &now);
        let cwd = text(payload, "cwd");
        let pane = pane_of(payload);

        // herdr may have seen this agent first, under a provisional
        // `pane:<id>` key: the relay knows both the pane and the native id, so
        // the provisional session becomes this one (one session, both sources).
        if self.registry.get(&id).is_none() {
            if let Some(p) = pane.as_ref() {
                if let Some(existing) = self.registry.by_pane("local", &p.id) {
                    if existing.native_id.is_none() && existing.id.contains("/pane:") {
                        self.registry.apply(Update::Rename { from: existing.id.clone(), to: id.clone() });
                        let native_id = native.to_string();
                        self.registry.apply(Update::Edit(id.clone(), Box::new(move |s| s.native_id = Some(native_id))));
                    }
                }
            }
        }

        if self.registry.get(&id).is_some() {
            let when = now;
            self.registry.apply(Update::Edit(
                id,
                Box::new(move |s| {
                    s.add_source("hook");
                    if let Some(cwd) = cwd {
                        s.cwd = Some(cwd);
                    }
                    if let Some(pane) = pane {
                        merge_pane(s, pane);
                    }
                    if let Some(state) = state {
                        s.state = state;
                        // Every state-changing event also settles whatever the
                        // session was blocked on; a permission event re-sets it.
                        s.blocked_on = blocked;
                        if state == State::Done {
                            s.seen = false;
                        }
                    }
                    if let Some(step) = step {
                        s.push_step(step);
                    }
                    s.last_activity = Some(when);
                }),
            ));
            return;
        }

        let mut session = Session::new("local", &harness, &kind, native);
        session.native_id = Some(native.to_string());
        session.harness_label = label_of(&harness).to_string();
        session.cwd = cwd;
        session.pane = pane;
        session.started_at = Some(now.clone());
        session.last_activity = Some(now);
        session.state = state.unwrap_or(State::Idle);
        session.blocked_on = blocked;
        session.seen = session.state != State::Done;
        session.add_source("hook");
        if let Some(step) = step {
            session.push_step(step);
        }
        self.registry.apply(Update::Upsert(session));
    }

    // ── Queue adapters (what Approvals1 calls) ─────────────────────────────────

    pub(crate) async fn register(&self, surface: &str) -> String {
        self.queue.register(Now::now(), surface)
    }

    /// How many surfaces can show a card now (`Daemon1.Status`).
    pub fn presenters(&self) -> usize {
        self.queue.live_presenters(Now::now())
    }

    /// Whether the relay socket is being served (`Daemon1.Status`).
    pub fn relay_listening(&self) -> bool {
        relay::listening()
    }

    pub(crate) async fn heartbeat(&self, token: &str) {
        if !self.queue.heartbeat(Now::now(), token) {
            eprintln!("approvals: Heartbeat for an unknown presenter token");
        }
    }

    pub(crate) async fn unregister(&self, token: &str) {
        if !self.queue.unregister(token) {
            eprintln!("approvals: UnregisterPresenter for an unknown token");
        }
    }

    pub(crate) async fn shown(&self, token: &str, id: &str) -> bool {
        let shown = self.queue.shown(Now::now(), token, id);
        if shown {
            self.sync_pending();
        }
        shown
    }

    pub(crate) async fn decide(&self, token: &str, id: &str, decision: &str) -> Option<Duration> {
        let mut signals = Vec::new();
        let decided = self.queue.decide(Now::now(), token, id, decision, &mut signals);
        if !signals.is_empty() {
            self.apply(signals).await;
        }
        decided
    }

    pub(crate) async fn answer(&self, token: &str, id: &str, answers: &Value) -> Option<Duration> {
        let mut signals = Vec::new();
        let answered = self.queue.answer(Now::now(), token, id, answers, &mut signals);
        if !signals.is_empty() {
            self.apply(signals).await;
        }
        answered
    }

    pub(crate) async fn hand_back(&self, token: &str, id: &str) -> bool {
        let mut signals = Vec::new();
        let handed = self.queue.hand_back(Now::now(), token, id, &mut signals);
        if !signals.is_empty() {
            self.apply(signals).await;
        }
        handed
    }

    pub(crate) async fn relay_gone(&self, id: &str) {
        let mut signals = Vec::new();
        self.queue.relay_gone(Now::now(), id, &mut signals);
        if !signals.is_empty() {
            self.apply(signals).await;
        }
    }

    pub(crate) fn deadline(&self, id: &str) -> Option<std::time::Instant> {
        self.queue.deadline(id)
    }

    pub(crate) async fn pending_json(&self) -> String {
        serde_json::to_string(&self.queue.pending()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Ends whatever is past its deadline. `watch` calls this at the deadline;
    /// the sweeper calls it as a safety net.
    pub(crate) async fn sweep(&self) {
        let mut signals = Vec::new();
        if self.queue.sweep(Now::now(), &mut signals) > 0 {
            self.apply(signals).await;
        }
    }

    // ── Signals, registry bookkeeping, recording ───────────────────────────────

    async fn apply(&self, signals: Vec<Signal>) {
        self.sync_pending();
        for signal in &signals {
            self.note_session(signal);
            self.record(signal);
            self.emit(signal).await;
        }
    }

    /// A request blocks its session; resolving one unblocks it, or leaves it
    /// blocked on the next card in the same session. The agent's own next event
    /// settles the rest.
    fn note_session(&self, signal: &Signal) {
        let (state, blocked) = match &signal.event {
            Event::Requested(_) => match self.queue.pending_kind(&signal.session) {
                Some(kind) => (State::Blocked, Some(blocked_on_kind(kind))),
                // Already resolved (no presenter): the Resolved that follows sets
                // the state; do not resurrect a block for a card nobody saw.
                None => return,
            },
            Event::Resolved { outcome, .. } => match self.queue.pending_kind(&signal.session) {
                Some(kind) => (State::Blocked, Some(blocked_on_kind(kind))),
                None => match outcome {
                    Outcome::Allow | Outcome::Deny | Outcome::Answered | Outcome::Gone => {
                        (State::Working, None)
                    }
                    Outcome::Terminal | Outcome::Expired => (State::Blocked, Some(BlockedOn::Terminal)),
                },
            },
        };
        let id = signal.session.clone();
        self.registry.apply(Update::Edit(
            id,
            Box::new(move |s| {
                s.state = state;
                s.blocked_on = blocked;
            }),
        ));
    }

    fn sync_pending(&self) {
        self.registry.apply(Update::Pending(self.queue.pending()));
    }

    fn record(&self, signal: &Signal) {
        let mut recorded = self.recorded.lock().unwrap_or_else(|p| p.into_inner());
        recorded.push(signal.clone());
        if recorded.len() > RECORDED {
            recorded.remove(0);
        }
    }

    async fn emit(&self, signal: &Signal) {
        let Some(emitter) = &self.emitter else { return };
        match &signal.event {
            Event::Requested(request) => {
                iface::emit_requested(emitter, &request.to_string()).await;
            }
            Event::Resolved { id, outcome, by } => {
                iface::emit_resolved(emitter, id, outcome.as_str(), by).await;
            }
        }
    }
}

/// One task per request, sleeping exactly until its next deadline. This is what
/// makes "no Shown within 800 ms" 800 ms rather than the next sweep tick; it
/// ends by itself when the request is resolved.
pub(crate) fn watch(app: Arc<Approvals>, id: String) {
    tokio::spawn(async move {
        loop {
            let Some(deadline) = app.deadline(&id) else { return };
            let wait = deadline.saturating_duration_since(std::time::Instant::now());
            if wait.is_zero() {
                app.sweep().await;
                // The sweep ends it; this only keeps a pathological case from
                // spinning the task.
                tokio::time::sleep(Duration::from_millis(2)).await;
            } else {
                tokio::time::sleep(wait).await;
            }
        }
    });
}

/// A slow safety net behind `watch` (a task that was somehow lost must not leave
/// a card up for ever). Deadlines are met by `watch`, not by this tick.
pub(crate) fn spawn_sweeper(app: Arc<Approvals>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            app.sweep().await;
        }
    });
}

/// Starts the relay socket and the queue, and serves org.coucou.Approvals1.
/// Returns once the interface is registered.
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let app = Arc::new(Approvals::with_emitter(registry, Timings::default(), emitter));
    let _ = CURRENT.set(app.clone());
    conn.object_server()
        .at(crate::OBJECT_PATH, iface::Approvals1::new(app.clone()))
        .await?;

    match relay::socket_path() {
        Some(path) => {
            let app = app.clone();
            tokio::spawn(async move { relay::run(app, path).await });
        }
        None => eprintln!("approvals: no private XDG_RUNTIME_DIR; the relay socket is off"),
    }
    spawn_sweeper(app);
    Ok(())
}

// ── Hook payload mapping ──────────────────────────────────────────────────────

fn native_id(payload: &Value) -> Option<&str> {
    payload.get("session_id").and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// `coucou_agent` first (the relay's `--agent`, or one it inferred), then
/// `coucou_kind`, then Claude Code: the same precedence as the relay's own
/// `agent_tag` (docs/AGENTS.md).
fn harness_of(payload: &Value) -> String {
    if let Some(agent) = payload.get("coucou_agent").and_then(Value::as_str) {
        if valid_harness(agent) {
            return agent.to_string();
        }
    }
    match payload.get("coucou_kind").and_then(Value::as_str) {
        Some("agy_pre_tool") => "antigravity".to_string(),
        Some(kind) if valid_harness(kind) => kind.to_string(),
        _ => "claude".to_string(),
    }
}

/// `^[a-z0-9-]{1,24}$`: an invalid tag is ignored, not trusted (docs/AGENTS.md).
fn valid_harness(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 24
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The hook format / herdr agent kind: variants share their base agent's kind.
fn kind_of(harness: &str) -> String {
    match harness {
        "fcc-claude" | "claude-omni" | "claude-desktop" => "claude".to_string(),
        "antigravity" => "agy".to_string(),
        other => other.to_string(),
    }
}

/// A display name until the harness registry (DESIGN.md 5.4) replaces this table.
fn label_of(harness: &str) -> &str {
    match harness {
        "claude" => "Claude Code",
        "fcc-claude" => "Claude (fcc)",
        "claude-omni" => "Claude (omni)",
        "claude-desktop" => "Claude Desktop",
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        "gemini" => "Gemini CLI",
        "copilot" => "GitHub Copilot CLI",
        "muse" => "Muse Code",
        "cursor" => "Cursor",
        "amp" => "Amp",
        "hermes" => "Hermes",
        other => other,
    }
}

fn state_of(event: &str) -> Option<State> {
    Some(match event {
        "SessionStart" => State::Idle,
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "SubagentStart"
        | "SubagentStop" => State::Working,
        "PermissionRequest" => State::Blocked,
        "Stop" => State::Done,
        "StopFailure" => State::Error,
        "Interrupt" => State::Idle,
        // Notification, StatusLine and anything a harness adds later: the state
        // they leave behind is not ours to guess.
        _ => return None,
    })
}

fn blocked_of(event: &str, payload: &Value) -> Option<BlockedOn> {
    if event != "PermissionRequest" {
        return None;
    }
    Some(match request_kind(payload) {
        Kind::Permission => BlockedOn::Approval,
        Kind::Question => BlockedOn::Question,
    })
}

fn blocked_on_kind(kind: Kind) -> BlockedOn {
    match kind {
        Kind::Permission => BlockedOn::Approval,
        Kind::Question => BlockedOn::Question,
    }
}

fn request_kind(payload: &Value) -> Kind {
    match payload.get("tool_name").and_then(Value::as_str) {
        Some("AskUserQuestion") => Kind::Question,
        _ => Kind::Permission,
    }
}

/// `(kind, tool, command, questions)`, the contract's Request without the ids.
fn request_parts(payload: &Value) -> (Kind, Option<String>, Option<String>, Option<Value>) {
    let tool = payload.get("tool_name").and_then(Value::as_str).map(str::to_string);
    let kind = request_kind(payload);
    if kind == Kind::Question {
        // The questions travel verbatim: the UI renders them, and the relay
        // checks the answer against exactly these options.
        let questions = payload.get("tool_input").and_then(|i| i.get("questions")).cloned();
        return (kind, tool, None, questions);
    }
    let command = payload
        .get("tool_input")
        .and_then(summary)
        .map(|s| cap_bytes(s, MAX_COMMAND));
    (kind, tool, command, None)
}

/// A step for the ticker: tool name and one short line. Never the file's
/// contents, never a question's text.
fn step_of(payload: &Value, event: &str, at: &str) -> Option<Step> {
    if !matches!(event, "PreToolUse" | "PostToolUse" | "PostToolUseFailure") {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str)?;
    if tool == "AskUserQuestion" {
        return None;
    }
    let text = match payload.get("tool_input").and_then(summary) {
        Some(detail) => format!("{tool} {detail}"),
        None => tool.to_string(),
    };
    Some(Step { at: at.to_string(), kind: "tool".to_string(), text: one_line(&text, MAX_STEP) })
}

/// The first of the fields that says what a tool is about to touch, in the order
/// that makes the card readable.
fn summary(input: &Value) -> Option<&str> {
    const KEYS: &[&str] = &["command", "file_path", "notebook_path", "path", "pattern", "url", "query", "description"];
    KEYS.iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
}

fn text(payload: &Value, key: &str) -> Option<String> {
    payload.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The relay forwards herdr's pane id (`w4:pB`, spike 4 §2). Which tab that pane
/// is in is herdr's topology and not in the payload, so `tab` stays empty until
/// the herdr link fills the pane in; an existing richer PaneRef is kept.
fn pane_of(payload: &Value) -> Option<PaneRef> {
    let id = text(payload, "herdr_pane")?;
    let workspace = id.split_once(':').map(|(w, _)| w).unwrap_or_default().to_string();
    Some(PaneRef { id, workspace, tab: String::new() })
}

fn merge_pane(session: &mut Session, pane: PaneRef) {
    if session.pane.as_ref().map(|p| p.id.as_str()) != Some(pane.id.as_str()) {
        session.pane = Some(pane);
    }
}

/// One line, at most `max` characters: the ticker's steps and the log's surface
/// names must not be able to forge a line or wrap the view.
pub(crate) fn one_line(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max));
    let mut used = 0;
    let mut space = false;
    for c in s.chars() {
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            space = true;
            continue;
        }
        if space && used > 0 && used < max {
            out.push(' ');
            used += 1;
        }
        space = false;
        if used >= max {
            break;
        }
        out.push(c);
        used += 1;
    }
    out.trim().to_string()
}

/// At most `max` bytes, cut on a character boundary, newlines kept: a command is
/// shown verbatim because that is what will run.
fn cap_bytes(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

#[cfg(test)]
mod mapping_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_harness_comes_from_the_relay_or_defaults_to_claude() {
        assert_eq!(harness_of(&json!({})), "claude");
        assert_eq!(harness_of(&json!({ "coucou_agent": "fcc-claude" })), "fcc-claude");
        assert_eq!(harness_of(&json!({ "coucou_agent": "claude-desktop" })), "claude-desktop");
        // An invalid tag is ignored, never trusted.
        assert_eq!(harness_of(&json!({ "coucou_agent": "Bad Tag" })), "claude");
        assert_eq!(harness_of(&json!({ "coucou_agent": "" })), "claude");
        assert_eq!(harness_of(&json!({ "coucou_agent": "UPPER" })), "claude");
        let too_long = "x".repeat(25);
        assert_eq!(harness_of(&json!({ "coucou_agent": too_long })), "claude");
        // Antigravity tags its PreToolUse; the pane is not a harness name.
        assert_eq!(harness_of(&json!({ "coucou_kind": "agy_pre_tool" })), "antigravity");
        assert_eq!(harness_of(&json!({ "coucou_kind": "" })), "claude");
        assert_eq!(harness_of(&json!({ "coucou_agent": "Gemini" })), "claude");
    }

    #[test]
    fn variants_share_their_base_kind() {
        assert_eq!(kind_of("fcc-claude"), "claude");
        assert_eq!(kind_of("claude-desktop"), "claude");
        assert_eq!(kind_of("antigravity"), "agy");
        assert_eq!(kind_of("codex"), "codex");
        assert_eq!(kind_of("my-tool"), "my-tool");
        assert_eq!(label_of("claude"), "Claude Code");
        assert_eq!(label_of("my-tool"), "my-tool");
    }

    #[test]
    fn event_kinds_map_to_states() {
        assert_eq!(state_of("SessionStart"), Some(State::Idle));
        assert_eq!(state_of("UserPromptSubmit"), Some(State::Working));
        assert_eq!(state_of("PreToolUse"), Some(State::Working));
        assert_eq!(state_of("PostToolUseFailure"), Some(State::Working));
        assert_eq!(state_of("PermissionRequest"), Some(State::Blocked));
        assert_eq!(state_of("Stop"), Some(State::Done));
        assert_eq!(state_of("StopFailure"), Some(State::Error));
        assert_eq!(state_of("Interrupt"), Some(State::Idle));
        assert_eq!(state_of("Notification"), None);
        assert_eq!(state_of("StatusLine"), None);
        assert_eq!(state_of("SomethingNew"), None);
    }

    #[test]
    fn a_permission_request_blocks_on_an_approval_or_a_question() {
        assert_eq!(blocked_of("PermissionRequest", &json!({ "tool_name": "Bash" })), Some(BlockedOn::Approval));
        assert_eq!(
            blocked_of("PermissionRequest", &json!({ "tool_name": "AskUserQuestion" })),
            Some(BlockedOn::Question)
        );
        assert_eq!(blocked_of("PreToolUse", &json!({ "tool_name": "Bash" })), None);
    }

    #[test]
    fn a_request_carries_the_command_or_the_path_but_never_a_file_body() {
        let (kind, tool, command, questions) = request_parts(&json!({
            "tool_name": "Bash",
            "tool_input": { "command": "cargo test -p core" },
        }));
        assert_eq!(kind, Kind::Permission);
        assert_eq!(tool.as_deref(), Some("Bash"));
        assert_eq!(command.as_deref(), Some("cargo test -p core"));
        assert!(questions.is_none());

        let (_, _, command, _) = request_parts(&json!({
            "tool_name": "Write",
            "tool_input": { "file_path": "src/main.rs", "content": "secret" },
        }));
        assert_eq!(command.as_deref(), Some("src/main.rs"));

        let (kind, _, command, questions) = request_parts(&json!({
            "tool_name": "AskUserQuestion",
            "tool_input": { "questions": [{ "question": "Which branch?" }] },
        }));
        assert_eq!(kind, Kind::Question);
        assert!(command.is_none(), "a question is not a command");
        assert_eq!(questions.expect("questions")[0]["question"], "Which branch?");
    }

    #[test]
    fn a_step_is_a_tool_and_one_line_and_nothing_else() {
        let step = step_of(
            &json!({ "tool_name": "Bash", "tool_input": { "command": "git status\nrm -rf /" } }),
            "PreToolUse",
            "2026-12-03T19:30:00Z",
        )
        .expect("a step");
        assert_eq!(step.text, "Bash git status rm -rf /");
        assert_eq!(step.kind, "tool");

        // A Write's step is the path: the file's body never leaves the relay.
        let step = step_of(
            &json!({ "tool_name": "Write", "tool_input": { "file_path": "a.txt", "content": "x".repeat(5000) } }),
            "PostToolUse",
            "t",
        )
        .expect("a step");
        assert_eq!(step.text, "Write a.txt");

        // Questions and non-tool events add no step.
        assert!(step_of(&json!({ "tool_name": "AskUserQuestion" }), "PreToolUse", "t").is_none());
        assert!(step_of(&json!({ "tool_name": "Bash" }), "Stop", "t").is_none());
        assert!(step_of(&json!({}), "PreToolUse", "t").is_none());
    }

    #[test]
    fn steps_are_bounded_and_flat() {
        let long = json!({ "tool_name": "Bash", "tool_input": { "command": "é".repeat(500) } });
        let step = step_of(&long, "PreToolUse", "t").expect("a step");
        assert!(step.text.chars().count() <= MAX_STEP);
        assert!(!step.text.contains('\n'));
        assert!(one_line("a\tb\nc\u{2028}d", 20) == "a b c d");
    }

    #[test]
    fn a_command_keeps_its_newlines_and_its_end() {
        assert_eq!(cap_bytes("a\nb", MAX_COMMAND), "a\nb");
        let long = "x".repeat(MAX_COMMAND + 10);
        let cut = cap_bytes(&long, MAX_COMMAND);
        assert!(cut.ends_with('…'));
        assert_eq!(cut.chars().count(), MAX_COMMAND + 1);
        // Never split a character.
        let wide = "é".repeat(MAX_COMMAND);
        assert!(cap_bytes(&wide, MAX_COMMAND).chars().all(|c| c == 'é' || c == '…'));
    }

    #[test]
    fn a_pane_id_becomes_a_pane_with_an_unknown_tab() {
        let pane = pane_of(&json!({ "herdr_pane": "w4:pB" })).expect("a pane");
        assert_eq!(pane.id, "w4:pB");
        assert_eq!(pane.workspace, "w4");
        assert_eq!(pane.tab, "");
        assert!(pane_of(&json!({ "herdr_pane": "" })).is_none());
        assert!(pane_of(&json!({})).is_none());

        // herdr's richer pane is kept when the id matches.
        let mut session = Session::new("local", "claude", "claude", "abc");
        session.pane = Some(PaneRef { id: "w4:pB".into(), workspace: "w4".into(), tab: "w4:t1".into() });
        merge_pane(&mut session, PaneRef { id: "w4:pB".into(), workspace: "w4".into(), tab: String::new() });
        assert_eq!(session.pane.expect("pane").tab, "w4:t1");
    }
}
