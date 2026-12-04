//! The companion: the overall state the character acts out, its reactions, the
//! Camp unit of every session, and the daemon's own settings (DESIGN.md 5.6 and
//! 7.2; kde/work/companion-daemon.md).
//!
//! One object decides what the character is doing and dresses every session, so
//! the panel, the popup and the desktop companion cannot disagree. It reads the
//! registry (never writes anything but a session's `unit`), listens for the
//! approval queue's own signals instead of reaching into another module, and
//! serves `Daemon1.Companion`, `GetSettings` and `SetSettings` through
//! `crate::dbus`.
//!
//! State lives behind one mutex and is only ever locked for the few lines that
//! change it: nothing here takes the registry lock inside the companion's, so a
//! slow registry never blocks the character and no task can deadlock on the two.

pub mod mission;
pub mod reactions;
pub mod settings;
pub mod state;
pub mod units;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc, Notify};
use zbus::export::futures_core::Stream;
use zbus::object_server::SignalEmitter;

use crate::registry::{BlockedOn, Change, Registry, State, Update};
use mission::{Catalogue, MissionControl};
use reactions::{Debounce, Mood};
use settings::{SettingsError, SettingsStore};
use state::Overall;

/// How often Mission Control is asked again: a party changes a few times a year,
/// and ten minutes still makes a new champion appear within one coffee.
pub const REFRESH: Duration = Duration::from_secs(600);
/// How often the sleep rule is evaluated. A second is far finer than a
/// ten-minute rule needs, and one tick costs one lock and a short loop.
const TICK: Duration = Duration::from_secs(1);
/// The last moods, kept so a test can read them and a developer can see what the
/// character has been asked to do without a bus monitor.
const RECORDED: usize = 32;

/// The handle `dbus.rs` serves `Daemon1` from. It is set once by [`start`];
/// before that, the bus surface answers `Unavailable` rather than inventing a
/// state.
static CURRENT: OnceLock<Arc<Companion>> = OnceLock::new();

pub fn current() -> Option<Arc<Companion>> {
    CURRENT.get().cloned()
}

pub struct Companion {
    registry: Arc<Registry>,
    store: Arc<SettingsStore>,
    mission: Arc<dyn MissionControl>,
    /// Absent in tests: the rules and the recorded list are the same code path,
    /// only the signal is skipped.
    emitter: Option<SignalEmitter<'static>>,
    inner: Mutex<Inner>,
    /// Where the reaction task is told what happened.
    reactions: mpsc::Sender<Mood>,
    recorded: Mutex<Vec<Mood>>,
    /// Set when the settings' Mission Control addresses change, so the refresh
    /// loop does not wait its ten minutes.
    kick: Notify,
}

#[derive(Default)]
struct Inner {
    /// The last good answer from Mission Control; never cleared on a failure.
    catalogue: Option<Catalogue>,
    /// Session id → unit directory, for the sessions alive now.
    units: BTreeMap<String, String>,
    /// What this daemon last saw each session doing, for the transition rule.
    known: BTreeMap<String, Facts>,
    asleep: bool,
    last_activity_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct Facts {
    state: State,
    blocked: Option<BlockedOn>,
}

/// Starts the link and its tasks, and publishes the handle `dbus.rs` uses.
/// Called once, after `approvals::start` (whose signals it listens to).
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<Arc<Companion>> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let companion = new_with(
        registry,
        Arc::new(SettingsStore::load(settings::default_path())),
        Arc::new(mission::Http),
        Some(emitter),
        true,
    );
    let _ = CURRENT.set(companion.clone());
    spawn_approvals(companion.clone(), conn.clone());
    Ok(companion)
}

impl Companion {
    /// Tests build one without a bus or a network; the registry watcher and the
    /// debounce task run, so what a test sees is what the daemon does, but the
    /// sleep timer and the Mission Control refresh do not: a test drives both
    /// with its own clock instead of waiting for a tick.
    #[cfg(test)]
    pub(crate) fn new(
        registry: Arc<Registry>,
        store: Arc<SettingsStore>,
        mission: Arc<dyn MissionControl>,
    ) -> Arc<Companion> {
        new_with(registry, store, mission, None, false)
    }

    // ── What the bus reads ────────────────────────────────────────────────────

    /// `Daemon1.Companion`: the state, the resting mood, whether it sleeps, the
    /// character and every session's unit.
    pub fn snapshot(&self) -> Value {
        let overall = self.overall_state();
        let settings = self.store.get();
        let (asleep, catalogue) = {
            let inner = self.lock();
            (inner.asleep, inner.catalogue.clone())
        };
        let dir = match &catalogue {
            Some(catalogue) => catalogue.companion_dir(&settings.companion),
            // No Mission Control yet: a directory still works, "leader" cannot.
            None if settings.companion == "leader" || !units::valid_dir(&settings.companion) => {
                units::MOG.to_string()
            }
            None => settings.companion.clone(),
        };
        let name = match &catalogue {
            Some(catalogue) => catalogue.display_name(&dir),
            None => mission::default_name(&dir).to_string(),
        };
        let units: serde_json::Map<String, Value> = self
            .registry
            .sessions()
            .into_iter()
            .filter(|session| session.state != State::Gone)
            .filter_map(|session| session.unit.map(|unit| (session.id, Value::String(unit))))
            .collect();
        json!({
            "state": overall.as_str(),
            "mood": state::mood(overall, asleep),
            "asleep": asleep,
            "companion": { "dir": dir, "name": name },
            "units": units,
        })
    }

    /// The parts of `Daemon1.Status` this module owns.
    ///
    /// `herdr.connected`, `herdr.protocol`, `relay.listening` and `presenters`
    /// live in `herdr/` and `approvals/`, which expose no accessor to them yet;
    /// they are reported as null rather than guessed, and the missing accessors
    /// are listed in kde/work/companion-daemon.REPORT.md. The machine list does
    /// come from the registry, and Hex is simply not run by this daemon.
    pub fn status_extra(&self) -> Value {
        let snapshot = self.registry.snapshot();
        let machines: Vec<Value> = snapshot["machines"]
            .as_array()
            .map(|machines| {
                machines
                    .iter()
                    .map(|machine| {
                        json!({
                            "id": machine["id"],
                            "label": machine["label"],
                            "reachable": machine["reachable"],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "herdr": { "connected": Value::Null, "protocol": Value::Null, "machines": machines },
            "relay": { "listening": crate::approvals::current().map(|a| a.relay_listening()) },
            "presenters": crate::approvals::current().map(|a| a.presenters()),
            "hex": { "running": crate::voice::hex_running() },
        })
    }

    pub fn settings_json(&self) -> Value {
        self.store.json()
    }

    /// `Daemon1.SetSettings`: validates, writes atomically, and tells the refresh
    /// loop when the addresses changed.
    pub fn set_settings(&self, changes: &Value) -> Result<Value, SettingsError> {
        let before = self.store.get();
        let json = self.store.set(changes)?;
        let after = self.store.get();
        if before.mission_control != after.mission_control {
            self.kick.notify_one();
        }
        Ok(json)
    }

    // ── Reactions ─────────────────────────────────────────────────────────────

    /// Queues a mood for the debounce task. Never blocks: a full queue means a
    /// burst is already being collapsed, and one reaction is the point.
    fn react(&self, mood: Mood) {
        let _ = self.reactions.try_send(mood);
    }

    async fn emit(&self, mood: Mood) {
        {
            let mut recorded = self.recorded.lock().unwrap_or_else(|p| p.into_inner());
            recorded.push(mood);
            if recorded.len() > RECORDED {
                recorded.remove(0);
            }
        }
        if let Some(emitter) = &self.emitter {
            crate::dbus::emit_reaction(emitter, mood.as_str()).await;
        }
    }

    /// Test-only view of what the bus would have heard.
    #[cfg(test)]
    pub(crate) fn reactions(&self) -> Vec<Mood> {
        self.recorded.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    // ── The registry ──────────────────────────────────────────────────────────

    fn overall_state(&self) -> Overall {
        let pending = self.registry.snapshot()["pending"].as_array().map_or(0, Vec::len);
        state::overall(pending, &self.registry.sessions())
    }

    /// A session appearing greets, a finish is happy, an error annoyed, a card
    /// alert. The first snapshot of a running daemon is a world it did not watch
    /// being born, so the sessions already there greet once together (one
    /// reaction, because of the debounce); after that only real transitions do.
    fn on_change(&self, change: Change) {
        match change {
            Change::Changed(id, json) => {
                self.note_activity();
                let Some(facts) = facts_of(&json) else { return };
                let previous = self.lock().known.insert(id, facts);
                let mood = reactions::transition(previous.map(|f| f.state), facts.state, facts.blocked);
                if let Some(mood) = mood {
                    self.react(mood);
                }
                self.sync_units();
            }
            Change::Removed(id) => {
                self.note_activity();
                self.lock().known.remove(&id);
                self.sync_units();
            }
            // A machine appearing is herdr's business; the character has nothing
            // to say about it.
            Change::Topology(_) => {}
        }
    }

    /// Anything happening is a reason not to sleep.
    fn note_activity(&self) {
        let was_asleep = {
            let mut inner = self.lock();
            inner.last_activity_ms = now_ms();
            std::mem::take(&mut inner.asleep)
        };
        if was_asleep {
            self.react(Mood::Wake);
        }
    }

    fn update_sleep(&self) {
        self.update_sleep_at(now_ms());
    }

    /// The sleep transition, at a caller's clock so a test does not wait ten
    /// minutes. Nothing to report for ten quiet minutes: asleep.
    pub(crate) fn update_sleep_at(&self, now: u64) {
        let overall = self.overall_state();
        let after_min = self.store.get().asleep_after_min;
        let last = self.lock().last_activity_ms;
        let asleep = !overall.busy() && state::asleep(now, last, after_min);
        let changed = {
            let mut inner = self.lock();
            let was = inner.asleep;
            inner.asleep = asleep;
            was != asleep
        };
        if changed {
            self.react(if asleep { Mood::Sleep } else { Mood::Wake });
        }
    }

    // ── Units ─────────────────────────────────────────────────────────────────

    /// Writes each live session's unit into the registry, and only when it
    /// changed (the registry turns an identical edit into no signal at all).
    fn sync_units(&self) {
        let sessions = self.registry.sessions();
        let live: Vec<String> = sessions
            .iter()
            .filter(|session| session.state != State::Gone)
            .map(|session| session.id.clone())
            .collect();
        let changes: Vec<(String, String)> = {
            let mut inner = self.lock();
            // Both maps follow the sessions that exist: a daemon left running
            // for weeks must not remember every session it ever saw.
            inner.units.retain(|id, _| live.contains(id));
            inner.known.retain(|id, _| live.contains(id));
            let Some(catalogue) = &inner.catalogue else { return };
            let next = units::assign_units(&inner.units, &live, &catalogue.tiers);
            let mut changes: Vec<(String, String)> = Vec::new();
            for (id, dir) in &next {
                if inner.units.get(id) != Some(dir) {
                    changes.push((id.clone(), dir.clone()));
                }
            }
            inner.units = next;
            changes
        };
        for (id, dir) in changes {
            self.registry.apply(Update::Edit(id, Box::new(move |session| session.unit = Some(dir))));
        }
    }

    /// Asks Mission Control for the party. A failure keeps the last good list:
    /// a dashboard that is down must not strip every session of its unit.
    pub(crate) async fn refresh_catalogue(&self) {
        let settings = self.store.get();
        let catalogue =
            mission::fetch(self.mission.as_ref(), &settings.mission_control, &settings.companion).await;
        let Some(catalogue) = catalogue else { return };
        self.lock().catalogue = Some(catalogue);
        // Even an unchanged party syncs: a session may have appeared while the
        // answer was in flight.
        self.sync_units();
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Builds the object and starts the tasks every surface depends on: the registry
/// watcher, the debouncing reaction task, the sleep timer and the Mission
/// Control refresh.
fn new_with(
    registry: Arc<Registry>,
    store: Arc<SettingsStore>,
    mission: Arc<dyn MissionControl>,
    emitter: Option<SignalEmitter<'static>>,
    // Whether the timers that only a running daemon needs are started.
    timers: bool,
) -> Arc<Companion> {
    let (tx, rx) = mpsc::channel(64);
    let companion = Arc::new(Companion {
        registry,
        store,
        mission,
        emitter,
        inner: Mutex::new(Inner { last_activity_ms: now_ms(), ..Inner::default() }),
        reactions: tx,
        recorded: Mutex::new(Vec::new()),
        kick: Notify::new(),
    });

    {
        let app = companion.clone();
        let mut changes = app.registry.subscribe();
        tokio::spawn(async move {
            loop {
                match changes.recv().await {
                    Ok(change) => app.on_change(change),
                    // A burst bigger than the registry's buffer: the sessions are
                    // still right, only the moods of some changes are lost.
                    Err(broadcast::error::RecvError::Lagged(by)) => {
                        eprintln!("companion: fell behind the registry by {by} changes");
                        app.sync_units();
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }
    {
        let app = companion.clone();
        tokio::spawn(async move { reaction_loop(app, rx).await });
    }
    if timers {
        let app = companion.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(TICK);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                app.update_sleep();
            }
        });
    }
    if timers {
        let app = companion.clone();
        tokio::spawn(async move {
            loop {
                app.refresh_catalogue().await;
                tokio::select! {
                    () = tokio::time::sleep(REFRESH) => {}
                    () = app.kick.notified() => {}
                }
            }
        });
    }
    companion
}

/// One reaction per burst: waits for a window to close, then emits the most
/// important mood it collected.
async fn reaction_loop(app: Arc<Companion>, mut rx: mpsc::Receiver<Mood>) {
    let mut debounce = Debounce::default();
    loop {
        if debounce.pending() {
            let wait = Duration::from_millis(debounce.wait_ms(now_ms()));
            tokio::select! {
                mood = rx.recv() => match mood {
                    Some(mood) => debounce.push(now_ms(), mood),
                    None => return,
                },
                () = tokio::time::sleep(wait) => {
                    if let Some(mood) = debounce.take(now_ms()) {
                        app.emit(mood).await;
                    }
                }
            }
        } else {
            match rx.recv().await {
                Some(mood) => debounce.push(now_ms(), mood),
                None => return,
            }
        }
    }
}

/// The approval queue's own `Requested`/`Resolved`, from this daemon's unique
/// name only: another Coucou on the bus must not make this character jump. A
/// signal stream rather than a `Proxy` so the exact rule the brief asks for is
/// visible here, and no other interface's signals can arrive.
fn spawn_approvals(app: Arc<Companion>, conn: zbus::Connection) {
    tokio::spawn(async move {
        if let Err(err) = watch_approvals(app, conn).await {
            eprintln!("companion: approval reactions are off: {err}");
        }
    });
}

async fn watch_approvals(app: Arc<Companion>, conn: zbus::Connection) -> zbus::Result<()> {
    let Some(unique) = conn.unique_name().map(|name| name.to_string()) else {
        eprintln!("companion: no unique bus name yet; approval reactions are off");
        return Ok(());
    };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(unique)?
        .interface("org.coucou.Approvals1")?
        .build();
    let stream = zbus::MessageStream::for_match_rule(rule, &conn, Some(64)).await?;
    let mut stream = Box::pin(stream);
    loop {
        let next = std::future::poll_fn(|cx| stream.as_mut().poll_next(cx)).await;
        match next {
            Some(Ok(message)) => app.on_approval_signal(&message),
            // The bus dropped the rule (a disconnect, a restart): say so once and
            // leave the rest of the daemon alone. Reactions from the registry
            // still work.
            Some(Err(err)) => {
                eprintln!("companion: the approval signal stream ended: {err}");
                return Ok(());
            }
            None => return Ok(()),
        }
    }
}

impl Companion {
    fn on_approval_signal(&self, message: &zbus::Message) {
        let member = message.header().member().map(|name| name.as_str().to_string()).unwrap_or_default();
        match member.as_str() {
            "Requested" => {
                self.note_activity();
                self.react(Mood::Alert);
            }
            "Resolved" => {
                let Ok((_id, outcome, _by)) = message.body().deserialize::<(String, String, String)>() else {
                    return;
                };
                self.note_activity();
                if let Some(mood) = reactions::outcome_mood(&outcome) {
                    self.react(mood);
                }
            }
            _ => {}
        }
    }
}

fn facts_of(json: &Value) -> Option<Facts> {
    let state: State = serde_json::from_value(json.get("state")?.clone()).ok()?;
    let blocked: Option<BlockedOn> = json
        .get("blockedOn")
        .and_then(|value| serde_json::from_value(value.clone()).ok());
    Some(Facts { state, blocked })
}

/// Milliseconds since this process started: monotonic, and small enough that no
/// arithmetic below overflows.
fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
