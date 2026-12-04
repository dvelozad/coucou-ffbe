//! Tests that speak to the daemon the way `coucou-hook` does: one JSON line to a
//! Unix socket in a throwaway runtime directory, and the daemon's one line back.
//!
//! The last test runs the real relay binary (`windows/hook`) against the server,
//! which is what keeps our half of the protocol honest: if upstream changes the
//! wire format, that test fails rather than a live session.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

use super::queue::{Event, Timings};
use super::{relay, Approvals};
use crate::registry::{BlockedOn, Registry, Session, State, Update};

/// A directory of our own, 0700, removed afterwards: the relay socket path rules
/// (`$XDG_RUNTIME_DIR` must be private) and the tests both need one.
pub(crate) struct TestDir {
    path: PathBuf,
}

impl TestDir {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-approvals-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("test dir");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod 0700");
        TestDir { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn sock(&self) -> PathBuf {
        self.path.join("coucou.sock")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Harness {
    dir: TestDir,
    app: Arc<Approvals>,
    registry: Arc<Registry>,
}

fn timings() -> Timings {
    Timings {
        ack: Duration::from_millis(120),
        decision: Duration::from_millis(400),
        heartbeat: Duration::from_secs(3),
        click: Duration::from_millis(40),
    }
}

async fn harness() -> Harness {
    harness_with(timings()).await
}

async fn harness_with(timings: Timings) -> Harness {
    let dir = TestDir::new();
    let registry = Arc::new(Registry::default());
    let app = Arc::new(Approvals::new(registry.clone(), timings));
    let listener = relay::bind(&dir.sock()).expect("bind the relay socket");
    let serving = app.clone();
    tokio::spawn(async move { relay::serve(serving, listener).await });
    super::spawn_sweeper(app.clone());
    Harness { dir, app, registry }
}

fn permission(session: &str) -> Value {
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": session,
        "tool_name": "Bash",
        "tool_input": { "command": "cargo test -p core" },
        "cwd": "/work/project",
    })
}

fn bash(session: &str, command: &str) -> Value {
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": session,
        "tool_name": "Bash",
        "tool_input": { "command": command },
        "cwd": "/work/project",
    })
}

fn plan_request(session: &str) -> Value {
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": session,
        "tool_name": "ExitPlanMode",
        "tool_input": { "plan": "# Plan\n\n1. do it" },
        "cwd": "/work/project",
    })
}

fn question(session: &str) -> Value {
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": session,
        "tool_name": "AskUserQuestion",
        "tool_input": { "questions": [
            { "question": "Which branch?", "multiSelect": false,
              "options": [{ "label": "kde" }, { "label": "main" }] }
        ] },
        "cwd": "/work/project",
    })
}

async fn connect(h: &Harness) -> UnixStream {
    UnixStream::connect(h.dir.sock()).await.expect("connect to the relay socket")
}

async fn send(stream: &mut UnixStream, payload: &Value) {
    let line = format!("{}\n", payload);
    stream.write_all(line.as_bytes()).await.expect("write");
}

/// Everything the server said, once it closed; None if it was still open after
/// `within`.
async fn closed_within(stream: &mut UnixStream, within: Duration) -> Option<String> {
    let mut out = Vec::new();
    match tokio::time::timeout(within, stream.read_to_end(&mut out)).await {
        Ok(_) => Some(String::from_utf8_lossy(&out).to_string()),
        Err(_) => None,
    }
}

async fn until(mut ok: impl FnMut() -> bool) -> bool {
    for _ in 0..400 {
        if ok() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    false
}

async fn wait_request(app: &Approvals) -> Value {
    let mut found: Option<Value> = None;
    let ok = until(|| {
        found = app.signals().into_iter().find_map(|s| match s.event {
            Event::Requested(v) => Some(v),
            _ => None,
        });
        found.is_some()
    })
    .await;
    assert!(ok, "the daemon never emitted Requested");
    found.expect("a request")
}

/// The id of a Requested the test has not seen yet (signals accumulate).
async fn wait_request_id(app: &Approvals, exclude: &[String]) -> String {
    let mut found: Option<String> = None;
    let ok = until(|| {
        found = app
            .signals()
            .into_iter()
            .filter_map(|s| match s.event {
                Event::Requested(v) => v["id"].as_str().map(str::to_string),
                _ => None,
            })
            .find(|id| !exclude.contains(id));
        found.is_some()
    })
    .await;
    assert!(ok, "the daemon never emitted another Requested");
    found.expect("an id")
}

async fn wait_resolved(app: &Approvals, id: &str) -> (String, String) {
    let mut found = None;
    let ok = until(|| {
        found = app.signals().into_iter().find_map(|s| match s.event {
            Event::Resolved { id: rid, outcome, by } if rid == id => Some((outcome.as_str().to_string(), by)),
            _ => None,
        });
        found.is_some()
    })
    .await;
    assert!(ok, "the daemon never emitted Resolved for {id}");
    found.expect("a resolution")
}

fn all_resolutions(app: &Approvals) -> usize {
    app.signals()
        .into_iter()
        .filter(|s| matches!(s.event, Event::Resolved { .. }))
        .count()
}

// ── The relay, end to end over the socket ────────────────────────────────────

#[tokio::test]
async fn allow_reaches_the_relay_as_one_word() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-allow")).await;

    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().expect("an id").to_string();
    assert_eq!(request["kind"], "permission");
    assert_eq!(request["command"], "cargo test -p core");
    assert_eq!(request["session"], "local/claude/s-allow");
    assert_eq!(request["canHandBack"], true);

    // The 600 ms rule is compressed by the test timings, but still enforced.
    assert!(h.app.decide(&token, &id, "allow").await.is_none(), "not shown yet");
    assert!(h.app.shown(&token, &id).await);
    assert!(h.app.decide(&token, &id, "allow").await.is_none(), "too soon after Shown");
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &id, "allow").await.is_some());

    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));
    assert_eq!(wait_resolved(&h.app, &id).await, ("allow".to_string(), "widget".to_string()));
    assert_eq!(all_resolutions(&h.app), 1, "Resolved exactly once");
    assert!(h.registry.get("local/claude/s-allow").is_some_and(|s| s.state == State::Working));
    assert_eq!(h.registry.snapshot()["pending"], json!([]));
}

#[tokio::test]
async fn deny_reaches_the_relay_as_one_word() {
    let h = harness().await;
    let token = h.app.register("island").await;
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-deny")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();

    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &id, "deny").await.is_some());
    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some("deny\n"));
    assert_eq!(wait_resolved(&h.app, &id).await, ("deny".to_string(), "island".to_string()));
}

#[tokio::test]
async fn no_presenter_closes_the_connection_at_once() {
    // A long ack window proves the daemon did not wait for it.
    let h = harness_with(Timings { ack: Duration::from_secs(5), ..timings() }).await;
    let mut client = connect(&h).await;
    let started = Instant::now();
    send(&mut client, &permission("s-nobody")).await;
    let closed = closed_within(&mut client, Duration::from_secs(2)).await;
    assert_eq!(closed.as_deref(), Some(""), "silence: the terminal asks");
    assert!(started.elapsed() < Duration::from_secs(1), "took {:?}", started.elapsed());

    let id = wait_request(&h.app).await["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(wait_resolved(&h.app, &id).await, ("terminal".to_string(), String::new()));
    // The session is blocked on its own terminal, not on a card.
    let session = h.registry.get("local/claude/s-nobody").expect("the session exists");
    assert_eq!(session.state, State::Blocked);
    assert_eq!(session.blocked_on, Some(BlockedOn::Terminal));
}

#[tokio::test]
async fn a_presenter_that_never_shows_the_card_hands_it_back() {
    let h = harness().await;
    let _token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    let started = Instant::now();
    send(&mut client, &permission("s-late")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();

    let closed = closed_within(&mut client, Duration::from_secs(2)).await;
    assert_eq!(closed.as_deref(), Some(""));
    // At the 800 ms budget, not at the next sweep: a slow sweep would show up
    // here as two or three ticks of lateness.
    assert!(started.elapsed() >= timings().ack, "closed before the window: {:?}", started.elapsed());
    assert!(
        started.elapsed() < timings().ack + Duration::from_millis(200),
        "closed late: {:?}",
        started.elapsed()
    );
    assert_eq!(wait_resolved(&h.app, &id).await, ("terminal".to_string(), String::new()));
}

#[tokio::test]
async fn a_shown_card_expires_and_the_terminal_takes_over() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-expire")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);

    assert_eq!(closed_within(&mut client, Duration::from_secs(3)).await.as_deref(), Some(""));
    assert_eq!(wait_resolved(&h.app, &id).await, ("expired".to_string(), String::new()));
    assert_eq!(
        h.registry.get("local/claude/s-expire").map(|s| s.blocked_on),
        Some(Some(BlockedOn::Terminal))
    );
}

#[tokio::test]
async fn the_relay_hanging_up_clears_the_card() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-gone")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    // Claude Code ends the relay when its own prompt is answered (spike 4 §3).
    drop(client);

    assert_eq!(wait_resolved(&h.app, &id).await, ("gone".to_string(), "terminal".to_string()));
    // A second resolution never happens.
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-gone-2")).await;
    assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());
    assert_eq!(all_resolutions(&h.app), 2, "one per request, never two for s-gone");
}

#[tokio::test]
async fn a_question_is_answered_with_json() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &question("s-ask")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(request["kind"], "question");
    assert_eq!(request["questions"][0]["question"], "Which branch?");
    assert!(request.get("command").map_or(true, Value::is_null));

    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    // A question cannot be "allowed": it has to be answered.
    assert!(h.app.decide(&token, &id, "allow").await.is_none());
    assert!(h.app.answer(&token, &id, &json!({ "Which branch?": "kde" })).await.is_some());

    let line = closed_within(&mut client, Duration::from_secs(2)).await.expect("the answer");
    let parsed: Value = serde_json::from_str(line.trim_end()).expect("one JSON line");
    assert_eq!(parsed["answers"]["Which branch?"], "kde");
    assert_eq!(wait_resolved(&h.app, &id).await, ("answered".to_string(), "widget".to_string()));
}

#[tokio::test]
async fn hand_back_asks_in_the_agents_own_terminal() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &permission("s-back")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    assert!(h.app.hand_back(&token, &id).await);
    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some(""));
    assert_eq!(wait_resolved(&h.app, &id).await, ("terminal".to_string(), "widget".to_string()));
}

// ── Always allow (CONTRACT.md 1.6) ───────────────────────────────────────────

#[tokio::test]
async fn decide_always_records_a_rule_and_the_next_request_needs_no_presenter() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut first = connect(&h).await;
    send(&mut first, &permission("s-always")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;

    let outcome = h.app.decide_always(&token, &id).await;
    assert!(outcome.allowed, "the click allows this request: {}", outcome.why);
    assert_eq!(outcome.why, "rule made");
    let rule = outcome.rule.clone().expect("a rule");
    assert_eq!(rule.tool, "Bash");
    assert_eq!(rule.r#match, "cargo test", "the first two words");
    assert_eq!(rule.harness, "claude");
    assert_eq!(rule.cwd, "/work/project");
    assert!(rule.id.starts_with("rule-"));
    assert_eq!(closed_within(&mut first, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));
    assert_eq!(wait_resolved(&h.app, &id).await, ("allow".to_string(), "widget".to_string()));

    // The list is the contract's JSON array, with the rule's own fields.
    let listed: Value = serde_json::from_str(&h.app.rules_json()).expect("a JSON list");
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["id"], rule.id);
    assert_eq!(listed[0]["match"], "cargo test");
    assert!(listed[0]["createdAt"].is_string());

    // No presenter is alive now, and the same command comes again: the rule
    // answers, at once, without a card.
    h.app.unregister(&token).await;
    let mut second = connect(&h).await;
    let started = Instant::now();
    send(&mut second, &permission("s-always")).await;
    assert_eq!(closed_within(&mut second, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));
    assert!(
        started.elapsed() < timings().ack,
        "a rule must not wait for a card: {:?}",
        started.elapsed()
    );
    let second_id = wait_request_id(&h.app, std::slice::from_ref(&id)).await;
    assert_eq!(wait_resolved(&h.app, &second_id).await, ("rule".to_string(), rule.id.clone()));
    assert_eq!(
        h.registry.get("local/claude/s-always").map(|s| (s.state, s.blocked_on)),
        Some((State::Working, None))
    );
    assert_eq!(h.registry.snapshot()["pending"], json!([]));

    // Removing the rule is visible, and removing it twice is not a success.
    assert!(h.app.remove_rule(&rule.id));
    assert_eq!(h.app.rules_json(), "[]");
    assert!(!h.app.remove_rule(&rule.id));

    // With the rule gone the same request goes back to the terminal.
    let mut third = connect(&h).await;
    send(&mut third, &permission("s-always")).await;
    assert_eq!(closed_within(&mut third, Duration::from_secs(2)).await.as_deref(), Some(""));
    let third_id = wait_request_id(&h.app, &[id.clone(), second_id.clone()]).await;
    assert_eq!(wait_resolved(&h.app, &third_id).await, ("terminal".to_string(), String::new()));
}

#[tokio::test]
async fn decide_always_allows_but_makes_no_rule_for_a_refused_command() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &bash("s-rm", "rm -rf build/tmp")).await;
    let id = wait_request(&h.app).await["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;

    let outcome = h.app.decide_always(&token, &id).await;
    assert!(outcome.allowed, "this one is allowed by the click");
    assert!(outcome.rule.is_none(), "but it must not become a rule");
    assert!(outcome.why.contains("removes files"), "{}", outcome.why);
    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));

    // The next identical request is not answered by any rule.
    h.app.unregister(&token).await;
    let mut second = connect(&h).await;
    send(&mut second, &bash("s-rm", "rm -rf build/tmp")).await;
    assert_eq!(closed_within(&mut second, Duration::from_secs(2)).await.as_deref(), Some(""));
    let second_id = wait_request_id(&h.app, std::slice::from_ref(&id)).await;
    assert_eq!(wait_resolved(&h.app, &second_id).await, ("terminal".to_string(), String::new()));
    assert_eq!(h.app.rules_json(), "[]");
}

// ── Typed answers and plans (CONTRACT.md 1.6) ────────────────────────────────

#[tokio::test]
async fn a_typed_answer_reaches_the_relay_as_the_answers_map() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &question("s-typed")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(request["kind"], "question");

    assert!(h.app.answer_text(&token, &id, "anything").await.is_none(), "not shown yet");
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    // Control characters are removed (and separate words), the text verbatim.
    assert!(h.app.answer_text(&token, &id, "  kde\nworktree  ").await.is_some());

    let line = closed_within(&mut client, Duration::from_secs(2)).await.expect("the answer");
    let parsed: Value = serde_json::from_str(line.trim_end()).expect("one JSON line");
    assert_eq!(parsed["answers"]["Which branch?"], "kde worktree");
    assert_eq!(wait_resolved(&h.app, &id).await, ("answered".to_string(), "widget".to_string()));
}

#[tokio::test]
async fn a_plan_request_carries_the_plan_and_is_decided_like_a_permission() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut client = connect(&h).await;
    send(&mut client, &plan_request("s-plan")).await;
    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(request["kind"], "plan");
    assert_eq!(request["tool"], "ExitPlanMode");
    assert_eq!(request["plan"], "# Plan\n\n1. do it");
    assert!(request.get("questions").map_or(true, Value::is_null));

    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &id, "allow").await.is_some());
    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));
    assert_eq!(wait_resolved(&h.app, &id).await, ("allow".to_string(), "widget".to_string()));

    // A plan is approved one request at a time: "always" allows it and records
    // nothing (there is no command to match).
    let mut second = connect(&h).await;
    send(&mut second, &plan_request("s-plan")).await;
    let second_id = wait_request_id(&h.app, std::slice::from_ref(&id)).await;
    assert!(h.app.shown(&token, &second_id).await);
    tokio::time::sleep(timings().click).await;
    let outcome = h.app.decide_always(&token, &second_id).await;
    assert!(outcome.allowed);
    assert!(outcome.rule.is_none());
    assert!(outcome.why.contains("plan"), "{}", outcome.why);
    assert_eq!(closed_within(&mut second, Duration::from_secs(2)).await.as_deref(), Some("allow\n"));
    assert_eq!(h.app.rules_json(), "[]");
}

// ── Events, sessions and privacy ─────────────────────────────────────────────

#[tokio::test]
async fn a_tool_event_updates_the_session_and_gets_no_reply() {
    let h = harness().await;
    let mut client = connect(&h).await;
    send(
        &mut client,
        &json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s-tool",
            "coucou_agent": "fcc-claude",
            "tool_name": "Edit",
            "tool_input": { "file_path": "src/main.rs", "old_string": "secret", "new_string": "other" },
            "cwd": "/work/project",
            "herdr_pane": "w4:pB",
        }),
    )
    .await;
    assert_eq!(closed_within(&mut client, Duration::from_secs(2)).await.as_deref(), Some(""));

    let session = h.registry.get("local/fcc-claude/s-tool").expect("a session from the agent tag");
    assert_eq!(session.harness, "fcc-claude");
    assert_eq!(session.kind, "claude");
    assert_eq!(session.state, State::Working);
    assert_eq!(session.cwd.as_deref(), Some("/work/project"));
    assert_eq!(session.pane.as_ref().map(|p| p.id.as_str()), Some("w4:pB"));
    assert!(session.sources.contains(&"hook".to_string()));
    assert_eq!(session.steps.len(), 1);
    assert_eq!(session.steps[0].text, "Edit src/main.rs");
    // The file's body is nowhere near the registry.
    let json = serde_json::to_string(&session).expect("json");
    assert!(!json.contains("secret") && !json.contains("other"));
}

#[tokio::test]
async fn stop_done_and_stop_failure_error() {
    let h = harness().await;
    for (event, expected) in [("Stop", State::Done), ("StopFailure", State::Error)] {
        let mut client = connect(&h).await;
        send(&mut client, &json!({ "hook_event_name": event, "session_id": "s-state" })).await;
        assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());
        let session = h.registry.get("local/claude/s-state").expect("a session");
        assert_eq!(session.state, expected, "{event}");
        if expected == State::Done {
            assert!(!session.seen, "a finished session is unseen until looked at");
        }
    }
}

#[tokio::test]
async fn session_end_removes_unless_herdr_still_holds_the_pane() {
    let h = harness().await;
    let mut client = connect(&h).await;
    send(&mut client, &json!({ "hook_event_name": "SessionStart", "session_id": "s-end" })).await;
    assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());
    let mut client = connect(&h).await;
    send(&mut client, &json!({ "hook_event_name": "SessionEnd", "session_id": "s-end" })).await;
    assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());
    assert!(h.registry.get("local/claude/s-end").is_none(), "gone when only the hook knew it");

    // The same session, seen by herdr too: it stays, marked gone.
    let mut held = Session::new("local", "claude", "claude", "s-held");
    held.add_source("hook");
    held.add_source("herdr");
    h.registry.apply(Update::Upsert(held));
    let mut client = connect(&h).await;
    send(&mut client, &json!({ "hook_event_name": "SessionEnd", "session_id": "s-held" })).await;
    assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());
    assert_eq!(h.registry.get("local/claude/s-held").map(|s| s.state), Some(State::Gone));
}

#[tokio::test]
async fn a_hook_adopts_the_session_herdr_saw_first_in_its_pane() {
    let h = harness().await;
    // herdr saw the agent before any hook named it.
    let mut provisional = Session::new("local", "claude", "claude", "pane:w9:p1");
    provisional.pane = Some(crate::registry::PaneRef { id: "w9:p1".into(), workspace: "w9".into(), tab: "w9:t1".into() });
    provisional.title = Some("Scratch".into());
    provisional.add_source("herdr");
    h.registry.apply(Update::Upsert(provisional));

    let mut client = connect(&h).await;
    send(&mut client, &json!({ "hook_event_name": "SessionStart", "session_id": "native-1", "herdr_pane": "w9:p1" })).await;
    assert!(closed_within(&mut client, Duration::from_secs(2)).await.is_some());

    assert!(h.registry.get("local/claude/pane:w9:p1").is_none(), "no second session for the same agent");
    let one = h.registry.get("local/claude/native-1").expect("the adopted session");
    assert_eq!(one.native_id.as_deref(), Some("native-1"));
    assert_eq!(one.title.as_deref(), Some("Scratch"), "herdr's details survive");
    assert_eq!(one.pane.as_ref().map(|p| p.tab.as_str()), Some("w9:t1"));
    assert!(one.sources.iter().any(|s| s == "herdr") && one.sources.iter().any(|s| s == "hook"));
}

#[tokio::test]
async fn antigravitys_pre_tool_use_is_answered_ask_at_once() {
    let h = harness().await;
    let mut client = connect(&h).await;
    send(
        &mut client,
        &json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s-agy",
            "coucou_agent": "antigravity",
            "coucou_kind": "agy_pre_tool",
            "tool_name": "run_command",
            "tool_input": { "command": "npm install" },
        }),
    )
    .await;
    let line = closed_within(&mut client, Duration::from_secs(2)).await;
    assert_eq!(line.as_deref(), Some("ask\n"), "its own prompt decides, and not 3 s later");
    let session = h.registry.get("local/antigravity/s-agy").expect("a session");
    assert_eq!(session.kind, "agy");
}

#[tokio::test]
async fn two_cards_in_one_session_keep_it_blocked_until_both_end() {
    let h = harness().await;
    let token = h.app.register("widget").await;
    let mut first = connect(&h).await;
    send(&mut first, &permission("s-two-cards")).await;
    let a = wait_request(&h.app).await["id"].as_str().unwrap_or_default().to_string();
    let mut second = connect(&h).await;
    send(&mut second, &question("s-two-cards")).await;
    let second_id = {
        let mut found = None;
        let ok = until(|| {
            found = h
                .app
                .signals()
                .into_iter()
                .filter_map(|s| match s.event {
                    Event::Requested(v) => Some(v["id"].as_str().unwrap_or_default().to_string()),
                    _ => None,
                })
                .find(|id| id != &a);
            found.is_some()
        })
        .await;
        assert!(ok, "the second card");
        found.expect("an id")
    };
    assert!(h.app.shown(&token, &a).await);
    assert!(h.app.shown(&token, &second_id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &a, "allow").await.is_some());
    assert_eq!(
        h.registry.get("local/claude/s-two-cards").map(|s| (s.state, s.blocked_on)),
        Some((State::Blocked, Some(BlockedOn::Question))),
        "the second card still blocks the session"
    );
    assert!(h.app.hand_back(&token, &second_id).await);
    assert_eq!(
        h.registry.get("local/claude/s-two-cards").map(|s| s.blocked_on),
        Some(Some(BlockedOn::Terminal))
    );
}

// ── The real relay binary ────────────────────────────────────────────────────

fn hook_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("COUCOU_HOOK_BIN") {
        let path = PathBuf::from(path);
        assert!(path.is_file(), "COUCOU_HOOK_BIN={} is not a file", path.display());
        return path;
    }
    if let Some(path) = built_hook() {
        return path;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    for path in [
        home.join(".local/bin/coucou-hook"),
        home.join(".local/share/coucou/bin/coucou-hook"),
    ] {
        if path.is_file() {
            return path;
        }
    }
    panic!(
        "no coucou-hook binary: set COUCOU_HOOK_BIN, or build it with \
         `CARGO_TARGET_DIR=/tmp/coucou-hook cargo build --release --locked -p coucou-hook` \
         in windows/"
    );
}

/// Builds `windows/hook` once per test process, outside the checkout, so the
/// end-to-end test never depends on an installed binary being up to date.
fn built_hook() -> Option<PathBuf> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let windows = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../windows");
            if !windows.join("hook/Cargo.toml").is_file() {
                return None;
            }
            let target = std::env::temp_dir().join("coucou-hook-test-target");
            let output = std::process::Command::new("cargo")
                .args(["build", "--release", "--locked", "--offline", "-p", "coucou-hook"])
                .current_dir(&windows)
                .env("CARGO_TARGET_DIR", &target)
                .output()
                .ok()?;
            if !output.status.success() {
                eprintln!("approvals: building coucou-hook failed:\n{}", String::from_utf8_lossy(&output.stderr));
                return None;
            }
            let bin = target.join("release/coucou-hook");
            bin.is_file().then_some(bin)
        })
        .clone()
}

struct HookRun {
    child: tokio::process::Child,
}

/// Runs the relay the way an agent does: the hook JSON on stdin, its answer on
/// stdout. The environment is throwaway and says nothing about the user.
async fn run_hook(h: &Harness, payload: &Value, hook: &Path) -> HookRun {
    let mut child = tokio::process::Command::new(hook)
        .env("XDG_RUNTIME_DIR", h.dir.path())
        .env("HOME", h.dir.path())
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("HERDR_PANE_ID")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("run coucou-hook");
    let mut stdin = child.stdin.take().expect("stdin");
    let line = format!("{payload}\n");
    stdin.write_all(line.as_bytes()).await.expect("the relay's stdin");
    drop(stdin);
    HookRun { child }
}

impl HookRun {
    async fn output(self) -> std::process::Output {
        tokio::time::timeout(Duration::from_secs(20), self.child.wait_with_output())
            .await
            .expect("the relay finished within its own budget")
            .expect("the relay exited")
    }
}

/// The end-to-end tests are about the wire protocol, not the 800 ms promise
/// (which the socket tests cover): give a process start all the time it needs.
fn e2e_timings() -> Timings {
    Timings { ack: Duration::from_secs(2), decision: Duration::from_secs(30), ..timings() }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_relay_prints_the_decision_the_daemon_gave_it() {
    // Resolve (or build) the binary before the clock starts: a cold build takes
    // seconds and has nothing to do with how the daemon treats an agent.
    let hook = hook_binary();
    let h = harness_with(e2e_timings()).await;
    let token = h.app.register("widget").await;
    let run = run_hook(&h, &permission("e2e-allow"), &hook).await;

    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(request["session"], "local/claude/e2e-allow");
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &id, "allow").await.is_some());

    let output = run.output().await;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let printed: Value = serde_json::from_str(stdout.trim()).expect("the relay's JSON");
    assert_eq!(printed["hookSpecificOutput"]["decision"]["behavior"], "allow", "{stdout}");
    assert!(output.status.success());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_relay_prints_a_denial() {
    let hook = hook_binary();
    let h = harness_with(e2e_timings()).await;
    let token = h.app.register("widget").await;
    let run = run_hook(&h, &permission("e2e-deny"), &hook).await;

    let request = wait_request(&h.app).await;
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.decide(&token, &id, "deny").await.is_some());

    let output = run.output().await;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let printed: Value = serde_json::from_str(stdout.trim()).expect("the relay's JSON");
    assert_eq!(printed["hookSpecificOutput"]["decision"]["behavior"], "deny", "{stdout}");
    assert!(printed["hookSpecificOutput"]["decision"]["message"].as_str().unwrap_or_default().contains("Coucou"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_relay_turns_an_answered_question_into_the_input_claude_code_reads() {
    let hook = hook_binary();
    let h = harness_with(e2e_timings()).await;
    let token = h.app.register("widget").await;
    let run = run_hook(&h, &question("e2e-question"), &hook).await;

    let request = wait_request(&h.app).await;
    assert_eq!(request["kind"], "question");
    let id = request["id"].as_str().unwrap_or_default().to_string();
    assert!(h.app.shown(&token, &id).await);
    tokio::time::sleep(timings().click).await;
    assert!(h.app.answer(&token, &id, &json!({ "Which branch?": "kde" })).await.is_some());

    let output = run.output().await;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let printed: Value = serde_json::from_str(stdout.trim()).expect("the relay's JSON");
    let decision = &printed["hookSpecificOutput"]["decision"];
    assert_eq!(decision["behavior"], "allow", "{stdout}");
    assert_eq!(decision["updatedInput"]["answers"]["Which branch?"], "kde", "{stdout}");
    // The relay echoes the whole question it was asked, not just the answer.
    assert_eq!(decision["updatedInput"]["questions"][0]["question"], "Which branch?");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_presenter_the_real_relay_asks_in_the_terminal() {
    let hook = hook_binary();
    let h = harness_with(e2e_timings()).await;
    let started = Instant::now();
    let run = run_hook(&h, &permission("e2e-nobody"), &hook).await;

    let output = run.output().await;
    // Silence: the relay writes nothing and Claude Code shows its own prompt.
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "");
    assert!(output.status.success());
    assert!(started.elapsed() < Duration::from_secs(5), "the agent was not held: {:?}", started.elapsed());
    let id = wait_request(&h.app).await["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(wait_resolved(&h.app, &id).await, ("terminal".to_string(), String::new()));
}
