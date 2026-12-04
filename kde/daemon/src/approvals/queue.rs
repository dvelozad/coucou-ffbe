//! The approval queue: what waits for a human, and the rules that end it.
//!
//! Design.md 5.3 and CONTRACT.md ("Behaviour the contract promises") make four
//! promises, and all of them are decided here, in one place:
//!
//! 1. an agent is never blocked: a request nobody can show goes back to its
//!    terminal at once (`ACK` after the enqueue, `DECISION` after `Shown`);
//! 2. exactly one answer wins, whichever of a click, `HandBack`, the terminal or
//!    expiry arrives first;
//! 3. nothing is approved without a click that carries a presenter token and
//!    arrives after the card has been on screen for `Timings::click` — except a
//!    recorded allow rule (`Outcome::Rule`), whose click was the user's when the
//!    rule was made (CONTRACT.md 1.6);
//! 4. `Resolved` is emitted once per request.
//!
//! This module holds no I/O and no bus handle: it returns [`Signal`]s and sends
//! the relay's one-line answer through the request's channel, so the relay
//! server, the D-Bus adapter and the tests all drive the same state machine.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::one_line;
use super::timefmt::rfc3339;

/// The clock both ways: monotonic for the deadlines, wall-clock for the JSON a
/// surface shows. A test builds both from one base so it can move time at will.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub mono: Instant,
    pub wall: SystemTime,
}

impl Now {
    pub fn now() -> Self {
        Now { mono: Instant::now(), wall: SystemTime::now() }
    }

    /// Test-only: the queue's deadlines are checked at the instant a caller
    /// passes, so a test can jump to any point without sleeping.
    #[cfg(test)]
    pub fn after(self, d: Duration) -> Self {
        Now { mono: self.mono + d, wall: self.wall + d }
    }
}

/// The four numbers the contract fixes. Tests shrink them; production uses
/// `Default`.
#[derive(Clone, Copy, Debug)]
pub struct Timings {
    /// A presenter has this long to say the card is on screen.
    pub ack: Duration,
    /// A shown card has this long before the terminal takes over. Under the
    /// relay's own 110 s, so the daemon always answers first.
    pub decision: Duration,
    /// A presenter is alive while it has sent `Heartbeat` within this long.
    pub heartbeat: Duration,
    /// No decision is accepted for this long after `Shown`: a click that fast is
    /// not a considered click (CONTRACT.md, ClickEvidence).
    pub click: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Timings {
            ack: Duration::from_millis(800),
            decision: Duration::from_secs(108),
            heartbeat: Duration::from_secs(5),
            click: Duration::from_millis(600),
        }
    }
}

/// A typed ("Other…") answer is one field, not a document. CONTRACT.md 1.6.
pub const MAX_ANSWER_TEXT: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Permission,
    Question,
    /// `ExitPlanMode`: a permission request that also carries the plan text a
    /// UI shows before Approve or Keep planning (CONTRACT.md 1.6).
    Plan,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Permission => "permission",
            Kind::Question => "question",
            Kind::Plan => "plan",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Allow,
    Deny,
    Answered,
    Terminal,
    Expired,
    Gone,
    /// Allowed by a recorded rule: the click was the rule's (CONTRACT.md 1.6).
    Rule,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Allow => "allow",
            Outcome::Deny => "deny",
            Outcome::Answered => "answered",
            Outcome::Terminal => "terminal",
            Outcome::Expired => "expired",
            Outcome::Gone => "gone",
            Outcome::Rule => "rule",
        }
    }
}

/// What the bus layer has to emit, in order. `session` and `kind` are bookkeeping
/// for the registry, not part of the signal.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub session: String,
    pub kind: Kind,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `Requested(json)`: the contract's Request.
    Requested(Value),
    /// `Resolved(request, outcome, by)`.
    Resolved { id: String, outcome: Outcome, by: String },
}

/// What the relay server hands `enqueue`.
pub struct Incoming {
    pub session: String,
    /// The harness id (`claude`, `fcc-claude`, …) a rule is bound to.
    pub harness: String,
    /// The project folder a rule is bound to, from the hook's `cwd`.
    pub cwd: Option<String>,
    pub kind: Kind,
    pub tool: Option<String>,
    /// What is being authorised, verbatim (capped by the relay at 2,000 chars).
    pub command: Option<String>,
    /// `tool_input.questions`, only for `Kind::Question`.
    pub questions: Option<Value>,
    /// `tool_input.plan`, only for `Kind::Plan`.
    pub plan: Option<String>,
    /// A recorded rule that allows this request at once, if one matches.
    pub rule: Option<String>,
    /// The relay's one line: `allow`, `deny`, `{"answers":{…}}`, or `None` to
    /// close the connection and let the agent's terminal ask.
    pub reply: oneshot::Sender<Option<String>>,
}

/// What a decision needed to know, handed back so the caller can record a rule
/// from exactly the request that was allowed.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestInfo {
    pub id: String,
    pub harness: String,
    pub kind: Kind,
    pub tool: Option<String>,
    pub command: Option<String>,
    pub cwd: Option<String>,
}

#[derive(Clone, Debug)]
struct Presenter {
    surface: String,
    seen: Instant,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    /// Nobody has said the card is on screen yet.
    AwaitingShown,
    /// On screen since this instant; the decision clock runs from here.
    Shown(Instant),
}

struct Request {
    id: String,
    session: String,
    harness: String,
    cwd: Option<String>,
    kind: Kind,
    tool: Option<String>,
    command: Option<String>,
    questions: Option<Value>,
    plan: Option<String>,
    created: Instant,
    created_wall: SystemTime,
    expires_wall: SystemTime,
    phase: Phase,
    reply: Option<oneshot::Sender<Option<String>>>,
}

impl Request {
    fn json(&self) -> Value {
        let mut v = json!({
            "id": self.id,
            "session": self.session,
            "kind": self.kind.as_str(),
            "tool": self.tool,
            "command": self.command,
            "createdAt": rfc3339(self.created_wall),
            "expiresAt": rfc3339(self.expires_wall),
            "canHandBack": true,
        });
        // Only a question carries the questions (CONTRACT.md, Request).
        if let Some(questions) = &self.questions {
            v["questions"] = questions.clone();
        }
        // Only a plan carries its Markdown (CONTRACT.md, added in 1.6).
        if let Some(plan) = &self.plan {
            v["plan"] = Value::String(plan.clone());
        }
        v
    }

    fn info(&self) -> RequestInfo {
        RequestInfo {
            id: self.id.clone(),
            harness: self.harness.clone(),
            kind: self.kind,
            tool: self.tool.clone(),
            command: self.command.clone(),
            cwd: self.cwd.clone(),
        }
    }
}

#[derive(Default)]
struct Inner {
    /// Ordered so `Pending` and the snapshot are stable between calls.
    requests: BTreeMap<String, Request>,
    presenters: BTreeMap<String, Presenter>,
}

pub struct Queue {
    timings: Timings,
    inner: Mutex<Inner>,
    next: AtomicU64,
}

impl Queue {
    pub fn new(timings: Timings) -> Self {
        Queue { timings, inner: Mutex::new(Inner::default()), next: AtomicU64::new(1) }
    }

    /// Poisoning is not a reason to block every agent: the queue keeps working.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A new request. A matching allow rule ends it here (`Resolved(id,
    /// "rule", ruleId)`, the relay is told `allow`); otherwise, with no presenter
    /// alive, it goes to the terminal at once (`Resolved(id, "terminal", "")`,
    /// the relay is closed).
    pub fn enqueue(&self, now: Now, incoming: Incoming, out: &mut Vec<Signal>) -> String {
        let mut inner = self.lock();
        let id = format!("r-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let request = Request {
            id: id.clone(),
            session: incoming.session.clone(),
            harness: incoming.harness,
            cwd: incoming.cwd,
            kind: incoming.kind,
            tool: incoming.tool,
            command: incoming.command,
            questions: incoming.questions,
            plan: incoming.plan,
            created: now.mono,
            created_wall: now.wall,
            // The worst case until `Shown`: the card may still make it.
            expires_wall: now.wall + self.timings.ack + self.timings.decision,
            phase: Phase::AwaitingShown,
            reply: Some(incoming.reply),
        };
        let json = request.json();
        inner.requests.insert(id.clone(), request);
        out.push(Signal {
            session: incoming.session,
            kind: incoming.kind,
            event: Event::Requested(json),
        });
        // The rule's click was the user's click: no presenter is needed, and
        // the card is never shown (CONTRACT.md 1.6, exception to behaviour 3).
        if let Some(rule) = incoming.rule {
            finish(&mut inner, &id, Outcome::Rule, &rule, Some("allow".to_string()), out);
        } else if !alive(&inner, now.mono, self.timings.heartbeat) {
            finish(&mut inner, &id, Outcome::Terminal, "", None, out);
        }
        id
    }

    /// The card is on screen. Refused when the presenter is not alive or the
    /// request already missed its 800 ms window; the sweeper will end it.
    pub fn shown(&self, now: Now, token: &str, id: &str) -> bool {
        let mut inner = self.lock();
        if !presenter_alive(&inner, now.mono, token, self.timings.heartbeat) {
            return false;
        }
        let Some(request) = inner.requests.get_mut(id) else { return false };
        if let Phase::Shown(_) = request.phase {
            // A second surface showing the same card is fine; the clock started
            // with the first, so a card cannot be kept alive by re-showing it.
            return true;
        }
        if now.mono.saturating_duration_since(request.created) >= self.timings.ack {
            return false;
        }
        request.phase = Phase::Shown(now.mono);
        request.expires_wall = now.wall + self.timings.decision;
        true
    }

    /// Allow or deny. `Some((delay since Shown, what was decided))` when the
    /// decision was accepted; the info lets `DecideAlways` record its rule from
    /// the request that was actually allowed.
    pub fn decide(
        &self,
        now: Now,
        token: &str,
        id: &str,
        decision: &str,
        out: &mut Vec<Signal>,
    ) -> Option<(Duration, RequestInfo)> {
        let word = match decision.trim() {
            "allow" => "allow",
            "deny" => "deny",
            // "always" and anything else are the caller's error: the relay only
            // understands the two words, and "always" is remembered by the UI.
            _ => return None,
        };
        let mut inner = self.lock();
        let surface = inner.presenters.get(token)?.surface.clone();
        let request = inner.requests.get(id)?;
        // A question is answered, never allowed: allowing AskUserQuestion would
        // run the tool with no answer at all. A plan is a permission request.
        if !matches!(request.kind, Kind::Permission | Kind::Plan) {
            return None;
        }
        let Phase::Shown(at) = request.phase else { return None };
        let delay = now.mono.saturating_duration_since(at);
        if delay < self.timings.click {
            return None;
        }
        let info = request.info();
        let outcome = if word == "allow" { Outcome::Allow } else { Outcome::Deny };
        finish(&mut inner, id, outcome, &surface, Some(word.to_string()), out);
        Some((delay, info))
    }

    /// Answers to a question, as `{"answers":{question: label}}` (the relay
    /// validates the shape against what was asked and prints nothing if it does
    /// not fit, which asks the question in the terminal again).
    pub fn answer(
        &self,
        now: Now,
        token: &str,
        id: &str,
        answers: &Value,
        out: &mut Vec<Signal>,
    ) -> Option<Duration> {
        if !answers.is_object() {
            return None;
        }
        let mut inner = self.lock();
        let surface = inner.presenters.get(token)?.surface.clone();
        let request = inner.requests.get(id)?;
        if request.kind != Kind::Question {
            return None;
        }
        let Phase::Shown(at) = request.phase else { return None };
        let delay = now.mono.saturating_duration_since(at);
        if delay < self.timings.click {
            return None;
        }
        let line = json!({ "answers": answers }).to_string();
        finish(&mut inner, id, Outcome::Answered, &surface, Some(line), out);
        Some(delay)
    }

    /// A typed answer to a question ("Other…"): the text is the answer to the
    /// request's one question, and the reply is the same answers map `answer`
    /// builds, so the relay and Claude Code read it the same way.
    ///
    /// CONTRACT.md 1.6: a request with several questions is answered with
    /// `answer`, which carries every question; answering some of them with the
    /// same text would answer questions the user never saw.
    pub fn answer_text(
        &self,
        now: Now,
        token: &str,
        id: &str,
        text: &str,
        out: &mut Vec<Signal>,
    ) -> Option<Duration> {
        let text = clean_answer_text(text)?;
        let mut inner = self.lock();
        let surface = inner.presenters.get(token)?.surface.clone();
        let request = inner.requests.get(id)?;
        if request.kind != Kind::Question {
            return None;
        }
        let Phase::Shown(at) = request.phase else { return None };
        let delay = now.mono.saturating_duration_since(at);
        if delay < self.timings.click {
            return None;
        }
        let questions = request.questions.as_ref()?.as_array()?;
        if questions.len() != 1 {
            return None;
        }
        let question = questions[0].get("question").and_then(Value::as_str).filter(|q| !q.is_empty())?;
        let line = json!({ "answers": { question: text } }).to_string();
        finish(&mut inner, id, Outcome::Answered, &surface, Some(line), out);
        Some(delay)
    }

    /// "Reply in terminal": no line is written and the connection closes, so the
    /// agent asks in its own prompt. Not subject to `click`: handing a request
    /// back never decides anything.
    pub fn hand_back(&self, _now: Now, token: &str, id: &str, out: &mut Vec<Signal>) -> bool {
        let mut inner = self.lock();
        let Some(surface) = inner.presenters.get(token).map(|p| p.surface.clone()) else {
            return false;
        };
        let Some(request) = inner.requests.get(id) else { return false };
        if !matches!(request.phase, Phase::Shown(_)) {
            return false;
        }
        finish(&mut inner, id, Outcome::Terminal, &surface, None, out);
        true
    }

    /// The relay's connection closed: the agent was answered in its terminal, or
    /// it gave up. Either way the card is stale.
    pub fn relay_gone(&self, _now: Now, id: &str, out: &mut Vec<Signal>) -> bool {
        let mut inner = self.lock();
        if !inner.requests.contains_key(id) {
            return false;
        }
        finish(&mut inner, id, Outcome::Gone, "terminal", None, out);
        true
    }

    /// The instant this request must be ended at, or None once it is gone. The
    /// per-request watcher sleeps exactly this long, so the contract's 800 ms and
    /// 108 s are not rounded up to a sweep interval.
    pub fn deadline(&self, id: &str) -> Option<Instant> {
        let inner = self.lock();
        let request = inner.requests.get(id)?;
        Some(match request.phase {
            Phase::AwaitingShown => request.created + self.timings.ack,
            Phase::Shown(at) => at + self.timings.decision,
        })
    }

    /// Ends every request whose deadline has passed. Returns how many ended.
    pub fn sweep(&self, now: Now, out: &mut Vec<Signal>) -> usize {
        let mut inner = self.lock();
        let due: Vec<(String, Outcome)> = inner
            .requests
            .values()
            .filter_map(|r| match r.phase {
                Phase::AwaitingShown
                    if now.mono.saturating_duration_since(r.created) >= self.timings.ack =>
                {
                    Some((r.id.clone(), Outcome::Terminal))
                }
                Phase::Shown(at) if now.mono.saturating_duration_since(at) >= self.timings.decision => {
                    Some((r.id.clone(), Outcome::Expired))
                }
                _ => None,
            })
            .collect();
        let ended = due.len();
        for (id, outcome) in due {
            finish(&mut inner, &id, outcome, "", None, out);
        }
        ended
    }

    pub fn register(&self, now: Now, surface: &str) -> String {
        let token = random_token();
        self.lock().presenters.insert(
            token.clone(),
            Presenter { surface: one_line(surface, 64), seen: now.mono },
        );
        token
    }

    pub fn heartbeat(&self, now: Now, token: &str) -> bool {
        match self.lock().presenters.get_mut(token) {
            Some(presenter) => {
                presenter.seen = now.mono;
                true
            }
            None => false,
        }
    }

    pub fn unregister(&self, token: &str) -> bool {
        self.lock().presenters.remove(token).is_some()
    }

    #[cfg(test)]
    pub fn presenter_alive(&self, now: Now) -> bool {
        alive(&self.lock(), now.mono, self.timings.heartbeat)
    }

    /// How many surfaces can show a card now, for `Daemon1.Status`.
    pub fn live_presenters(&self, now: Now) -> usize {
        let inner = self.lock();
        inner
            .presenters
            .values()
            .filter(|p| now.mono.saturating_duration_since(p.seen) <= self.timings.heartbeat)
            .count()
    }

    /// The contract's pending array, for `Pending` and for `Snapshot`.
    pub fn pending(&self) -> Vec<Value> {
        self.lock().requests.values().map(Request::json).collect()
    }

    /// The kind of a request still waiting for this session, if any. A session
    /// with two cards must stay blocked when the first one is answered.
    pub fn pending_kind(&self, session: &str) -> Option<Kind> {
        self.lock().requests.values().find(|r| r.session == session).map(|r| r.kind)
    }

    #[cfg(test)]
    fn request_count(&self) -> usize {
        self.lock().requests.len()
    }
}

/// A typed answer, cleaned for the wire: control characters are removed and act
/// as word separators (a textarea's newline must not glue two words), and the
/// whole is at most `MAX_ANSWER_TEXT` characters. None when nothing is left.
pub fn clean_answer_text(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut used = 0usize;
    let mut space = false;
    for c in text.chars() {
        if used >= MAX_ANSWER_TEXT {
            break;
        }
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            space = true;
            continue;
        }
        if space && !out.is_empty() && used < MAX_ANSWER_TEXT {
            out.push(' ');
            used += 1;
        }
        space = false;
        if used < MAX_ANSWER_TEXT {
            out.push(c);
            used += 1;
        }
    }
    let cleaned = out.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

fn alive(inner: &Inner, now: Instant, window: Duration) -> bool {
    inner.presenters.values().any(|p| now.saturating_duration_since(p.seen) <= window)
}

fn presenter_alive(inner: &Inner, now: Instant, token: &str, window: Duration) -> bool {
    inner
        .presenters
        .get(token)
        .is_some_and(|p| now.saturating_duration_since(p.seen) <= window)
}

/// Removes the request and sends the relay its one line. The first caller wins;
/// every later one finds nothing and emits nothing.
fn finish(
    inner: &mut Inner,
    id: &str,
    outcome: Outcome,
    by: &str,
    line: Option<String>,
    out: &mut Vec<Signal>,
) {
    let Some(mut request) = inner.requests.remove(id) else { return };
    if let Some(tx) = request.reply.take() {
        let _ = tx.send(line);
    }
    out.push(Signal {
        session: request.session,
        kind: request.kind,
        event: Event::Resolved { id: request.id, outcome, by: by.to_string() },
    });
}

static FALLBACK: AtomicU64 = AtomicU64::new(0);

/// A presenter token nobody can guess. `getrandom` is the norm; the fallback
/// only runs on a system whose entropy source is broken, where a token that is
/// merely unique is still better than refusing every presenter.
fn random_token() -> String {
    let mut bytes = [0u8; 16];
    let rc = unsafe {
        libc::getrandom(bytes.as_mut_ptr().cast::<libc::c_void>(), bytes.len(), 0)
    };
    if rc == bytes.len() as isize {
        return bytes.iter().map(|b| format!("{b:02x}")).collect();
    }
    let n = FALLBACK.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("fallback-{nanos:x}-{n:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timings() -> Timings {
        Timings {
            ack: Duration::from_millis(80),
            decision: Duration::from_secs(2),
            heartbeat: Duration::from_secs(1),
            click: Duration::from_millis(30),
        }
    }

    fn base() -> Now {
        Now { mono: Instant::now(), wall: SystemTime::now() }
    }

    fn incoming(kind: Kind) -> (Incoming, oneshot::Receiver<Option<String>>) {
        let (tx, rx) = oneshot::channel();
        let inc = Incoming {
            session: "local/claude/abc".into(),
            harness: "claude".into(),
            cwd: Some("/work/project".into()),
            kind,
            tool: Some("Bash".into()),
            command: Some("cargo test -p core".into()),
            questions: (kind == Kind::Question).then(|| json!([{ "question": "Which branch?" }])),
            plan: (kind == Kind::Plan).then(|| "# Plan\n1. do it".to_string()),
            rule: None,
            reply: tx,
        };
        (inc, rx)
    }

    fn requested_id(signals: &[Signal]) -> String {
        signals
            .iter()
            .find_map(|s| match &s.event {
                Event::Requested(v) => Some(v["id"].as_str().unwrap_or_default().to_string()),
                _ => None,
            })
            .expect("a Requested signal")
    }

    fn resolved(signals: &[Signal]) -> Vec<(&str, &str, &str)> {
        signals
            .iter()
            .filter_map(|s| match &s.event {
                Event::Resolved { id, outcome, by } => Some((id.as_str(), outcome.as_str(), by.as_str())),
                _ => None,
            })
            .collect()
    }

    // Rule: no presenter alive → terminal at once, the agent is never blocked.
    #[test]
    fn no_presenter_ends_the_request_at_once() {
        let q = Queue::new(timings());
        let now = base();
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert_eq!(requested_id(&out), id);
        assert_eq!(resolved(&out), vec![(id.as_str(), "terminal", "")]);
        assert_eq!(rx.try_recv().unwrap(), None, "silence is the terminal's answer");
        assert_eq!(q.request_count(), 0);
    }

    // Requested always precedes Resolved: a surface must never see a card retired
    // before it was announced (the card would stay up for ever).
    #[test]
    fn requested_comes_before_resolved() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        q.enqueue(now, inc, &mut out);
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0].event, Event::Requested(_)), "{:?}", out[0].event);
        assert!(matches!(out[1].event, Event::Resolved { .. }), "{:?}", out[1].event);
    }

    // Rule: a presenter is alive only while it heartbeats within 5 s.
    #[test]
    fn a_presenter_lives_only_as_long_as_its_heartbeat() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        assert!(q.presenter_alive(now));
        assert!(q.presenter_alive(now.after(t.heartbeat)));
        assert!(!q.presenter_alive(now.after(t.heartbeat + Duration::from_millis(1))));
        assert!(q.heartbeat(now.after(t.heartbeat), &token));
        assert!(q.presenter_alive(now.after(t.heartbeat + Duration::from_millis(1))));
        // An unknown token is refused, and unregistering ends it.
        assert!(!q.heartbeat(now, "nope"));
        assert!(q.unregister(&token));
        assert!(!q.presenter_alive(now));
        assert!(!q.unregister(&token));
    }

    // Rule: presenters alive but no Shown within 800 ms → terminal.
    #[test]
    fn a_card_that_is_never_shown_goes_to_the_terminal() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let _token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(resolved(&out).is_empty(), "a live presenter may still show it");

        let mut swept = Vec::new();
        assert_eq!(q.sweep(now.after(t.ack - Duration::from_millis(1)), &mut swept), 0, "still in time");
        let mut swept = Vec::new();
        assert_eq!(q.sweep(now.after(t.ack), &mut swept), 1, "at the deadline it is late");
        assert_eq!(resolved(&swept), vec![(id.as_str(), "terminal", "")]);
        assert_eq!(rx.try_recv().unwrap(), None);
    }

    #[test]
    fn shown_stops_the_terminal_hand_back_and_expiry_ends_it() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id), "shown well within the window");
        // The ack deadline no longer applies; the decision deadline does.
        let mut swept = Vec::new();
        assert_eq!(q.sweep(now.after(t.ack + Duration::from_millis(1)), &mut swept), 0);
        let mut swept = Vec::new();
        assert_eq!(q.sweep(now.after(t.decision + Duration::from_millis(1)), &mut swept), 1);
        assert_eq!(resolved(&swept), vec![(id.as_str(), "expired", "")]);
        assert_eq!(rx.try_recv().unwrap(), None);
    }

    #[test]
    fn shown_is_refused_from_a_dead_presenter_or_after_the_window() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let dead = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(!q.shown(now.after(t.heartbeat + t.ack + Duration::from_secs(1)), &dead, &id));
        assert!(!q.shown(now.after(t.ack + Duration::from_millis(1)), "unknown", &id));

        let q = Queue::new(t);
        let token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(!q.shown(now.after(t.ack + Duration::from_millis(1)), &token, &id));
    }

    // Rule: a decision less than 600 ms after Shown is refused; the card stays up.
    #[test]
    fn a_click_too_soon_after_the_card_is_refused() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));

        let mut out = Vec::new();
        assert_eq!(q.decide(now.after(t.click - Duration::from_millis(1)), &token, &id, "allow", &mut out), None);
        assert!(out.is_empty(), "a refused click emits nothing");
        assert!(rx.try_recv().is_err(), "and writes nothing");

        let mut out = Vec::new();
        assert!(q.decide(now.after(t.click), &token, &id, "allow", &mut out).is_some());
        assert_eq!(resolved(&out), vec![(id.as_str(), "allow", "widget")]);
        assert_eq!(rx.try_recv().unwrap().as_deref(), Some("allow"));
    }

    #[test]
    fn a_decision_needs_a_presenter_token_and_a_shown_card() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);

        let mut out = Vec::new();
        assert_eq!(q.decide(now.after(t.click), "unknown", &id, "allow", &mut out), None);
        assert_eq!(q.decide(now.after(t.click), &token, &id, "allow", &mut out), None, "not shown yet");
        for word in ["", "always", "maybe", "ALLOW"] {
            assert_eq!(q.decide(now.after(t.click), &token, &id, word, &mut out), None, "{word:?}");
        }
        assert!(out.is_empty());
    }

    // Rule: the first resolution wins and Resolved is emitted exactly once.
    #[test]
    fn the_first_answer_wins_and_nothing_resolves_twice() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));

        let later = now.after(t.click);
        let mut first = Vec::new();
        assert!(q.decide(later, &token, &id, "deny", &mut first).is_some());
        let mut second = Vec::new();
        assert_eq!(q.decide(later, &token, &id, "allow", &mut second), None);
        assert!(q.hand_back(later, &token, &id, &mut second) == false);
        assert!(!q.relay_gone(later, &id, &mut second));
        let mut swept = Vec::new();
        assert_eq!(q.sweep(later.after(t.decision * 2), &mut swept), 0);
        assert_eq!(resolved(&first), vec![(id.as_str(), "deny", "widget")]);
        assert!(second.is_empty() && swept.is_empty(), "Resolved exactly once");
        assert_eq!(rx.try_recv().unwrap().as_deref(), Some("deny"));
        assert_eq!(q.pending().len(), 0);
    }

    #[test]
    fn hand_back_asks_in_the_terminal_and_names_the_surface() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(!q.hand_back(now, &token, &id, &mut out), "not before a card is shown");
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.hand_back(now, &token, &id, &mut out));
        assert_eq!(resolved(&out), vec![(id.as_str(), "terminal", "widget")]);
        assert_eq!(rx.try_recv().unwrap(), None);
    }

    #[test]
    fn the_relay_hanging_up_is_the_terminal_answering() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.relay_gone(now.after(t.click), &id, &mut out));
        assert_eq!(resolved(&out), vec![(id.as_str(), "gone", "terminal")]);
        assert_eq!(rx.try_recv().unwrap(), None);
    }

    #[test]
    fn a_question_is_answered_never_allowed() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Question);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));

        let later = now.after(t.click);
        let mut out = Vec::new();
        assert_eq!(q.decide(later, &token, &id, "allow", &mut out), None);
        assert_eq!(q.answer(later, &token, &id, &json!([1, 2]), &mut out), None, "not an object");
        assert!(out.is_empty());

        let mut out = Vec::new();
        let answers = json!({ "Which branch?": "kde" });
        assert!(q.answer(later, &token, &id, &answers, &mut out).is_some());
        assert_eq!(resolved(&out), vec![(id.as_str(), "answered", "widget")]);
        let line = rx.try_recv().unwrap().expect("a JSON answer");
        let v: Value = serde_json::from_str(&line).expect("one JSON line");
        assert_eq!(v["answers"]["Which branch?"], "kde");
    }

    #[test]
    fn a_permission_request_is_never_answered_as_a_question() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert_eq!(q.answer(now.after(t.click), &token, &id, &json!({ "q": "a" }), &mut out), None);
        assert!(out.is_empty());
    }

    #[test]
    fn two_cards_in_one_session_both_keep_it_blocked() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (a, _rx_a) = incoming(Kind::Permission);
        let (b, _rx_b) = incoming(Kind::Question);
        let mut out = Vec::new();
        let first = q.enqueue(now, a, &mut out);
        let second = q.enqueue(now, b, &mut out);
        assert!(q.shown(now, &token, &first));
        assert!(q.shown(now, &token, &second));
        let mut out = Vec::new();
        assert!(q.decide(now.after(t.click), &token, &first, "allow", &mut out).is_some());
        assert_eq!(q.pending_kind("local/claude/abc"), Some(Kind::Question));
        let mut out = Vec::new();
        assert!(q.hand_back(now.after(t.click), &token, &second, &mut out));
        assert_eq!(q.pending_kind("local/claude/abc"), None);
    }

    #[test]
    fn the_pending_json_matches_the_contract() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let _token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Question);
        q.enqueue(now, inc, &mut Vec::new());
        let pending = q.pending();
        assert_eq!(pending.len(), 1);
        let r = &pending[0];
        assert_eq!(r["session"], "local/claude/abc");
        assert_eq!(r["kind"], "question");
        assert_eq!(r["tool"], "Bash");
        assert_eq!(r["command"], "cargo test -p core");
        assert_eq!(r["canHandBack"], true);
        assert!(r["questions"].is_array());
        for key in ["id", "createdAt", "expiresAt"] {
            assert!(r[key].is_string(), "{key}");
        }
    }

    #[test]
    fn a_permission_request_carries_no_questions_field() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let _token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        q.enqueue(now, inc, &mut Vec::new());
        assert!(q.pending()[0].get("questions").is_none());
    }

    #[test]
    fn the_contract_timings_are_what_the_design_says() {
        let t = Timings::default();
        assert_eq!(t.ack, Duration::from_millis(800));
        assert_eq!(t.decision, Duration::from_secs(108));
        assert_eq!(t.heartbeat, Duration::from_secs(5));
        assert_eq!(t.click, Duration::from_millis(600));
    }

    #[test]
    fn tokens_are_unique_and_long_enough_to_guess_hard() {
        let q = Queue::new(timings());
        let now = base();
        let a = q.register(now, "widget");
        let b = q.register(now, "window");
        assert_ne!(a, b);
        assert!(a.len() >= 16, "{a:?}");
        assert!(!a.contains(' '));
    }

    #[test]
    fn a_surface_name_cannot_inject_a_log_line() {
        assert_eq!(one_line("widget\nERROR fake", 64), "widget ERROR fake");
        assert_eq!(one_line("  spaced\tout  ", 64), "spaced out");
        let long = one_line(&"x".repeat(200), 16);
        assert_eq!(long.chars().count(), 16);
    }

    // Rule: a matching allow rule allows at once, without a presenter and
    // without a card (CONTRACT.md 1.6, the exception to behaviour 3).
    #[test]
    fn a_matching_rule_allows_without_a_presenter() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let (mut inc, mut rx) = incoming(Kind::Permission);
        inc.rule = Some("rule-abc".into());
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert_eq!(requested_id(&out), id);
        assert_eq!(resolved(&out), vec![(id.as_str(), "rule", "rule-abc")]);
        assert_eq!(rx.try_recv().unwrap().as_deref(), Some("allow"));
        assert_eq!(q.pending().len(), 0);
        // No presenter was ever registered, and none was needed.
        assert!(!q.presenter_alive(now));
    }

    // Rule: a plan request carries its Markdown and stays a permission request
    // for deciding.
    #[test]
    fn a_plan_carries_its_markdown_and_is_decided_like_a_permission() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Plan);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        let plan = &q.pending()[0];
        assert_eq!(plan["kind"], "plan");
        assert_eq!(plan["plan"], "# Plan\n1. do it");
        assert!(plan.get("questions").is_none(), "a plan asks no questions");

        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.decide(now.after(t.click), &token, &id, "allow", &mut out).is_some());
        assert_eq!(resolved(&out), vec![(id.as_str(), "allow", "widget")]);
        assert_eq!(rx.try_recv().unwrap().as_deref(), Some("allow"));
    }

    // Rule: the accepted decision hands back exactly the request it allowed, so
    // a rule can only describe what the user saw and clicked.
    #[test]
    fn an_accepted_decision_says_what_it_allowed() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        let (delay, info) = q.decide(now.after(t.click), &token, &id, "allow", &mut out).expect("allowed");
        assert_eq!(delay, t.click);
        assert_eq!(info.id, id);
        assert_eq!(info.harness, "claude");
        assert_eq!(info.kind, Kind::Permission);
        assert_eq!(info.tool.as_deref(), Some("Bash"));
        assert_eq!(info.command.as_deref(), Some("cargo test -p core"));
        assert_eq!(info.cwd.as_deref(), Some("/work/project"));
    }

    // Rule: a typed answer is the answers map for the request's one question.
    #[test]
    fn a_typed_answer_is_the_answers_map_for_one_question() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        let (inc, mut rx) = incoming(Kind::Question);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.answer_text(now.after(t.click), &token, &id, "  two\nwords  ", &mut out).is_some());
        assert_eq!(resolved(&out), vec![(id.as_str(), "answered", "widget")]);
        let line = rx.try_recv().unwrap().expect("an answer");
        let v: Value = serde_json::from_str(&line).expect("one JSON line");
        assert_eq!(v["answers"]["Which branch?"], "two words");
    }

    #[test]
    fn a_typed_answer_refuses_several_questions_and_a_permission() {
        let t = timings();
        let q = Queue::new(t);
        let now = base();
        let token = q.register(now, "widget");
        // Several questions need `Answer`, which carries every one.
        let (mut inc, _rx) = incoming(Kind::Question);
        inc.questions = Some(json!([{ "question": "A?" }, { "question": "B?" }]));
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.answer_text(now.after(t.click), &token, &id, "text", &mut out).is_none());
        assert!(out.is_empty());

        // And a permission request is never answered as text.
        let (inc, _rx) = incoming(Kind::Permission);
        let mut out = Vec::new();
        let id = q.enqueue(now, inc, &mut out);
        assert!(q.shown(now, &token, &id));
        let mut out = Vec::new();
        assert!(q.answer_text(now.after(t.click), &token, &id, "text", &mut out).is_none());
    }

    #[test]
    fn typed_text_is_cleaned_and_bounded() {
        assert_eq!(clean_answer_text("a\nb\tc"), Some("a b c".to_string()));
        assert_eq!(clean_answer_text("  padded  "), Some("padded".to_string()));
        assert_eq!(clean_answer_text("\u{7}\u{1}\u{0}"), None);
        assert_eq!(clean_answer_text("   "), None);
        assert_eq!(clean_answer_text("a\u{0}b\u{7}c"), Some("a b c".to_string()));
        let long = "x".repeat(MAX_ANSWER_TEXT + 50);
        assert_eq!(clean_answer_text(&long).expect("a text").chars().count(), MAX_ANSWER_TEXT);
        assert_eq!(clean_answer_text(&"é".repeat(MAX_ANSWER_TEXT)).expect("wide").chars().count(), MAX_ANSWER_TEXT);
        assert_eq!(MAX_ANSWER_TEXT, 2_000);
    }
}
