//! The recap against a throwaway home: the registry feed, the approvals feed,
//! the file, each statistic, week boundaries, and an empty history.
//!
//! Every event is synthetic, every file lives in its own 0700 temp directory,
//! and nothing here reads the user's real history or touches their bus (except
//! the one opt-in bus test, on a private `dbus-run-session`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::clock::{self, Range};
use super::history::Event;
use super::{Recap, FILE};
use crate::registry::{Change, PaneRef, Registry, Session, State, Update};

/// A throwaway home, 0700, removed afterwards.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-recap-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a throwaway home");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        Home { path }
    }

    fn file(&self) -> PathBuf {
        self.path.join(".local").join("share").join("coucou").join(FILE)
    }

    fn recap(&self, registry: Arc<Registry>) -> Recap {
        Recap::at(self.file(), registry)
    }

    fn lines(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.file()).unwrap_or_default();
        text.lines().filter(|line| !line.trim().is_empty()).map(|line| serde_json::from_str(line).expect("one JSON object")).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn session(key: &str) -> Session {
    let mut session = Session::new("local", "claude", "claude", key);
    session.cwd = Some("/work/coucou".into());
    session
}

/// Applies one registry update, takes its change, and gives it to the recap at
/// `at`: exactly what the daemon's feed does, with the clock under the test.
fn feed(registry: &Registry, receiver: &mut tokio::sync::broadcast::Receiver<Change>, recap: &Recap, update: Update, at: i64) {
    registry.apply(update);
    let change = receiver.try_recv().expect("a registry change");
    recap.observe_change(change, at);
}

fn stats(recap: &Recap, range: Range, now: i64) -> Value {
    serde_json::from_str(&recap.stats_at(range, now).expect("local time")).expect("a Stats object")
}

fn week(recap: &Recap, offset: u32, now: i64) -> Value {
    serde_json::from_str(&recap.week_at(offset, now).expect("local time")).expect("a Week object")
}

fn keys(value: &Value) -> Vec<&str> {
    value.as_object().map(|object| object.keys().map(String::as_str).collect()).unwrap_or_default()
}

// ── The file, through the registry ───────────────────────────────────────────

#[tokio::test]
async fn a_finished_session_is_one_line_of_counts_and_names() {
    let home = Home::new();
    let registry = Arc::new(Registry::default());
    let recap = home.recap(registry.clone());
    let mut receiver = registry.subscribe();
    let now = clock::now_secs();

    let mut working = session("abc");
    working.state = State::Working;
    feed(&registry, &mut receiver, &recap, Update::Upsert(working.clone()), now - 600);
    feed(
        &registry,
        &mut receiver,
        &recap,
        Update::Edit(working.id.clone(), Box::new(|s| s.state = State::Done)),
        now,
    );

    let lines = home.lines();
    assert_eq!(lines.len(), 1, "one finished session, one line");
    let line = &lines[0];
    assert_eq!(line["kind"], "finish");
    assert_eq!(line["at"], now);
    assert_eq!(line["harness"], "claude");
    assert_eq!(line["machine"], "local");
    assert_eq!(line["project"], "coucou", "the folder's name, never its path");
    assert_eq!(line["durationSecs"], 600);
    // Nothing an agent wrote: the key set is the whole shape.
    let mut names = keys(line);
    names.sort_unstable();
    assert_eq!(names, ["at", "durationSecs", "harness", "kind", "machine", "project"]);

    // A restart reads the same history and answers today's numbers.
    let restarted = home.recap(registry);
    let today = stats(&restarted, Range::Today, now);
    assert_eq!(today["totals"]["sessions"], 1);
    assert_eq!(today["totals"]["workedSeconds"], 600);
    assert_eq!(today["totals"]["hoursWorked"], 0.2);
    assert_eq!(today["byDay"][0]["sessions"], 1);
}

#[tokio::test]
async fn an_error_is_an_error_and_a_rename_does_not_split_a_session() {
    let home = Home::new();
    let registry = Arc::new(Registry::default());
    let recap = home.recap(registry.clone());
    let mut receiver = registry.subscribe();
    let now = clock::now_secs();
    let t0 = now - 2 * 3600;

    // herdr saw the pane before the hook named it.
    let mut provisional = Session::new("local", "claude", "claude", "pane:w4:p1");
    provisional.pane = Some(PaneRef { id: "w4:p1".into(), workspace: "w4".into(), tab: "w4:t1".into() });
    provisional.cwd = Some("/work/coucou".into());
    provisional.state = State::Working;
    feed(&registry, &mut receiver, &recap, Update::Upsert(provisional.clone()), t0);
    feed(
        &registry,
        &mut receiver,
        &recap,
        Update::Edit(provisional.id.clone(), Box::new(|s| s.native_id = Some("n1".into()))),
        t0 + 10,
    );
    let native = "local/claude/n1";
    feed(
        &registry,
        &mut receiver,
        &recap,
        Update::Rename { from: provisional.id.clone(), to: native.into() },
        t0 + 20,
    );
    // Rename emits Removed (consumed by `feed`, kept by the pane rule) and then
    // Changed, which adopts the episode under the native key.
    recap.observe_change(receiver.try_recv().expect("the rename's Changed"), t0 + 20);
    feed(&registry, &mut receiver, &recap, Update::Edit(native.into(), Box::new(|s| s.state = State::Done)), t0 + 600);

    // A second session fails.
    let mut failing = Session::new("local", "codex", "codex", "err");
    failing.harness = "codex".into();
    failing.cwd = Some("/work/side".into());
    failing.state = State::Working;
    feed(&registry, &mut receiver, &recap, Update::Upsert(failing.clone()), t0);
    feed(
        &registry,
        &mut receiver,
        &recap,
        Update::Edit(failing.id.clone(), Box::new(|s| s.state = State::Error)),
        t0 + 120,
    );

    let lines = home.lines();
    assert_eq!(lines.len(), 2, "the rename is one session, not two");
    let finish = lines.iter().find(|line| line["kind"] == "finish").expect("a finish");
    assert_eq!(finish["durationSecs"], 600, "the clock survived the rename");
    assert_eq!(finish["project"], "coucou");
    let error = lines.iter().find(|line| line["kind"] == "error").expect("an error");
    assert_eq!(error["durationSecs"], 120);
    assert_eq!(error["harness"], "codex");
    assert_eq!(error["project"], "side");

    let today = stats(&recap, Range::Today, now - 3600);
    assert_eq!(today["totals"]["sessions"], 1);
    assert_eq!(today["totals"]["errors"], 1);
}

#[tokio::test]
async fn a_stale_session_is_closed_at_its_last_event() {
    let home = Home::new();
    let registry = Arc::new(Registry::default());
    let recap = home.recap(registry.clone());
    let mut receiver = registry.subscribe();
    let now = clock::now_secs();

    let mut working = session("slow");
    working.state = State::Working;
    feed(&registry, &mut receiver, &recap, Update::Upsert(working.clone()), now - 5 * 3600);
    // One more sign of life an hour later, then nothing (the agent crashed).
    feed(
        &registry,
        &mut receiver,
        &recap,
        Update::Edit(working.id.clone(), Box::new(|s| s.state = State::Blocked)),
        now - 4 * 3600,
    );
    assert!(home.lines().is_empty(), "still working, nothing recorded yet");

    let today = stats(&recap, Range::All, now);
    assert_eq!(today["totals"]["sessions"], 1);
    assert_eq!(today["totals"]["workedSeconds"], 3600, "closed at its last event");
}

// ── The approvals feed ────────────────────────────────────────────────────────

#[tokio::test]
async fn approvals_and_questions_are_recorded_without_their_text() {
    let home = Home::new();
    let registry = Arc::new(Registry::default());
    let mut known = session("ask");
    known.project = Some("coucou".into());
    registry.apply(Update::Upsert(known));
    let recap = home.recap(registry);
    let now = clock::now_secs();

    recap.note_requested(
        &json!({ "id": "r-1", "session": "local/claude/ask", "kind": "permission",
                 "tool": "Bash", "command": "cargo test", "cwd": "/work/coucou" }),
        now - 10,
    );
    recap.note_resolved("r-1", "allow", now);
    recap.note_requested(
        &json!({ "id": "r-2", "session": "local/claude/ask", "kind": "permission",
                 "tool": "Bash", "command": "rm -rf build" }),
        now - 10,
    );
    recap.note_resolved("r-2", "terminal", now);
    recap.note_requested(
        &json!({ "id": "r-3", "session": "local/claude/ask", "kind": "question",
                 "questions": [{ "question": "Which branch?" }] }),
        now - 10,
    );
    recap.note_resolved("r-3", "answered", now);
    // A question that went back to the terminal is not an answer.
    recap.note_requested(
        &json!({ "id": "r-4", "session": "local/claude/ask", "kind": "question" }),
        now - 10,
    );
    recap.note_resolved("r-4", "terminal", now);
    // A request nobody announced (the daemon started mid-card) is not invented.
    recap.note_resolved("r-unknown", "deny", now);

    let lines = home.lines();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["kind"], "decision");
    assert_eq!(lines[0]["outcome"], "allow");
    assert_eq!(lines[0]["harness"], "claude");
    assert_eq!(lines[0]["project"], "coucou");
    assert_eq!(lines[1]["outcome"], "terminal");
    assert_eq!(lines[2]["kind"], "question");
    assert_eq!(lines[2]["outcome"], "answered");
    for line in &lines {
        for forbidden in ["command", "tool", "questions", "cwd", "text", "prompt"] {
            assert!(line.get(forbidden).is_none(), "{forbidden} must never be written: {line}");
        }
    }
    let text = std::fs::read_to_string(home.file()).expect("the history file");
    assert!(!text.contains("cargo test") && !text.contains("rm -rf build"), "no command text");

    let today = stats(&recap, Range::Today, now);
    assert_eq!(today["totals"]["approvals"]["allow"], 1);
    assert_eq!(today["totals"]["approvals"]["terminal"], 1);
    assert_eq!(today["totals"]["approvals"]["deny"], 0);
    assert_eq!(today["totals"]["questions"], 1);
    assert_eq!(today["totals"]["sessions"], 0);
}

// ── The numbers ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn each_statistic_comes_from_the_events_in_its_range() {
    let home = Home::new();
    let registry = Arc::new(Registry::default());
    let recap = home.recap(registry);
    let now = clock::now_secs();
    let today = clock::window(Range::Today, now).expect("today").from;
    let old = now - 40 * 86_400;

    recap.record(Event::finish(today + 3_600, "claude", "local", "coucou", 3_600));
    recap.record(Event::finish(today + 7_200, "codex", "local", "coucou", 1_800));
    recap.record(Event::error(today + 7_200, "claude", "local", "other", 600));
    recap.record(Event::decision(today + 7_200, "allow", "claude", "local", "coucou"));
    recap.record(Event::decision(today + 7_300, "deny", "claude", "local", "coucou"));
    recap.record(Event::decision(today + 7_400, "rule", "claude", "local", "coucou"));
    recap.record(Event::decision(today + 7_500, "terminal", "claude", "local", "coucou"));
    recap.record(Event::question(today + 7_600, "claude", "local", "coucou"));
    recap.record(Event::finish(old, "claude", "local", "coucou", 60));

    let day = stats(&recap, Range::Today, now);
    assert_eq!(day["totals"]["sessions"], 2);
    assert_eq!(day["totals"]["errors"], 1);
    assert_eq!(day["totals"]["workedSeconds"], 6_000);
    assert_eq!(day["totals"]["hoursWorked"], 1.7);
    assert_eq!(day["totals"]["questions"], 1);
    assert_eq!(day["totals"]["approvals"]["allow"], 1);
    assert_eq!(day["totals"]["approvals"]["deny"], 1);
    assert_eq!(day["totals"]["approvals"]["rule"], 1);
    assert_eq!(day["totals"]["approvals"]["terminal"], 1);
    assert_eq!(day["byHarness"][0]["harness"], "claude");
    assert_eq!(day["byHarness"][0]["sessions"], 1);
    assert_eq!(day["byHarness"][0]["errors"], 1);
    assert_eq!(day["byMachine"][0]["machine"], "local");
    assert_eq!(day["byMachine"][0]["label"], "local", "no machine label known");
    assert_eq!(day["byProject"][0]["project"], "coucou");
    assert_eq!(day["byProject"][0]["sessions"], 2);
    assert_eq!(day["byDay"].as_array().unwrap().len(), 1, "today is one bar");
    assert_eq!(day["byDay"][0]["sessions"], 2);
    assert_eq!(day["byDay"][0]["errors"], 1);
    assert_eq!(day["busiestHour"], clock::local_hour(today + 7_200).expect("an hour"));
    let longest = &day["longestSession"];
    assert_eq!(longest["seconds"], 3_600);
    assert_eq!(longest["harness"], "claude");

    // The 40-day-old session is in "all" and in no shorter range.
    assert_eq!(stats(&recap, Range::All, now)["totals"]["sessions"], 3);
    assert_eq!(stats(&recap, Range::Week, now)["totals"]["sessions"], 2);
    assert_eq!(stats(&recap, Range::Month, now)["totals"]["sessions"], 2);
    let all = stats(&recap, Range::All, now);
    let days = all["byDay"].as_array().unwrap();
    assert_eq!(days.first().unwrap()["date"], clock::date_key(clock::local(old).unwrap()));
    assert_eq!(days.last().unwrap()["date"], clock::date_key(clock::local(now).unwrap()));
}

#[tokio::test]
async fn an_empty_history_is_zeros_without_inventing_a_plan() {
    let home = Home::new();
    let recap = home.recap(Arc::new(Registry::default()));
    let now = clock::now_secs();

    let today = stats(&recap, Range::Today, now);
    assert_eq!(today["totals"]["sessions"], 0);
    assert_eq!(today["totals"]["errors"], 0);
    assert_eq!(today["totals"]["workedSeconds"], 0);
    assert_eq!(today["totals"]["hoursWorked"], 0.0);
    assert_eq!(today["totals"]["approvals"]["allow"], 0);
    assert!(today["byHarness"].as_array().unwrap().is_empty());
    assert!(today["busiestHour"].is_null());
    assert!(today["longestSession"].is_null());
    assert_eq!(today["byDay"].as_array().unwrap().len(), 1, "one empty bar for today");

    let week = week(&recap, 0, now);
    assert_eq!(week["facts"], json!(["No activity this week."]));
    assert_eq!(week["stats"]["totals"]["sessions"], 0);
    assert!(home.lines().is_empty());
}

// ── Weeks and the facts ──────────────────────────────────────────────────────

#[tokio::test]
async fn weeks_start_on_monday_in_local_time_and_carry_plain_facts() {
    let home = Home::new();
    let recap = home.recap(Arc::new(Registry::default()));
    // 2026-12-04 is a Friday; that week is Monday 30 November to Sunday 6 December.
    let now = clock::local_epoch(2026, 12, 4, 15, 0).expect("a local afternoon");
    let at = |y, m, d, h, min| clock::local_epoch(y, m, d, h, min).expect("a local instant");

    recap.record(Event::finish(at(2026, 11, 30, 0, 0), "claude", "local", "coucou", 3_600));
    recap.record(Event::decision(at(2026, 12, 1, 9, 0), "allow", "claude", "local", "coucou"));
    recap.record(Event::finish(at(2026, 12, 6, 23, 0), "claude", "local", "coucou", 1_800));
    // The boundaries: the next Monday is a new week, the previous Sunday an old one.
    recap.record(Event::finish(at(2026, 12, 7, 0, 5), "claude", "local", "coucou", 60));
    recap.record(Event::finish(at(2026, 11, 29, 23, 55), "claude", "local", "coucou", 60));

    let current = week(&recap, 0, now);
    assert_eq!(current["weekStart"], "2026-11-30");
    assert_eq!(current["weekEnd"], "2026-12-06");
    assert_eq!(current["offset"], 0);
    assert_eq!(current["stats"]["totals"]["sessions"], 2);
    assert_eq!(current["stats"]["totals"]["workedSeconds"], 5_400);
    assert_eq!(current["stats"]["totals"]["approvals"]["allow"], 1);
    assert_eq!(
        current["facts"],
        json!([
            "Most of the work was on local",
            "1 approval, all allowed",
            "2 sessions, 1 h 30 min with agents",
        ])
    );

    // One week earlier: only the Sunday before the boundary.
    let last = week(&recap, 1, now);
    assert_eq!(last["weekStart"], "2026-11-23");
    assert_eq!(last["stats"]["totals"]["sessions"], 1);
    // Two weeks earlier: nothing at all.
    let blank = week(&recap, 2, now);
    assert_eq!(blank["facts"], json!(["No activity this week."]));
    assert_eq!(blank["stats"]["totals"]["sessions"], 0);
}

// ── The bus surface ──────────────────────────────────────────────────────────

/// A stand-in for the approvals interface: the same two signals, no queue.
struct FakeApprovals;

#[zbus::interface(name = "org.coucou.Approvals1")]
impl FakeApprovals {
    #[zbus(signal)]
    async fn requested(emitter: &zbus::object_server::SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn resolved(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        request: &str,
        outcome: &str,
        by: &str,
    ) -> zbus::Result<()>;
}

/// The approvals observer hears the daemon's own signals, on a real bus.
///
/// Opt-in exactly as the other packages' bus tests: `COUCOUD_TEST_BUS=1` under
/// `dbus-run-session`. The default suite (README rule 4) never touches the
/// user's session bus.
#[tokio::test]
async fn the_daemons_own_approval_signals_are_recorded() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let conn = crate::dbus::connect().await.expect("the daemon's connection");
    let emitter = zbus::object_server::SignalEmitter::new(&conn, crate::OBJECT_PATH).expect("an emitter");
    conn.object_server()
        .at(crate::OBJECT_PATH, FakeApprovals)
        .await
        .expect("serve the stand-in approvals interface");
    let home = Home::new();
    let recap = Arc::new(home.recap(Arc::new(Registry::default())));
    super::spawn_approvals(conn.clone(), recap.clone());
    // The observer adds its match rules asynchronously.
    tokio::time::sleep(Duration::from_millis(150)).await;

    let request = json!({
        "id": "r-1", "session": "local/claude/s1", "kind": "permission",
        "tool": "Bash", "command": "cargo test", "cwd": "/work/coucou"
    });
    FakeApprovals::requested(&emitter, &request.to_string()).await.expect("Requested");
    // `Requested` and `Resolved` arrive on two match-rule streams, whose order
    // is not guaranteed; the daemon always has a moment between them.
    tokio::time::sleep(Duration::from_millis(100)).await;
    FakeApprovals::resolved(&emitter, "r-1", "allow", "widget").await.expect("Resolved");

    let mut seen = false;
    for _ in 0..60 {
        let today = stats(&recap, Range::Today, clock::now_secs());
        if today["totals"]["approvals"]["allow"] == 1 {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(seen, "the Resolved signal was not recorded:\n{}", home.lines().iter().map(|line| line.to_string()).collect::<Vec<_>>().join("\n"));
    let line = home.lines().into_iter().next().expect("one decision");
    assert_eq!(line["kind"], "decision");
    assert_eq!(line["outcome"], "allow");
    assert_eq!(line["harness"], "claude");
    assert_eq!(line["machine"], "local");
    assert!(line.get("command").is_none());
}
