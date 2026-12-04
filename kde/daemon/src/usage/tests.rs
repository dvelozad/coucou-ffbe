//! The whole usage path against a throwaway home: Codex's session files,
//! Claude's status line payload, the cache file, the contract's JSON and the
//! once-a-minute `Changed`.
//!
//! Every file a test writes lives in its own `Home`; nothing here reads the real
//! `~/.codex`, `~/.claude` or data folder, and every number is synthetic.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::{time, Usage, MIN_GAP};

/// 2026-12-03T19:30:00Z, the instant the daemon's other tests use.
const BASE: u64 = 1_796_326_200;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// A throwaway home, 0700, removed afterwards.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-usage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a throwaway home");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        Home { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("a fixture directory");
        }
        std::fs::write(&path, text).expect("a fixture file");
        path
    }

    /// A session file in Codex's own layout, at `relative` below `sessions/`.
    fn rollout(&self, name: &str, lines: &[String]) -> PathBuf {
        self.write(&format!(".codex/sessions/2026/12/03/{name}"), &lines.join("\n"))
    }

    /// Pins a file's mtime, so "newest session" is decided by the test.
    fn mtime(&self, relative: &str, secs: u64) {
        let file = std::fs::File::options().write(true).open(self.path.join(relative)).expect("a fixture file");
        file.set_modified(at(secs)).expect("mtime");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// One `token_count` line as Codex writes it.
fn codex_line(at_secs: u64, five: f64, week: f64, reset_five: u64, reset_week: u64) -> String {
    json!({
        "timestamp": time::rfc3339(at(at_secs)),
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": { "last_token_usage": { "total_tokens": 1000 }, "model_context_window": 200_000 },
            "rate_limits": {
                "limit_id": "codex",
                "primary": { "used_percent": five, "window_minutes": 300, "resets_at": reset_five },
                "secondary": { "used_percent": week, "window_minutes": 10080, "resets_at": reset_week },
                "plan_type": "plus",
            },
        },
    })
    .to_string()
}

/// One Claude Code status line payload as the relay forwards it.
fn statusline(five: u64, week: u64, reset_five: u64, reset_week: u64) -> Value {
    json!({
        "hook_event_name": "StatusLine",
        "session_id": "synthetic-session",
        "rate_limits": {
            "five_hour": { "used_percentage": five, "resets_at": reset_five },
            "seven_day": { "used_percentage": week, "resets_at": reset_week },
        },
    })
}

fn snapshot(usage: &Usage, now: SystemTime) -> Value {
    serde_json::from_str(&usage.snapshot_at(now)).expect("the snapshot is JSON")
}

// ── Codex ─────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_codex_session_file_becomes_a_codex_plan() {
    let home = Home::new();
    home.rollout(
        "rollout-2026-12-03T10-00-00-abc.jsonl",
        &[
            r#"{"timestamp":"2026-12-03T18:00:00Z","type":"session_meta","payload":{"id":"abc"}}"#.to_string(),
            codex_line(BASE - 600, 7.0, 1.0, BASE + 3 * 3600, BASE + 5 * 86_400),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[]}}"#.to_string(),
            codex_line(BASE - 60, 12.5, 2.0, BASE + 3 * 3600, BASE + 5 * 86_400),
        ],
    );
    let usage = Usage::in_home(home.path());
    usage.refresh_at(at(BASE), Instant::now()).await;

    let value = snapshot(&usage, at(BASE));
    let plans = value["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 1);
    let plan = &plans[0];
    assert_eq!(plan["id"], "codex");
    assert_eq!(plan["label"], "Codex");
    assert_eq!(plan["source"], "file");
    // The last line of the session is the answer, and its own timestamp is asOf.
    assert_eq!(plan["asOf"], time::rfc3339(at(BASE - 60)));
    assert_eq!(plan["stale"], false);
    let windows = plan["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0]["label"], "5h");
    assert_eq!(windows[0]["usedPct"].as_f64(), Some(12.5));
    assert_eq!(windows[0]["resetsAt"], time::rfc3339(at(BASE + 3 * 3600)));
    assert_eq!(windows[1]["label"], "7d");
    assert_eq!(windows[1]["usedPct"].as_f64(), Some(2.0));
}

#[tokio::test]
async fn the_newest_session_is_the_one_read_and_an_older_one_answers_when_it_cannot() {
    let home = Home::new();
    home.rollout(
        "rollout-2026-12-03T09-00-00-old.jsonl",
        &[codex_line(BASE - 5 * 3600, 90.0, 80.0, BASE + 3600, BASE + 86_400)],
    );
    let newer = home.rollout(
        "rollout-2026-12-03T12-00-00-new.jsonl",
        &[codex_line(BASE - 60, 20.0, 10.0, BASE + 3600, BASE + 86_400)],
    );
    home.mtime(".codex/sessions/2026/12/03/rollout-2026-12-03T09-00-00-old.jsonl", BASE - 4000);
    home.mtime(".codex/sessions/2026/12/03/rollout-2026-12-03T12-00-00-new.jsonl", BASE - 100);

    let usage = Usage::in_home(home.path());
    usage.refresh_at(at(BASE), Instant::now()).await;
    let value = snapshot(&usage, at(BASE));
    assert_eq!(value["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(20.0));
    assert_eq!(value["plans"][0]["asOf"], time::rfc3339(at(BASE - 60)));

    // A session that has not run a turn yet has no numbers: the next newest
    // one answers, with its own (older) asOf.
    std::fs::write(&newer, r#"{"type":"session_meta","payload":{"id":"new"}}"#).unwrap();
    home.mtime(".codex/sessions/2026/12/03/rollout-2026-12-03T12-00-00-new.jsonl", BASE - 50);
    usage.refresh_at(at(BASE), Instant::now()).await;
    let value = snapshot(&usage, at(BASE));
    assert_eq!(value["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(90.0));
    assert_eq!(value["plans"][0]["asOf"], time::rfc3339(at(BASE - 5 * 3600)));
    assert_eq!(value["plans"][0]["stale"], true);
}

#[tokio::test]
async fn no_codex_file_is_no_entry_and_a_bad_one_is_no_entry_either() {
    // Nothing at all: no plan, and no invented 0 %.
    let empty = Home::new();
    let usage = Usage::in_home(empty.path());
    usage.refresh_at(at(BASE), Instant::now()).await;
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));

    // Garbage, a percentage that is not one, and a window without a reset time.
    let home = Home::new();
    home.rollout(
        "rollout-2026-12-03T10-00-00-bad.jsonl",
        &[
            "not json at all".to_string(),
            json!({ "timestamp": time::rfc3339(at(BASE - 60)), "type": "event_msg",
                    "payload": { "type": "token_count", "rate_limits": {
                        "primary": { "used_percent": -1, "window_minutes": 300, "resets_at": BASE + 3600 },
                        "secondary": { "used_percent": 44 } } } })
            .to_string(),
        ],
    );
    let usage = Usage::in_home(home.path());
    usage.refresh_at(at(BASE), Instant::now()).await;
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));
}

#[tokio::test]
async fn a_window_whose_reset_has_passed_is_left_out() {
    let home = Home::new();
    home.rollout(
        "rollout-2026-12-03T10-00-00-exp.jsonl",
        &[codex_line(BASE - 4 * 86_400, 70.0, 60.0, BASE - 3600, BASE + 86_400)],
    );
    let usage = Usage::in_home(home.path());
    usage.refresh_at(at(BASE), Instant::now()).await;
    let value = snapshot(&usage, at(BASE));
    let windows = value["plans"][0]["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 1, "the 5h window reset an hour ago");
    assert_eq!(windows[0]["label"], "7d");

    // Both over: the plan has nothing true left to say.
    let home = Home::new();
    home.rollout(
        "rollout-2026-12-03T10-00-00-exp.jsonl",
        &[codex_line(BASE - 8 * 86_400, 70.0, 60.0, BASE - 3600, BASE - 60)],
    );
    let usage = Usage::in_home(home.path());
    usage.refresh_at(at(BASE), Instant::now()).await;
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));
}

// ── Claude ────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_status_line_payload_becomes_a_claude_plan_and_is_kept_for_a_restart() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    usage
        .note_statusline_at(&statusline(41, 44, BASE + 3 * 3600, BASE + 5 * 86_400), at(BASE), Instant::now())
        .await;

    let value = snapshot(&usage, at(BASE));
    let plans = value["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0]["id"], "claude");
    assert_eq!(plans[0]["label"], "Claude");
    assert_eq!(plans[0]["source"], "statusline");
    assert_eq!(plans[0]["asOf"], time::rfc3339(at(BASE)));
    assert_eq!(plans[0]["stale"], false);
    let windows = plans[0]["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0]["label"], "5h");
    assert_eq!(windows[0]["usedPct"].as_f64(), Some(41.0));
    assert_eq!(windows[1]["usedPct"].as_f64(), Some(44.0));

    // Kept in the daemon's own file, readable only by its owner.
    use std::os::unix::fs::PermissionsExt;
    let cache = home.path().join(".local/share/coucou/kde-usage.json");
    let mode = std::fs::metadata(&cache).expect("the cache file").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // A restart reads it back before the first status line call.
    let restarted = Usage::in_home(home.path());
    restarted.load_cache();
    let value = snapshot(&restarted, at(BASE + 60));
    assert_eq!(value["plans"][0]["id"], "claude");
    assert_eq!(value["plans"][0]["source"], "statusline");
    assert_eq!(value["plans"][0]["asOf"], time::rfc3339(at(BASE)));
    assert_eq!(value["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(41.0));

    // An hour later the numbers are old, and said to be.
    assert_eq!(snapshot(&restarted, at(BASE + 3600))["plans"][0]["stale"], true);
}

#[tokio::test]
async fn a_status_line_without_limits_is_no_entry() {
    // An API-key account: the relay sends the event with no rate_limits.
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    usage
        .note_statusline_at(&json!({ "hook_event_name": "StatusLine", "session_id": "s" }), at(BASE), Instant::now())
        .await;
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));
    assert!(usage.signals().is_empty());
}

#[tokio::test]
async fn a_cache_file_that_is_not_ours_changes_nothing() {
    let home = Home::new();
    home.write(".local/share/coucou/kde-usage.json", "{ this is not json");
    let usage = Usage::in_home(home.path());
    usage.load_cache();
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));

    // The wrong shape, and one that is not a cache at all.
    home.write(".local/share/coucou/kde-usage.json", r#"{"claude":{"asOf":"soon","windows":[]}}"#);
    usage.load_cache();
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));
}

// ── Claude from a screen ──────────────────────────────────────────────────────

#[tokio::test]
async fn a_status_line_on_a_screen_is_claudes_plan_without_a_reset_time() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    usage.note_screen_at("Anthropic", "7d", 44.0, at(BASE), Instant::now()).await;

    let value = snapshot(&usage, at(BASE));
    let plans = value["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0]["id"], "claude");
    assert_eq!(plans[0]["label"], "Claude");
    assert_eq!(plans[0]["source"], "screen");
    assert_eq!(plans[0]["asOf"], time::rfc3339(at(BASE)));
    assert_eq!(plans[0]["stale"], false);
    let windows = plans[0]["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0]["label"], "7d");
    assert_eq!(windows[0]["usedPct"].as_f64(), Some(44.0));
    assert!(windows[0].get("resetsAt").is_none(), "the screen has no reset time: {}", windows[0]);

    // A screen reading is not the relay's number and is not kept on disk; a
    // restart reads the screen again when a session is next parsed.
    assert!(!home.path().join(".local/share/coucou/kde-usage.json").exists());
}

#[tokio::test]
async fn a_gateway_or_a_bad_status_line_is_not_the_plan() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    // FCC and the other proxies have their own quota, not the Claude plan's.
    for provider in ["FCC", "FCC LAB", "", "OpenRouter"] {
        usage.note_screen_at(provider, "7d", 44.0, at(BASE), Instant::now()).await;
    }
    usage.note_screen_at("Anthropic", "7 d", 44.0, at(BASE), Instant::now()).await;
    usage.note_screen_at("Anthropic", "7d", -1.0, at(BASE), Instant::now()).await;
    assert_eq!(snapshot(&usage, at(BASE)), json!({ "plans": [] }));
    assert!(usage.signals().is_empty());
}

#[tokio::test]
async fn a_new_screen_reading_replaces_the_last_one() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    usage.note_screen_at("Anthropic", "5h", 41.0, at(BASE), Instant::now()).await;
    usage.note_screen_at("Anthropic", "7d", 44.0, at(BASE + 30), Instant::now()).await;
    let value = snapshot(&usage, at(BASE + 30));
    let windows = value["plans"][0]["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 1, "one window per reading");
    assert_eq!(windows[0]["label"], "7d");
    assert_eq!(windows[0]["usedPct"].as_f64(), Some(44.0));
    assert_eq!(value["plans"][0]["asOf"], time::rfc3339(at(BASE + 30)));
}

#[tokio::test]
async fn the_relay_is_preferred_while_it_has_numbers_and_the_screen_answers_after() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    let t0 = Instant::now();
    // The screen first: the relay is not installed on this machine.
    usage.note_screen_at("Anthropic", "7d", 44.0, at(BASE), t0).await;
    assert_eq!(snapshot(&usage, at(BASE))["plans"][0]["source"], "screen");

    // The relay arrives with both windows: its answer is the better one.
    usage
        .note_statusline_at(&statusline(41, 44, BASE + 3600, BASE + 86_400), at(BASE), t0)
        .await;
    let value = snapshot(&usage, at(BASE));
    assert_eq!(value["plans"].as_array().unwrap().len(), 1, "one Claude entry, not two");
    assert_eq!(value["plans"][0]["source"], "statusline");

    // A fresh screen number does not displace the relay while it has a window.
    usage.note_screen_at("Anthropic", "7d", 50.0, at(BASE + 60), t0 + Duration::from_secs(10)).await;
    assert_eq!(snapshot(&usage, at(BASE + 60))["plans"][0]["source"], "statusline");

    // Once every relay window has reset, the relay has nothing to say and the
    // screen's last reading is shown, marked stale (it is not hidden).
    let after = BASE + 2 * 86_400;
    let value = snapshot(&usage, at(after));
    assert_eq!(value["plans"][0]["source"], "screen");
    assert_eq!(value["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(50.0));
    assert_eq!(value["plans"][0]["stale"], true);
}

#[tokio::test]
async fn a_screen_reading_is_stale_after_fifteen_minutes_and_a_new_one_refreshes_it() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    let t0 = Instant::now();
    usage.note_screen_at("Anthropic", "7d", 44.0, at(BASE), t0).await;
    assert_eq!(snapshot(&usage, at(BASE + 15 * 60))["plans"][0]["stale"], false);
    assert_eq!(snapshot(&usage, at(BASE + 15 * 60 + 1))["plans"][0]["stale"], true);
    // Still a reading: a stale number is the last known one, not no number.
    assert_eq!(snapshot(&usage, at(BASE + 15 * 60 + 1))["plans"].as_array().unwrap().len(), 1);

    // The next parse is a fresh reading, and a change a UI hears about.
    usage.note_screen_at("Anthropic", "7d", 44.0, at(BASE + 16 * 60), t0 + Duration::from_secs(20)).await;
    assert_eq!(snapshot(&usage, at(BASE + 16 * 60))["plans"][0]["stale"], false);
    assert_eq!(usage.signals().len(), 1);
}

// ── The signal ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn changed_is_emitted_when_a_number_changes_and_at_most_once_a_minute() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    let t0 = Instant::now();

    // The first snapshot of a run is what a UI gets from Snapshot: no signal.
    usage.note_statusline_at(&statusline(41, 44, BASE + 3600, BASE + 86_400), at(BASE), t0).await;
    assert!(usage.signals().is_empty());

    // A number changes: one signal, with the whole snapshot.
    usage.note_statusline_at(&statusline(42, 44, BASE + 3600, BASE + 86_400), at(BASE), t0 + Duration::from_secs(10)).await;
    assert_eq!(usage.signals().len(), 1);
    let sent: Value = serde_json::from_str(&usage.signals()[0]).unwrap();
    assert_eq!(sent["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(42.0));

    // Another change inside the minute: held, never dropped — Snapshot already
    // says 43, and the signal goes out when the minute allows.
    usage.note_statusline_at(&statusline(43, 44, BASE + 3600, BASE + 86_400), at(BASE), t0 + Duration::from_secs(20)).await;
    assert_eq!(usage.signals().len(), 1);
    assert_eq!(snapshot(&usage, at(BASE))["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(43.0));

    // The poll before the minute is up (it is measured from the last signal,
    // which went out at t0 + 10) does not send it either.
    let last_signal = t0 + Duration::from_secs(10);
    usage.refresh_at(at(BASE), last_signal + MIN_GAP - Duration::from_secs(1)).await;
    assert_eq!(usage.signals().len(), 1);

    // A later tick does, and the snapshot it carries is the newest one.
    usage.refresh_at(at(BASE), last_signal + MIN_GAP).await;
    assert_eq!(usage.signals().len(), 2);
    let sent: Value = serde_json::from_str(&usage.signals()[1]).unwrap();
    assert_eq!(sent["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(43.0));
}

#[tokio::test]
async fn the_same_numbers_are_not_a_change() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    let t0 = Instant::now();
    let payload = statusline(41, 44, BASE + 3600, BASE + 86_400);
    for tick in 0..5 {
        usage.note_statusline_at(&payload, at(BASE), t0 + Duration::from_secs(tick * 5)).await;
    }
    // Five status line calls, one snapshot, no signal: Claude Code calls every
    // few seconds and the numbers usually did not move.
    assert!(usage.signals().is_empty());
}

#[tokio::test]
async fn a_plan_appearing_is_a_change() {
    let home = Home::new();
    let usage = Usage::in_home(home.path());
    let t0 = Instant::now();
    usage.refresh_at(at(BASE), t0).await; // no plan: the first snapshot
    assert!(usage.signals().is_empty());
    home.rollout(
        "rollout-2026-12-03T10-00-00-abc.jsonl",
        &[codex_line(BASE - 60, 12.5, 2.0, BASE + 3600, BASE + 86_400)],
    );
    usage.refresh_at(at(BASE), t0 + Duration::from_secs(20)).await;
    assert_eq!(usage.signals().len(), 1);
    assert_eq!(serde_json::from_str::<Value>(&usage.signals()[0]).unwrap()["plans"][0]["id"], "codex");
}

// ── On a private bus ─────────────────────────────────────────────────────────

/// `Snapshot` answers and a changed number arrives as `Changed`, on a real bus.
///
/// Opt-in exactly as the other packages' bus tests: `COUCOUD_TEST_BUS=1` under
/// `dbus-run-session`. The default suite (README rule 4) never touches the
/// user's session bus.
#[tokio::test]
async fn the_bus_surface_answers_and_signals_a_change() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let home = Home::new();
    // The daemon's own connection builder (Daemon1 is served at build, as in
    // `main`), so this test exercises the same setup `start` runs against.
    let conn = crate::dbus::connect().await.expect("the daemon's connection");
    let emitter = zbus::object_server::SignalEmitter::new(&conn, crate::OBJECT_PATH).expect("an emitter");
    let usage = std::sync::Arc::new(Usage::in_home_with_emitter(home.path(), emitter));
    conn.object_server()
        .at(crate::OBJECT_PATH, super::iface::Usage1::new(usage.clone()))
        .await
        .expect("serve Usage1");
    let destination = conn.unique_name().expect("a unique name").to_string();
    let proxy = zbus::Proxy::new(&conn, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Usage1")
        .await
        .expect("the proxy");

    let empty: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    assert_eq!(empty, r#"{"plans":[]}"#);
    let mut changed = proxy.receive_signal("Changed").await.expect("the signal");

    // `Snapshot` reads the clock itself, so the numbers are relative to now.
    let base = time::epoch_secs(SystemTime::now()).expect("a clock after 1970") as u64;
    usage
        .note_statusline_at(&statusline(41, 44, base + 3600, base + 86_400), at(base), Instant::now())
        .await;
    // A number moves: one `Changed`, carrying the whole snapshot.
    usage
        .note_statusline_at(&statusline(42, 44, base + 3600, base + 86_400), at(base), Instant::now())
        .await;
    let signal = next_changed(&mut changed).await.expect("a Changed signal");
    let signal: Value = serde_json::from_str(&signal).expect("snapshot JSON");
    assert_eq!(signal["plans"][0]["id"], "claude");
    assert_eq!(signal["plans"][0]["source"], "statusline");

    let snapshot: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    let snapshot: Value = serde_json::from_str(&snapshot).expect("snapshot JSON");
    assert_eq!(snapshot["plans"][0]["windows"][0]["usedPct"].as_f64(), Some(42.0));
}

async fn next_changed(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<String> {
    use zbus::export::futures_core::Stream;
    let next = std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx));
    let message = tokio::time::timeout(Duration::from_secs(3), next).await.ok()??;
    message.body().deserialize::<String>().ok()
}
