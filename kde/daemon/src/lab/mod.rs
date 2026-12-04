//! Mission Control in the daemon: mail, calendar, cluster jobs, goals and
//! deadlines, read from the user's dashboard (DESIGN.md 6.3; CONTRACT.md,
//! "Added in 1.7").
//!
//! The dashboard is a *service*, not code in this tree: only GET, only to the
//! addresses `missionControl` names, five seconds at most, no redirects, and
//! every string it returns is cleaned and capped by `source` before it reaches a
//! UI.
//!
//! Polling is driven by attention. A `Snapshot` from any UI keeps the poller
//! awake for five minutes, and it asks the dashboard at most once a minute in
//! that window; when nobody has looked for five minutes the desktop is idle and
//! so is the dashboard — no timer reaches it on its own. `Changed` carries the
//! whole snapshot, at most once a minute, exactly as `Snapshot` would return it.
//!
//! A dashboard that is down does not empty the card: `reachable` goes false, the
//! last good sections stay, and `asOf` says when they were fetched.

mod bases;
mod http;
mod iface;
mod source;
mod time;

#[cfg(test)]
pub(crate) mod tests;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};
use zbus::object_server::SignalEmitter;

use http::Http;

/// How often the dashboard is asked while a UI is looking: the contract's minute.
const POLL: Duration = Duration::from_secs(60);
/// A UI that has not asked `Snapshot` for this long is not looking.
const WINDOW: Duration = Duration::from_secs(5 * 60);
/// How often the gate is evaluated: small enough that a popup opening gets its
/// first numbers in seconds, large enough to cost nothing.
const TICK: Duration = Duration::from_secs(5);
/// The contract's promise for `Changed`. A poll already happens at most once a
/// minute, so this only guards a poll that was forced some other way.
const MIN_GAP: Duration = Duration::from_secs(60);

/// Where the addresses come from: the settings in the running daemon, or a list
/// a test pinned.
enum Bases {
    Configured,
    Fixed(Vec<String>),
}

pub struct Lab {
    http: Http,
    bases: Bases,
    /// How often the dashboard may be asked (60 s; tests shorten it).
    interval: Duration,
    /// How long after a UI's last `Snapshot` polling continues.
    window: Duration,
    /// How often the gate is evaluated.
    tick: Duration,
    inner: Mutex<Inner>,
    /// Absent in tests: the rules are the same code path, only the signal is
    /// skipped.
    emitter: Option<SignalEmitter<'static>>,
    /// What the bus would have heard, for the tests.
    recorded: Mutex<Vec<String>>,
}

struct Inner {
    /// Whether the last poll got an answer. False before the first one.
    reachable: bool,
    /// When the data below was fetched, never when it was read.
    as_of: Option<SystemTime>,
    sections: Sections,
    /// When a UI last called `Snapshot`.
    asked_at: Option<Instant>,
    /// When the dashboard was last asked, answer or not: a down dashboard is
    /// retried on the minute, not on every tick.
    last_poll: Option<Instant>,
    /// The last snapshot a UI knows about, and when it was sent.
    announced: Option<String>,
    emitted_at: Option<Instant>,
}

/// The sections the last good answer held. `None` is "the dashboard does not
/// serve this", which is not the same as "it serves an empty list".
#[derive(Clone, Default)]
struct Sections {
    mail_unread: Option<u32>,
    mail: Option<Vec<Value>>,
    /// The section objects as `source` builds them (`{"items": […]}`, and the
    /// cluster counts beside the job rows).
    calendar: Option<Value>,
    jobs: Option<Value>,
    goals: Option<Value>,
    deadlines: Option<Value>,
}

impl Sections {
    /// What one poll's answers become. `state` is `/api/state`; `mail` is
    /// `/api/mail`, which may have failed while the dashboard itself is up.
    fn build(state: &Value, mail: Option<&Value>) -> Sections {
        // The dedicated endpoint is the mailbox; the dashboard's own summary is
        // the fallback, and only when the endpoint gave no rows at all.
        let items = match mail.and_then(source::mail_items) {
            Some(rows) => Some(rows),
            None => source::state_mail_items(state),
        };
        let unread = source::mail_unread(state).or_else(|| mail.and_then(source::unread_in));
        Sections {
            mail_unread: unread,
            mail: items,
            calendar: source::calendar(state),
            jobs: source::jobs(state),
            goals: source::goals(state),
            deadlines: source::deadlines(state),
        }
    }
}

impl Lab {
    /// The real daemon: the settings' addresses, the real client, the contract's
    /// timings.
    pub fn new() -> Self {
        Self::build(Http::new(http::TIMEOUT), Bases::Configured, POLL, WINDOW, TICK, None)
    }

    fn with_emitter(emitter: SignalEmitter<'static>) -> Self {
        Self::build(Http::new(http::TIMEOUT), Bases::Configured, POLL, WINDOW, TICK, Some(emitter))
    }

    fn build(
        http: Http,
        bases: Bases,
        interval: Duration,
        window: Duration,
        tick: Duration,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Self {
        let lab = Lab {
            http,
            bases,
            interval,
            window,
            tick,
            inner: Mutex::new(Inner {
                reachable: false,
                as_of: None,
                sections: Sections::default(),
                asked_at: None,
                last_poll: None,
                announced: None,
                emitted_at: None,
            }),
            emitter,
            recorded: Mutex::new(Vec::new()),
        };
        // The empty snapshot is what a UI can already see before the first
        // answer, so the first *answer* is a change and must be signalled.
        let initial = lab.snapshot_json();
        lab.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).announced = Some(initial);
        lab
    }

    /// A lab with a pinned address list and timings — what every test uses. No
    /// companion and no settings file are involved.
    #[cfg(test)]
    pub(crate) fn for_test(
        http: Http,
        bases: Vec<String>,
        interval: Duration,
        window: Duration,
        tick: Duration,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Self {
        Self::build(http, Bases::Fixed(bases), interval, window, tick, emitter)
    }

    #[cfg(test)]
    pub(crate) fn signals(&self) -> Vec<String> {
        self.recorded.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    // ── What the bus reads ────────────────────────────────────────────────────

    /// The contract's snapshot (JSON). Reading it is also the sign that somebody
    /// is looking: the poller stays awake for the next five minutes.
    pub fn snapshot(&self) -> String {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.asked_at = Some(Instant::now());
        }
        self.snapshot_json()
    }

    fn snapshot_json(&self) -> String {
        let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut out = json!({
            "reachable": inner.reachable,
            "asOf": inner.as_of.map(|at| time::rfc3339(at)),
        });
        // A section is present only when some answer held it. An unreachable
        // dashboard keeps the sections of the last good answer, with its `asOf`.
        let sections = &inner.sections;
        if sections.mail.is_some() || sections.mail_unread.is_some() {
            out["mail"] = json!({
                "unread": sections.mail_unread,
                "items": sections.mail.clone().unwrap_or_default(),
            });
        }
        for (key, section) in [
            ("calendar", &sections.calendar),
            ("jobs", &sections.jobs),
            ("goals", &sections.goals),
            ("deadlines", &sections.deadlines),
        ] {
            if let Some(part) = section {
                out[key] = part.clone();
            }
        }
        out.to_string()
    }

    // ── Polling ───────────────────────────────────────────────────────────────

    fn bases(&self) -> Vec<String> {
        match &self.bases {
            Bases::Configured => bases::configured(),
            Bases::Fixed(list) => list.clone(),
        }
    }

    /// Whether this tick should ask the dashboard: somebody looked within the
    /// window, and the last answer is a minute old (or there was none).
    fn due(&self, now: Instant) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        due_at(now, inner.last_poll, inner.asked_at, self.interval, self.window)
    }

    async fn run(&self) {
        let mut tick = tokio::time::interval(self.tick);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if !self.due(Instant::now()) {
                continue;
            }
            self.poll(Instant::now(), SystemTime::now()).await;
        }
    }

    /// One round: `/api/state` from the first address that answers, then the
    /// mailbox from the same address; then announce what changed.
    async fn poll(&self, at: Instant, now: SystemTime) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.last_poll = Some(at);
        }
        let mut answer = None;
        for base in self.bases() {
            if let Some(state) = self.http.get(&base, "api/state").await.filter(Value::is_object) {
                answer = Some((base, state));
                break;
            }
        }
        let mut sections = None;
        let reachable = match answer {
            Some((base, state)) => {
                let mail = self.http.get(&base, "api/mail?limit=60&role=inbox").await;
                sections = Some(Sections::build(&state, mail.as_ref()));
                true
            }
            // No address answered: keep what the last good answer held.
            None => false,
        };
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.reachable = reachable;
            if let Some(sections) = sections {
                inner.as_of = Some(now);
                inner.sections = sections;
            }
        }
        let snapshot = self.snapshot_json();
        self.announce(snapshot, at).await;
    }

    /// Sends the snapshot when it differs from what a UI last heard, at most
    /// once per [`MIN_GAP`].
    async fn announce(&self, snapshot: String, at: Instant) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match &inner.announced {
                Some(announced) if *announced == snapshot => return,
                _ => {}
            }
            if let Some(last) = inner.emitted_at {
                if at.checked_duration_since(last).unwrap_or_default() < MIN_GAP {
                    return;
                }
            }
            inner.announced = Some(snapshot.clone());
            inner.emitted_at = Some(at);
        }
        self.emit(&snapshot).await;
    }

    async fn emit(&self, snapshot: &str) {
        {
            let mut recorded = self.recorded.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            recorded.push(snapshot.to_string());
            // Only a test reads this back; a long-running daemon must not grow.
            if recorded.len() > 64 {
                recorded.remove(0);
            }
        }
        let Some(emitter) = &self.emitter else { return };
        iface::emit_changed(emitter, snapshot).await;
    }
}

impl Default for Lab {
    fn default() -> Self {
        Self::new()
    }
}

/// The gate, as a pure decision: no UI has looked, looked too long ago, or the
/// last answer is younger than the interval.
fn due_at(now: Instant, last_poll: Option<Instant>, asked: Option<Instant>, interval: Duration, window: Duration) -> bool {
    let Some(asked) = asked else { return false };
    if now.checked_duration_since(asked).unwrap_or_default() > window {
        return false;
    }
    match last_poll {
        None => true,
        Some(last) => now.checked_duration_since(last).unwrap_or_default() >= interval,
    }
}

/// Serves `org.coucou.Lab1` on the daemon's connection and starts the poll gate.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let lab = Arc::new(Lab::with_emitter(emitter));
    conn.object_server().at(crate::OBJECT_PATH, iface::Lab1::new(lab.clone())).await?;
    tokio::spawn(async move { lab.run().await });
    Ok(())
}
