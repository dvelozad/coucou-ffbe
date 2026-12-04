//! The integrations page: GitHub (through `gh`) and the phone (through KDE
//! Connect), served as `org.coucou.Integrations1` (DESIGN.md 7.1-7.3, 8;
//! CONTRACT.md, "Added in 2.0: integrations").
//!
//! Two independent sources, one snapshot:
//!
//! * `gh` gives the pull requests waiting for review, the user's own open pull
//!   requests with their check state, and the unread notification count. It is
//!   read-only, and it is asked at most once every five minutes, and only while
//!   a UI has called `Snapshot` within the last ten. A closed page therefore
//!   stops GitHub traffic on its own.
//! * `kdeconnect-cli` gives the devices KDE Connect knows; their pairing,
//!   reachability and battery come from KDE Connect's own D-Bus service.
//!
//! Nothing is invented: a tool that is missing or not logged in makes its
//! section `available: false` with a sentence saying why, and a list that could
//! not be read is `null` rather than an empty one. The only write is `Ping`,
//! and it exists so the user can find a pending approval on the phone. Approval
//! notifications themselves reach the phone through KDE Connect's own
//! notification sync, which is the user's setting, not ours.
//!
//! Polling follows [`lab`](crate::lab)'s shape for the same reason: a snapshot
//! call is a few milliseconds, and a slow tool is never allowed to hold a UI.

mod cmd;
mod gh;
mod iface;
mod phone;
mod text;

#[cfg(test)]
pub(crate) mod tests;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use zbus::object_server::SignalEmitter;

/// The brief's pace for GitHub: five minutes between rounds while a UI looks.
const GH_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// A UI that has not asked `Snapshot` for this long is not looking.
const GH_WINDOW: Duration = Duration::from_secs(10 * 60);
/// The device list is cheap, but it still waits a minute between rounds.
const PHONE_INTERVAL: Duration = Duration::from_secs(60);
/// The same window as GitHub: after ten minutes with nobody looking, nothing
/// is asked at all.
const PHONE_WINDOW: Duration = Duration::from_secs(10 * 60);
/// How often the gate is evaluated: a popup that opens gets its first answer
/// within a tick (and at once when [`Integrations::snapshot`] wakes the loop).
const TICK: Duration = Duration::from_secs(5);
/// The contract's promise for `Changed`. The poll paces already keep well
/// inside it; this guards a round forced some other way.
const MIN_GAP: Duration = Duration::from_secs(60);
/// The brief's limit for one `gh` or `kdeconnect-cli` command.
const COMMAND_LIMIT: Duration = Duration::from_secs(20);

/// What can go wrong before a failure becomes a D-Bus error (CONTRACT.md,
/// errors). The message is for the caller and holds nothing from GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid(String),
    Unavailable(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Invalid(message) | Failure::Unavailable(message) => f.write_str(message),
        }
    }
}

/// How often each source may be asked, and how long a UI's attention keeps it
/// awake. The real daemon uses the constants above; a test shortens them.
#[derive(Clone, Copy, Debug)]
pub struct Timings {
    pub gh_interval: Duration,
    pub gh_window: Duration,
    pub phone_interval: Duration,
    pub phone_window: Duration,
    pub tick: Duration,
}

impl Timings {
    fn contract() -> Self {
        Timings {
            gh_interval: GH_INTERVAL,
            gh_window: GH_WINDOW,
            phone_interval: PHONE_INTERVAL,
            phone_window: PHONE_WINDOW,
            tick: TICK,
        }
    }
}

impl Default for Timings {
    fn default() -> Self {
        Timings::contract()
    }
}

pub struct Integrations {
    programs: cmd::Programs,
    /// KDE Connect's device properties. Absent in a unit test, where the three
    /// phone fields are then unknown.
    bus: Option<Box<dyn phone::Bus>>,
    timings: Timings,
    inner: Mutex<Inner>,
    /// Absent in tests: the rules are the same code path, only the signal is
    /// skipped.
    emitter: Option<SignalEmitter<'static>>,
    /// What the bus would have heard, for the tests.
    recorded: Mutex<Vec<String>>,
    /// A `Snapshot` call is a UI looking now; the poller should not wait a tick.
    wake: tokio::sync::Notify,
}

struct Inner {
    /// The section once it has been read (or found unavailable). Absent before
    /// the first round: a page shows "reading…", not "unavailable".
    github: Option<Value>,
    /// When the last GitHub round started, answer or not: a failure is retried
    /// on the interval, not on every tick.
    github_at: Option<Instant>,
    phone: Option<Value>,
    phone_at: Option<Instant>,
    /// When a UI last called `Snapshot`.
    asked_at: Option<Instant>,
    /// The last snapshot a UI knows about, and when it was sent.
    announced: Option<String>,
    emitted_at: Option<Instant>,
}

impl Integrations {
    fn build(
        programs: cmd::Programs,
        bus: Option<Box<dyn phone::Bus>>,
        timings: Timings,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Self {
        Integrations {
            programs,
            bus,
            timings,
            inner: Mutex::new(Inner {
                github: None,
                github_at: None,
                phone: None,
                phone_at: None,
                asked_at: None,
                announced: None,
                emitted_at: None,
            }),
            emitter,
            recorded: Mutex::new(Vec::new()),
            wake: tokio::sync::Notify::new(),
        }
    }

    /// A page or a test with its own PATH, device bus and paces. No signal is
    /// emitted.
    #[cfg(test)]
    pub(crate) fn for_test(
        programs: cmd::Programs,
        bus: Option<Box<dyn phone::Bus>>,
        timings: Timings,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Self {
        Self::build(programs, bus, timings, emitter)
    }

    #[cfg(test)]
    pub(crate) fn signals(&self) -> Vec<String> {
        self.recorded.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    // ── What the bus reads ────────────────────────────────────────────────────

    /// The contract's snapshot (JSON). Reading it is also the sign that somebody
    /// is looking: both sources stay awake for the next ten minutes, and the
    /// poller runs at once rather than on its next tick.
    pub fn snapshot(&self) -> String {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.asked_at = Some(Instant::now());
        }
        self.wake.notify_one();
        self.snapshot_json()
    }

    /// `{}` until a source has answered; then `{"github": …}` and/or
    /// `{"phone": …}`. A section stays out while it has never been read, so a
    /// page can tell "not read yet" from "not available".
    fn snapshot_json(&self) -> String {
        let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut out = serde_json::Map::new();
        if let Some(github) = &inner.github {
            out.insert("github".into(), github.clone());
        }
        if let Some(phone) = &inner.phone {
            out.insert("phone".into(), phone.clone());
        }
        Value::Object(out).to_string()
    }

    // ── Polling ───────────────────────────────────────────────────────────────

    fn due(&self, now: Instant) -> (bool, bool) {
        let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            due_at(now, inner.github_at, inner.asked_at, self.timings.gh_interval, self.timings.gh_window),
            due_at(now, inner.phone_at, inner.asked_at, self.timings.phone_interval, self.timings.phone_window),
        )
    }

    async fn run(&self) {
        let mut tick = tokio::time::interval(self.timings.tick);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = self.wake.notified() => {}
            }
            self.refresh().await;
        }
    }

    /// One round: ask what is due, then announce what changed. The phone is
    /// asked first because it is cheap and local; a slow GitHub read must not
    /// keep the device list off the page.
    async fn refresh(&self) {
        let at = Instant::now();
        let (github_due, phone_due) = self.due(at);
        if !github_due && !phone_due {
            return;
        }
        if phone_due {
            {
                let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                inner.phone_at = Some(at);
            }
            let section = phone::read(&self.programs, self.bus.as_deref(), SystemTime::now()).await;
            {
                let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                inner.phone = Some(section);
            }
        }
        if github_due {
            {
                let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                inner.github_at = Some(at);
            }
            let section = gh::read(&self.programs, SystemTime::now()).await;
            {
                let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                inner.github = Some(section);
            }
        }
        // One announcement for the round, so a page is not woken twice; the
        // phone's section is already stored, so the next `Snapshot` has it even
        // if a slow GitHub read keeps this signal waiting (and the minute's
        // `MIN_GAP` then sends the whole snapshot on the next round).
        self.announce(self.snapshot_json(), at).await;
    }

    /// Sends the snapshot when it differs from what a UI last heard, at most
    /// once per [`MIN_GAP`].
    async fn announce(&self, snapshot: String, at: Instant) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if inner.announced.as_deref() == Some(snapshot.as_str()) {
                return;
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

    // ── The one write, and the one start ──────────────────────────────────────

    /// Opens a link in the desktop's browser. Only a GitHub link, and never a
    /// shell: the URL is one argument to `xdg-open` and was checked to be
    /// `https://github.com/…` before it got here.
    pub async fn open_url(&self, url: &str) -> bool {
        if !text::is_github_url(url) {
            return false;
        }
        cmd::spawn_detached(
            "xdg-open",
            &[url],
            self.programs.path.as_deref(),
            self.programs.home.as_deref(),
        )
    }

    /// Pings a phone the last read saw and that is paired, so the user can find
    /// a pending approval on it. False when that is not a device we know or the
    /// ping could not be sent.
    pub async fn ping(&self, device: &str) -> Result<bool, Failure> {
        let device = device.trim();
        if !phone::valid_id(device) {
            return Err(Failure::Invalid("not a KDE Connect device id".into()));
        }
        let known = {
            let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner
                .phone
                .as_ref()
                .and_then(|section| section.get("devices"))
                .and_then(Value::as_array)
                .map(|devices| {
                    devices
                        .iter()
                        .any(|row| row.get("id").and_then(Value::as_str) == Some(device)
                            && row.get("paired").and_then(Value::as_bool) == Some(true))
                })
                .unwrap_or(false)
        };
        if !known {
            return Ok(false);
        }
        match phone::ping(&self.programs, device).await {
            Ok(sent) => Ok(sent),
            Err(cmd::Error::Missing) => {
                Err(Failure::Unavailable("kdeconnect-cli is not installed".into()))
            }
            Err(_) => Ok(false),
        }
    }

    /// The snapshot as a `Value`, for the tests' assertions.
    #[cfg(test)]
    pub(crate) fn snapshot_value(&self) -> Value {
        serde_json::from_str(&self.snapshot_json()).expect("the snapshot is JSON")
    }
}

impl Default for Integrations {
    fn default() -> Self {
        Self::build(cmd::Programs::system(COMMAND_LIMIT), None, Timings::contract(), None)
    }
}

/// The gate, as a pure decision: no UI has looked, looked too long ago, or the
/// last round started less than the interval ago.
fn due_at(now: Instant, last: Option<Instant>, asked: Option<Instant>, interval: Duration, window: Duration) -> bool {
    let Some(asked) = asked else { return false };
    if now.checked_duration_since(asked).unwrap_or_default() > window {
        return false;
    }
    match last {
        None => true,
        Some(last) => now.checked_duration_since(last).unwrap_or_default() >= interval,
    }
}

/// Serves `org.coucou.Integrations1` on the daemon's connection and starts the
/// poll gate. The section shapes are in CONTRACT.md; this function adds no
/// state of its own.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let integrations = Arc::new(Integrations::build(
        cmd::Programs::system(COMMAND_LIMIT),
        Some(Box::new(phone::KdeBus::new(conn.clone(), "org.kde.kdeconnect"))),
        Timings::contract(),
        Some(emitter),
    ));
    conn.object_server()
        .at(crate::OBJECT_PATH, iface::Integrations1::new(integrations.clone()))
        .await?;
    tokio::spawn(async move { integrations.run().await });
    Ok(())
}

#[cfg(test)]
mod gate_tests {
    use super::*;

    #[test]
    fn a_closed_page_stops_asking_and_a_looking_one_waits_the_interval() {
        let t0 = Instant::now();
        let five = Duration::from_secs(5 * 60);
        let ten = Duration::from_secs(10 * 60);
        // Nobody has asked: nothing is fetched, however long the daemon runs.
        assert!(!due_at(t0, None, None, five, ten));
        // A UI asks: the first round happens at once.
        assert!(due_at(t0, None, Some(t0), five, ten));
        // Not again inside the five minutes.
        assert!(!due_at(t0 + Duration::from_secs(30), Some(t0), Some(t0 + Duration::from_secs(30)), five, ten));
        assert!(!due_at(t0 + Duration::from_secs(299), Some(t0), Some(t0 + Duration::from_secs(299)), five, ten));
        // Five minutes after the last round, while the UI is still looking.
        assert!(due_at(t0 + five, Some(t0), Some(t0 + Duration::from_secs(295)), five, ten));
        // The UI stopped ten minutes later; a failure is not retried at once.
        assert!(!due_at(t0 + Duration::from_secs(601), Some(t0), Some(t0), five, ten));
        assert!(!due_at(t0 + Duration::from_secs(601), Some(t0 + Duration::from_secs(590)), Some(t0), five, ten));
    }
}
