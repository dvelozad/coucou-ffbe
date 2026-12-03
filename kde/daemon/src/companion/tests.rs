//! What the companion does while the registry changes, without a bus and without
//! a network, and one end-to-end check on a private bus.
//!
//! The registry watcher, the debounce task and the sleep timer are the same code
//! the daemon runs, so these tests exercise the real path: a session appears or
//! finishes, and the moods that would be emitted are read back from the
//! companion instead of from the bus.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::mission::fixture::Fixture;
use super::mission::{CURATED, PARTY};
use super::reactions::Mood;
use super::settings::SettingsStore;
use super::units::{MOG, MOOGLE};
use super::Companion;
use crate::registry::{BlockedOn, Registry, Session, State, Update};

const LOOPBACK: &str = "http://127.0.0.1:8811";

/// Longer than the debounce window, so whatever a burst produced has been
/// emitted by the time a test looks.
const AFTER_WINDOW: Duration = Duration::from_millis(350);

fn temp_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let path = std::env::temp_dir().join(format!(
        "coucou-companion-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("test dir");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod 0700");
    path
}

fn empty_registry() -> Arc<Registry> {
    Arc::new(Registry::default())
}

fn new_companion(registry: &Arc<Registry>, mission: Arc<Fixture>) -> Arc<Companion> {
    let store = Arc::new(SettingsStore::load(None));
    Companion::new(registry.clone(), store, mission)
}

fn session(harness: &str, key: &str, state: State) -> Session {
    let mut session = Session::new("local", harness, harness, key);
    session.native_id = Some(key.to_string());
    session.state = state;
    session.seen = state != State::Done;
    session
}

fn start(registry: &Registry, key: &str) -> String {
    let session = session("claude", key, State::Working);
    let id = session.id.clone();
    registry.apply(Update::Upsert(session));
    id
}

fn set(registry: &Registry, id: &str, state: State, blocked: Option<BlockedOn>) {
    registry.apply(Update::Edit(
        id.to_string(),
        Box::new(move |session| {
            session.state = state;
            session.blocked_on = blocked;
            session.seen = state != State::Done;
        }),
    ));
}

fn states(companion: &Companion) -> Vec<Mood> {
    companion.reactions()
}

#[tokio::test]
async fn a_session_starting_greets_and_finishing_is_happy() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));

    let id = start(&registry, "a");
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet]);

    set(&registry, &id, State::Done, None);
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet, Mood::Happy], "one session, one mood per change");
}

#[tokio::test]
async fn an_error_is_annoyed_and_a_card_alerts() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));

    let id = start(&registry, "a");
    tokio::time::sleep(AFTER_WINDOW).await;
    set(&registry, &id, State::Error, None);
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet, Mood::Annoyed]);

    set(&registry, &id, State::Blocked, Some(BlockedOn::Approval));
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet, Mood::Annoyed, Mood::Alert]);
}

#[tokio::test]
async fn a_hand_back_to_the_terminal_is_not_a_card() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));

    let id = start(&registry, "a");
    set(&registry, &id, State::Blocked, Some(BlockedOn::Terminal));
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet]);
}

#[tokio::test]
async fn a_burst_of_sessions_is_one_reaction() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));

    for key in ["a", "b", "c", "d"] {
        start(&registry, key);
    }
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Greet], "four starts, one greeting");
}

#[tokio::test]
async fn the_state_is_the_documented_priority() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));

    let a = start(&registry, "a");
    assert_eq!(companion.snapshot()["state"], "working");

    set(&registry, &a, State::Done, None);
    assert_eq!(companion.snapshot()["state"], "done");
    assert_eq!(companion.snapshot()["mood"], "happy");

    set(&registry, &a, State::Working, None);
    registry.apply(Update::Pending(vec![json!({ "id": "r-1" })]));
    assert_eq!(companion.snapshot()["state"], "blocked", "a waiting request wins");
    assert_eq!(companion.snapshot()["mood"], "alert");

    registry.apply(Update::Pending(Vec::new()));
    set(&registry, &a, State::Done, None);
    // A done session somebody looked at is idle again.
    registry.apply(Update::Edit(a.clone(), Box::new(|session| session.seen = true)));
    assert_eq!(companion.snapshot()["state"], "idle");
    assert_eq!(companion.snapshot()["mood"], "");
}

#[tokio::test]
async fn ten_quiet_minutes_put_it_to_sleep_and_anything_wakes_it() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    // The setting the user would have: ten minutes.
    companion
        .set_settings(&json!({ "asleepAfterMin": 10 }))
        .expect("settings");

    assert_eq!(companion.snapshot()["asleep"], false);
    companion.update_sleep_at(super::now_ms() + 11 * 60_000);
    assert_eq!(companion.snapshot()["asleep"], true);
    assert_eq!(companion.snapshot()["mood"], "sleep");
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Sleep]);

    // A session starting is a reason to wake up; the greeting outranks the wake,
    // and one reaction is the point.
    start(&registry, "a");
    tokio::time::sleep(AFTER_WINDOW).await;
    assert_eq!(states(&companion), [Mood::Sleep, Mood::Greet]);
    assert_eq!(companion.snapshot()["asleep"], false);
}

#[tokio::test]
async fn a_quiet_but_unseen_finish_keeps_it_awake() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    let id = start(&registry, "a");
    set(&registry, &id, State::Done, None);

    companion.update_sleep_at(super::now_ms() + 60 * 60_000);
    assert_eq!(companion.snapshot()["asleep"], false, "done and unseen is news");
    assert_eq!(companion.snapshot()["state"], "done");
}

#[tokio::test]
async fn asleep_after_min_zero_never_sleeps() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    companion.set_settings(&json!({ "asleepAfterMin": 0 })).expect("settings");
    companion.update_sleep_at(super::now_ms() + 24 * 60 * 60_000);
    assert_eq!(companion.snapshot()["asleep"], false);
}

fn party() -> Value {
    json!({ "active": "u1", "party": ["u1", "u2", "u3"], "members": [
        { "id": "u1", "character": "u1", "name": "Kelvin" },
        { "id": "u2", "character": "u2", "name": "Newton" },
        { "id": "u3", "character": "ravus", "name": "Ravus" }] })
}

fn curated() -> Value {
    json!({ "characters": [{ "id": "clive", "dir": "u9" }, { "id": "regis", "dir": "u8" }] })
}

fn mission() -> Arc<Fixture> {
    Arc::new(
        Fixture::new()
            .with(LOOPBACK, PARTY, party())
            .with(LOOPBACK, CURATED, curated()),
    )
}

#[tokio::test]
async fn every_session_gets_a_party_unit_through_the_registry() {
    let registry = empty_registry();
    let companion = new_companion(&registry, mission());
    let a = start(&registry, "a");
    let b = start(&registry, "b");
    companion.refresh_catalogue().await;

    let unit = |id: &str| registry.get(id).and_then(|session| session.unit);
    let first = unit(&a).expect("a unit");
    let second = unit(&b).expect("a unit");
    assert_ne!(first, second, "the party is big enough for two");

    let json = companion.snapshot();
    assert_eq!(json["units"][&a], Value::String(first.clone()));
    assert_eq!(json["units"][&b], Value::String(second.clone()));
    assert_eq!(json["companion"]["dir"], MOG, "the default character is Mog");
    assert_eq!(json["companion"]["name"], "Mog");

    // A session that ends gives its unit back, and the survivors keep theirs.
    set(&registry, &b, State::Gone, None);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(companion.snapshot()["units"].get(&b).is_none(), "gone sessions are not dressed");
    assert_eq!(unit(&a), Some(first), "and nobody else moves");
}

#[tokio::test]
async fn a_dashboard_that_goes_down_keeps_the_last_good_list() {
    let registry = empty_registry();
    let mission = mission();
    let companion = new_companion(&registry, mission.clone());
    let a = start(&registry, "a");
    companion.refresh_catalogue().await;
    let unit = registry.get(&a).and_then(|session| session.unit).expect("a unit");

    mission.forget();
    companion.refresh_catalogue().await;
    assert_eq!(registry.get(&a).and_then(|session| session.unit), Some(unit.clone()));
    assert_eq!(companion.snapshot()["units"][&a], Value::String(unit));
}

#[tokio::test]
async fn the_configured_companion_is_the_one_every_surface_shows() {
    let registry = empty_registry();
    let companion = new_companion(&registry, mission());
    companion.refresh_catalogue().await;

    // "" is Mog; "leader" is the party's active member.
    assert_eq!(companion.snapshot()["companion"]["dir"], MOG);
    companion.set_settings(&json!({ "companion": "leader" })).expect("leader");
    assert_eq!(companion.snapshot()["companion"]["dir"], "u1");
    assert_eq!(companion.snapshot()["companion"]["name"], "Kelvin");

    companion.set_settings(&json!({ "companion": MOOGLE })).expect("moogle");
    assert_eq!(companion.snapshot()["companion"]["dir"], MOOGLE);
    assert_eq!(companion.snapshot()["companion"]["name"], "Moogle", "the party does not name it");

    // Without Mission Control a directory still works; "leader" falls back.
    let bare_registry = empty_registry();
    let bare = new_companion(&bare_registry, Arc::new(Fixture::new()));
    bare.set_settings(&json!({ "companion": "leader" })).expect("leader");
    assert_eq!(bare.snapshot()["companion"]["dir"], MOG);
}

#[tokio::test]
async fn the_session_unit_is_never_the_companion() {
    let registry = empty_registry();
    let companion = new_companion(&registry, mission());
    companion.refresh_catalogue().await;
    companion.set_settings(&json!({ "companion": "u1" })).expect("settings");
    companion.refresh_catalogue().await;

    let a = start(&registry, "a");
    let b = start(&registry, "b");
    tokio::time::sleep(Duration::from_millis(20)).await;
    companion.refresh_catalogue().await;
    for id in [&a, &b] {
        let unit = registry.get(id).and_then(|session| session.unit).expect("a unit");
        assert_ne!(unit, "u1", "the companion is not also a session's unit");
    }
}

#[tokio::test]
async fn status_reports_null_for_what_the_other_modules_do_not_expose() {
    use crate::registry::Machine;
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    registry.apply(Update::Machine(Machine {
        id: "local".into(),
        label: "This computer".into(),
        reachable: true,
        last_seen: None,
        remote: false,
        workspaces: Vec::new(),
    }));

    let extra = companion.status_extra();
    assert!(extra["herdr"]["connected"].is_null(), "herdr keeps its state to itself");
    assert!(extra["herdr"]["protocol"].is_null());
    assert!(extra["relay"]["listening"].is_null());
    assert!(extra["presenters"].is_null());
    assert_eq!(extra["hex"]["running"], false);
    assert_eq!(extra["herdr"]["machines"][0]["id"], "local");
    assert_eq!(extra["herdr"]["machines"][0]["label"], "This computer");
}

#[tokio::test]
async fn the_settings_it_answers_are_the_documented_five() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    let settings = companion.settings_json();
    let object = settings.as_object().expect("an object");
    assert_eq!(object.len(), 5);
    for key in ["companion", "sounds", "missionControl", "asleepAfterMin", "cardTimeoutHint"] {
        assert!(object.contains_key(key), "{key} is missing");
    }
    assert_eq!(settings["missionControl"], json!([LOOPBACK]));
}

#[tokio::test]
async fn a_refused_setting_leaves_the_old_one_in_place() {
    let registry = empty_registry();
    let companion = new_companion(&registry, Arc::new(Fixture::new()));
    assert!(companion.set_settings(&json!({ "companion": "not a directory" })).is_err());
    assert_eq!(companion.settings_json()["companion"], "");
    assert!(companion.set_settings(&json!({ "theme": "dark" })).is_err());
}

// ── On a private bus ─────────────────────────────────────────────────────────

/// The end-to-end check from the brief: on a private bus, `Companion` and
/// `GetSettings` answer, and a hook event written to the relay socket produces
/// the expected `Reaction` signals.
///
/// It only runs when `COUCOUD_TEST_BUS=1` says a private bus is there: it claims
/// a bus name and binds the relay socket, and `build-daemon.sh test` on its own
/// must never touch the user's session bus. The documented command (the report,
/// and `kde/work/README.md`) runs it inside `dbus-run-session`.
#[tokio::test]
async fn a_hook_event_on_a_private_bus_produces_a_reaction() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        return;
    }

    let home = temp_dir("gate");
    let run = home.join("run");
    std::fs::create_dir_all(&run).expect("runtime dir");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).expect("chmod 0700");
    // The daemon reads these: one throwaway runtime directory for the relay
    // socket, one throwaway configuration directory for kde.json.
    std::env::set_var("XDG_RUNTIME_DIR", &run);
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("HOME", &home);
    let name = std::env::var("COUCOUD_BUS_NAME")
        .unwrap_or_else(|_| format!("org.coucou.Test{}", std::process::id()));

    let registry = empty_registry();
    let conn = crate::dbus::connect().await.expect("the private bus");
    crate::caller::init(&conn);
    crate::approvals::start(registry.clone(), &conn).await.expect("approvals");
    super::start(registry.clone(), &conn).await.expect("the companion");
    crate::dbus::claim_name(&conn).await.expect("the bus name");

    let proxy = zbus::Proxy::new(&conn, name.as_str(), crate::OBJECT_PATH, "org.coucou.Daemon1")
        .await
        .expect("a proxy");

    let settings: String = proxy.call("GetSettings", &()).await.expect("GetSettings");
    let settings: Value = serde_json::from_str(&settings).expect("settings JSON");
    assert_eq!(settings["asleepAfterMin"], 10);

    let companion: String = proxy.call("Companion", &()).await.expect("Companion");
    let companion: Value = serde_json::from_str(&companion).expect("companion JSON");
    assert_eq!(companion["state"], "idle");
    assert_eq!(companion["companion"]["dir"], MOG);
    assert!(companion["units"].is_object());

    let status: String = proxy.call("Status", &()).await.expect("Status");
    let status: Value = serde_json::from_str(&status).expect("status JSON");
    assert_eq!(status["contract"], crate::CONTRACT);

    let mut reactions = proxy.receive_signal("Reaction").await.expect("the signal");

    // A session starts: the relay writes one line and closes.
    let socket = run.join("coucou.sock");
    let start = json!({ "hook_event_name": "SessionStart", "session_id": "gate-1", "coucou_agent": "claude" });
    send_hook(&socket, &start).await;
    assert_eq!(next_reaction(&mut reactions).await.as_deref(), Some("greet"));

    // It finishes: one mood per turn.
    let stop = json!({ "hook_event_name": "Stop", "session_id": "gate-1", "coucou_agent": "claude" });
    send_hook(&socket, &stop).await;
    assert_eq!(next_reaction(&mut reactions).await.as_deref(), Some("happy"));

    // And the state the widget reads agrees.
    let companion: String = proxy.call("Companion", &()).await.expect("Companion");
    let companion: Value = serde_json::from_str(&companion).expect("companion JSON");
    assert_eq!(companion["state"], "done");
    assert_eq!(companion["mood"], "happy");

    // The approval path: a card alerts, allowing it is love, and the agent gets
    // its one line. The caller check would refuse this test binary, so it is
    // named in the daemon's own development allow-list (`caller.rs`).
    let exe = std::env::current_exe().expect("the test binary");
    std::env::set_var("COUCOUD_ALLOW_EXE", &exe);
    let approvals = zbus::Proxy::new(&conn, name.as_str(), crate::OBJECT_PATH, "org.coucou.Approvals1")
        .await
        .expect("an approvals proxy");
    let token: String = approvals.call("RegisterPresenter", &("widget",)).await.expect("RegisterPresenter");
    assert!(!token.is_empty(), "a presenter token");

    let mut relay = tokio::net::UnixStream::connect(&socket).await.expect("the relay socket");
    let request = json!({ "hook_event_name": "PermissionRequest", "session_id": "gate-2",
                          "tool_name": "Bash", "tool_input": { "command": "true" },
                          "coucou_agent": "claude" });
    relay.write_all(format!("{request}\n").as_bytes()).await.expect("write");
    assert_eq!(next_reaction(&mut reactions).await.as_deref(), Some("alert"), "a waiting card alerts");

    let pending: String = approvals.call("Pending", &()).await.expect("Pending");
    let pending: Value = serde_json::from_str(&pending).expect("pending JSON");
    let id = pending[0]["id"].as_str().expect("a request id").to_string();

    let _: () = approvals.call("Shown", &(token.as_str(), id.as_str())).await.expect("Shown");
    // The contract's click guard: nothing is decided within 600 ms of the card.
    tokio::time::sleep(Duration::from_millis(700)).await;
    let decided: bool = approvals
        .call(
            "Decide",
            &(token.as_str(), id.as_str(), "allow", r#"{"surface":"widget","pointer":"mouse","msSinceShown":700}"#),
        )
        .await
        .expect("Decide");
    assert!(decided, "the decision was accepted");
    assert_eq!(next_reaction(&mut reactions).await.as_deref(), Some("love"), "allowed");

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut reader = tokio::io::BufReader::new(relay);
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
        .await
        .expect("the relay's answer")
        .expect("read");
    assert_eq!(line.trim(), "allow", "the agent got exactly its answer");

    // Settings: an allow-listed caller writes the file, and the signal carries
    // what every surface now shows.
    let mut changed = proxy.receive_signal("SettingsChanged").await.expect("the signal");
    let set: String = proxy.call("SetSettings", &(r#"{"sounds":false}"#)).await.expect("SetSettings");
    let set: Value = serde_json::from_str(&set).expect("settings JSON");
    assert_eq!(set["sounds"], false);
    let announced = next_reaction(&mut changed).await.expect("a SettingsChanged signal");
    let announced: Value = serde_json::from_str(&announced).expect("the signal's JSON");
    assert_eq!(announced["sounds"], false);
    let file: Value = serde_json::from_str(
        &std::fs::read_to_string(home.join("config").join("coucou").join("kde.json")).expect("the file"),
    )
    .expect("the file's JSON");
    assert_eq!(file["sounds"], false);

    // A key a UI may not set is refused under the daemon's own error name.
    let refused: Result<String, zbus::Error> = proxy.call("SetSettings", &(r#"{"theme":"dark"}"#)).await;
    let name = refused.expect_err("an unknown key is refused").to_string();
    assert!(name.contains("org.coucou.Error.Invalid"), "{name}");

    let _ = std::fs::remove_dir_all(home);
}

async fn send_hook(socket: &Path, payload: &Value) {
    use tokio::io::AsyncWriteExt;
    let mut stream = tokio::net::UnixStream::connect(socket).await.expect("the relay socket");
    stream.write_all(format!("{payload}\n").as_bytes()).await.expect("write");
    stream.flush().await.expect("flush");
    // The relay closes its side after a fire-and-forget event; give it a moment
    // so the daemon has the payload before the next assertion.
    tokio::time::sleep(Duration::from_millis(50)).await;
}

/// The next `Reaction(mood)`, or none if the daemon stayed quiet for three
/// seconds.
async fn next_reaction(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<String> {
    use zbus::export::futures_core::Stream;
    let next = std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx));
    let message = tokio::time::timeout(Duration::from_secs(3), next).await.ok()??;
    message.body().deserialize::<String>().ok()
}
