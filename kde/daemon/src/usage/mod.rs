//! Plan usage for every UI: how much of the user's Claude and Codex plans is
//! spent (DESIGN.md 6.1 "fuel gauges"; CONTRACT.md, "Added in 1.6").
//!
//! Two plans, three local sources, nothing else:
//!
//! * `claude` — the numbers Claude Code hands its status line, which the relay
//!   (`coucou-hook --statusline`) sends to the daemon as a `StatusLine` hook
//!   event; [`note_statusline`] is the one entry point for that. The last ones
//!   are kept in a 0600 file so a restart does not blank the gauge.
//! * `claude` — when that relay is not installed, the user's own status line on
//!   a session's screen (provider `Anthropic`, a percentage and `5h`/`7d`);
//!   [`note_screen`] is its entry point. It is a fallback: a status-line relay
//!   reading that still has a live window wins, because it carries both windows
//!   and their reset times.
//! * `codex` — the `rate_limits` of Codex's newest session files under
//!   `~/.codex/sessions`, read-only; nothing is started and no credential is
//!   opened.
//!
//! A plan with no source is absent from the snapshot: the daemon never invents a
//! number, and never turns "no data" into 0 %. `Changed` carries the whole
//! snapshot and is emitted at most once a minute, as the contract promises.

mod claude;
mod codex;
mod iface;
mod plan;
mod time;

#[cfg(test)]
mod tests;

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};
use zbus::object_server::SignalEmitter;

/// How often Codex's files are looked at. Claude's numbers arrive by event;
/// Codex's only change when it writes, and the walk is directory metadata only
/// until a session's mtime changes, so this keeps the idle daemon quiet.
const POLL: Duration = Duration::from_secs(20);
/// The contract's promise: `Changed` at most once a minute. A change that
/// arrives inside the gap is not lost: it stays different from what was
/// announced, so a later tick sends it.
const MIN_GAP: Duration = Duration::from_secs(60);
/// A cache file bigger than this is not ours any more.
const MAX_CACHE: u64 = 16 * 1024;

/// The running usage, or none before [`start`] (a unit test, a bin that serves
/// part of the daemon). The relay calls [`note_statusline`] through it: it holds
/// no handle of its own.
static CURRENT: OnceLock<Arc<Usage>> = OnceLock::new();

pub fn current() -> Option<Arc<Usage>> {
    CURRENT.get().cloned()
}

/// The relay's `StatusLine` event: Claude Code's plan limits. Fire and forget —
/// a payload that makes no sense changes nothing, and the relay is never kept
/// waiting.
#[allow(dead_code)] // wired by approvals/relay.rs; see kde/work/usage.REPORT.md
pub async fn note_statusline(payload: &Value) {
    if let Some(usage) = current() {
        usage.note_statusline(payload).await;
    }
}

/// One of the user's own status lines, read from a session's screen: a fallback
/// for Claude's plan when the status-line relay is not installed. Fire and
/// forget, like [`note_statusline`]: a line that is not Anthropic's, or not a
/// percentage, changes nothing.
///
/// Wired by `herdr/iface.rs` (`transcript` and `sweep`); see
/// kde/work/usageui.REPORT.md for the exact diff.
#[allow(dead_code)] // the call site is outside this package
pub async fn note_screen(provider: &str, label: &str, used_pct: f64) {
    if let Some(usage) = current() {
        usage.note_screen(provider, label, used_pct).await;
    }
}

/// The same from a parsed screen's `status` object (`screen::read_status`):
/// what the session page and the sweep have in hand. Fire and forget like the
/// two above.
#[allow(dead_code)] // the call sites are outside this package
pub async fn note_screen_status(status: &Value) {
    if let Some((provider, label, used_pct)) = claude::screen_reading(status) {
        note_screen(provider, label, used_pct).await;
    }
}

pub struct Usage {
    /// `~/.codex/sessions`: Codex keeps its session files below it, each with the
    /// `rate_limits` of its last turn.
    codex_root: PathBuf,
    /// `<data dir>/kde-usage.json`: the last Claude numbers, 0600.
    cache: PathBuf,
    inner: Mutex<Inner>,
    /// Absent in tests: the rules are the same code path, only the signal is
    /// skipped.
    emitter: Option<SignalEmitter<'static>>,
    /// What the bus would have heard, for the tests.
    recorded: Mutex<Vec<String>>,
}

#[derive(Default)]
struct Inner {
    claude: Option<plan::Plan>,
    /// The user's status line on a screen: Claude's plan without the relay.
    screen: Option<plan::Plan>,
    codex: Option<plan::Plan>,
    /// The newest session file when Codex was last read: nothing is read again
    /// until that changes.
    stamp: Option<(PathBuf, SystemTime)>,
    /// The last snapshot a UI knows about, and when it was sent.
    announced: Option<String>,
    emitted_at: Option<Instant>,
}

impl Usage {
    /// The real machine: the user's home and Coucou's data folder.
    pub fn new() -> Self {
        Self::build(coucou_core::platform::home_dir(), coucou_core::platform::local_dir(), None)
    }

    fn with_emitter(emitter: SignalEmitter<'static>) -> Self {
        Self::build(coucou_core::platform::home_dir(), coucou_core::platform::local_dir(), Some(emitter))
    }

    fn build(home: PathBuf, data: PathBuf, emitter: Option<SignalEmitter<'static>>) -> Self {
        Usage {
            // Only `sessions/`: the rest of `~/.codex` is gigabytes of logs,
            // caches and plugins that no plan number lives in.
            codex_root: home.join(".codex").join("sessions"),
            cache: data.join("kde-usage.json"),
            inner: Mutex::new(Inner::default()),
            emitter,
            recorded: Mutex::new(Vec::new()),
        }
    }

    /// A usage whose home and data folder are `home` — what every test uses,
    /// never the real home.
    #[cfg(test)]
    pub(crate) fn in_home(home: &std::path::Path) -> Self {
        Self::build(home.to_path_buf(), home.join(".local/share/coucou"), None)
    }

    /// The same, on a bus: the gated end-to-end test's setup.
    #[cfg(test)]
    pub(crate) fn in_home_with_emitter(home: &std::path::Path, emitter: SignalEmitter<'static>) -> Self {
        Self::build(home.to_path_buf(), home.join(".local/share/coucou"), Some(emitter))
    }

    #[cfg(test)]
    pub(crate) fn signals(&self) -> Vec<String> {
        self.recorded.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The contract's UsageSnapshot (JSON).
    pub fn snapshot(&self) -> String {
        self.snapshot_at(SystemTime::now())
    }

    fn snapshot_at(&self, now: SystemTime) -> String {
        let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // One Claude entry, never two: the relay's numbers are preferred while
        // they have a live window, and the screen's reading answers only when
        // the relay has nothing to say (its plan is absent once every window
        // has reset).
        let claude = [inner.claude.as_ref(), inner.screen.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|plan| plan.to_json(now));
        let codex = inner.codex.as_ref().and_then(|plan| plan.to_json(now));
        let plans: Vec<Value> = claude.into_iter().chain(codex).collect();
        json!({ "plans": plans }).to_string()
    }

    /// The last Claude numbers from the cache file, if it holds usable ones.
    /// Called once at start, before the interface answers.
    fn load_cache(&self) {
        let Ok(meta) = fs::metadata(&self.cache) else { return };
        if meta.len() > MAX_CACHE {
            return;
        }
        let Ok(bytes) = fs::read(&self.cache) else { return };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { return };
        let Some(plan) = value.get("claude").and_then(|claude| claude::from_cache(claude, SystemTime::now())) else {
            return;
        };
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).claude = Some(plan);
    }

    /// Writes the last Claude numbers. Best effort: a cache that cannot be
    /// written costs a fresh number after a restart, never the daemon.
    fn save(&self, plan: &plan::Plan) {
        let tmp = self.cache.with_file_name(format!("kde-usage.json.tmp-{}", std::process::id()));
        let written = (|| -> std::io::Result<()> {
            if let Some(dir) = self.cache.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
            file.write_all(json!({ "claude": claude::to_cache(plan) }).to_string().as_bytes())?;
            fs::rename(&tmp, &self.cache)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
            eprintln!("usage: cannot keep the last Claude numbers");
        }
    }

    async fn refresh(&self) {
        self.refresh_at(SystemTime::now(), Instant::now()).await;
    }

    /// Re-reads Codex's files when a session was written, then announces the
    /// snapshot if it changed.
    async fn refresh_at(&self, now: SystemTime, at: Instant) {
        let stamp = codex::newest(&self.codex_root);
        let read_now = {
            let inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.stamp != stamp
        };
        if read_now {
            // Outside the lock: a session file is small, but a UI's `Snapshot`
            // must not wait behind a read it did not ask for.
            let plan = codex::read(&self.codex_root, now);
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.stamp = stamp;
            inner.codex = plan;
        }
        let snapshot = self.snapshot_at(now);
        self.announce(snapshot, at).await;
    }

    async fn note_statusline(&self, payload: &Value) {
        self.note_statusline_at(payload, SystemTime::now(), Instant::now()).await;
    }

    async fn note_screen(&self, provider: &str, label: &str, used_pct: f64) {
        self.note_screen_at(provider, label, used_pct, SystemTime::now(), Instant::now()).await;
    }

    /// One screen reading. Unlike the relay's numbers it is not written to the
    /// cache: the file keeps what the relay last said, and a restart reads the
    /// screen again as soon as a session's status lines are next parsed.
    async fn note_screen_at(
        &self,
        provider: &str,
        label: &str,
        used_pct: f64,
        now: SystemTime,
        at: Instant,
    ) {
        let Some(plan) = claude::from_screen(provider, label, used_pct, now) else { return };
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if inner.screen.as_ref() == Some(&plan) {
                return;
            }
            inner.screen = Some(plan);
        }
        let snapshot = self.snapshot_at(now);
        self.announce(snapshot, at).await;
    }

    /// One relayed status line call. The numbers are kept and written only when
    /// they differ: Claude Code calls its status line every few seconds.
    async fn note_statusline_at(&self, payload: &Value, now: SystemTime, at: Instant) {
        let Some(plan) = claude::from_event(payload, now, now) else { return };
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if inner.claude.as_ref() == Some(&plan) {
                return;
            }
            inner.claude = Some(plan.clone());
        }
        self.save(&plan);
        let snapshot = self.snapshot_at(now);
        self.announce(snapshot, at).await;
    }

    /// Sends the snapshot when it differs from what a UI last heard, at most
    /// once per [`MIN_GAP`]. The first snapshot of a run is not a change: a UI
    /// asks for it with `Snapshot`.
    async fn announce(&self, snapshot: String, at: Instant) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match &inner.announced {
                None => {
                    inner.announced = Some(snapshot);
                    return;
                }
                Some(announced) if *announced == snapshot => return,
                Some(_) => {}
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

impl Default for Usage {
    fn default() -> Self {
        Self::new()
    }
}

/// Serves `org.coucou.Usage1` on the daemon's connection and starts the poll.
/// The cached Claude numbers are in place before the interface answers.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let usage = Arc::new(Usage::with_emitter(emitter));
    let _ = CURRENT.set(usage.clone());
    usage.load_cache();
    conn.object_server().at(crate::OBJECT_PATH, iface::Usage1::new(usage.clone())).await?;
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(POLL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            usage.refresh().await;
        }
    });
    Ok(())
}
