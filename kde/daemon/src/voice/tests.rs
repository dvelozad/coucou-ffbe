//! The voice package against a fake Hex: every command the daemon runs, every
//! reply it reads, and every delivery it makes, with no microphone, no real Hex
//! and no user socket. The fake prints the same shapes Hex 3.5 prints, with
//! synthetic text (`kde/dbus/org.coucou.Voice1.xml`, CONTRACT.md 1.1).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use zbus::DBusError;

use super::hex::{self, BoxFuture, Error as HexError, Hex, Output};
use super::iface::{BusError, Voice1};
use super::{deliver, interval_for, Failure, Voice, FAST_POLL, SLOW_POLL};
use crate::registry::{PaneRef, Registry, Session, Update};

// ── The fake ─────────────────────────────────────────────────────────────────

type Reply = Box<dyn Fn(&[String]) -> Result<Output, HexError> + Send + Sync>;

struct Fake {
    calls: Mutex<Vec<Vec<String>>>,
    reply: Reply,
}

impl Fake {
    fn new(
        reply: impl Fn(&[String]) -> Result<Output, HexError> + Send + Sync + 'static,
    ) -> Arc<Fake> {
        Arc::new(Fake {
            calls: Mutex::new(Vec::new()),
            reply: Box::new(reply),
        })
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn commands(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .map(|args| args.join(" "))
            .collect()
    }
}

impl Hex for Fake {
    fn run(&self, args: Vec<String>) -> BoxFuture<'_, Result<Output, HexError>> {
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(args.clone());
        let reply = (self.reply)(&args);
        Box::pin(async move { reply })
    }
}

fn running(capture: &str) -> Output {
    Output::ok(format!(
        r#"{{"version": 4, "status": "status", "app_version": "3.5.2", "pid": 1,
            "listener": {{"running": true, "shortcuts": [
              {{"name": "Dictation", "trigger": "Ctrl+Alt+Space"}}]}},
            "capture": {{"state": "{capture}", "pending_jobs": 0}},
            "meeting": {{"state": "idle", "title": null, "elapsed_seconds": null}},
            "model": {{"id": "test_model", "name": "Test Model"}}}}"#
    ))
}

fn done() -> Output {
    Output::ok(r#"{"version": 4, "status": "done", "changed": true}"#)
}

fn transcript(text: &str) -> Output {
    Output::ok(format!(
        r#"{{"version": 4, "status": "transcript", "text": "{text}"}}"#
    ))
}

fn not_running() -> Output {
    Output::failed(3, "")
}

// ── Fixtures ─────────────────────────────────────────────────────────────────

fn unique() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn temp_dir() -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("coucou-voice-{}-{}", std::process::id(), unique()));
    std::fs::create_dir_all(&path).expect("a temp dir");
    path
}

/// A socket path that does not exist: any delivery here is `herdr-unavailable`.
fn no_socket() -> deliver::Link {
    deliver::Link::at(temp_dir().join("nothing.sock"))
}

fn voice(fake: Arc<Fake>) -> Arc<Voice> {
    Voice::new(fake, Arc::new(Registry::default()), no_socket())
}

fn add_session(registry: &Registry, native: &str, pane: Option<&str>) -> String {
    let mut session = Session::new("local", "claude", "claude", native);
    session.native_id = Some(native.to_string());
    session.pane = pane.map(|id| PaneRef {
        id: id.to_string(),
        workspace: "w4".to_string(),
        tab: "w4:t1".to_string(),
    });
    let id = session.id.clone();
    registry.apply(Update::Upsert(session));
    id
}

fn value(json: &str) -> Value {
    serde_json::from_str(json).expect("JSON")
}

/// A herdr stand-in: one connection, one request, the request kept.
fn pane_server(dir: &Path) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
    let socket = dir.join("herdr.sock");
    let listener = UnixListener::bind(&socket).expect("a socket");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = seen.clone();
    tokio::spawn(async move {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        if let Ok(Some(line)) = lines.next_line().await {
            recorded
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(line);
        }
        let _ = write.write_all(b"{\"id\":\"1\",\"result\":{}}\n").await;
        let _ = write.shutdown().await;
    });
    (socket, seen)
}

// ── Status ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn status_merges_hexs_state_with_the_daemons_target() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let status = value(&app.status().await);
    assert_eq!(status["hex"], "running");
    assert_eq!(status["state"], "idle");
    assert_eq!(status["target"], "");
    assert_eq!(status["model"], "Test Model");
    assert_eq!(status["shortcut"], "Ctrl+Alt+Space");
    assert_eq!(status["meeting"]["state"], "idle");
    assert!(status["meeting"]["title"].is_null());
    // The contract's exact key set.
    let keys: Vec<&str> = status
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["hex", "state", "target", "model", "shortcut", "meeting"]
    );
    assert_eq!(fake.commands(), ["status --json"]);
}

#[tokio::test]
async fn a_stopped_or_missing_hex_keeps_the_last_model_visible() {
    let calls = Arc::new(AtomicU64::new(0));
    let seen = calls.clone();
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "status" => {
            if seen.fetch_add(1, Ordering::Relaxed) == 0 {
                Ok(running("idle"))
            } else {
                Ok(not_running())
            }
        }
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);
    app.poll().await;
    assert_eq!(value(&app.status_json())["model"], "Test Model");
    app.poll().await;
    let status = value(&app.status_json());
    assert_eq!(status["hex"], "stopped");
    assert_eq!(status["state"], "idle");
    assert_eq!(
        status["model"], "Test Model",
        "the saved model stays visible"
    );

    let missing = Fake::new(|_: &[String]| Err(HexError::Missing));
    let gone = Voice::new(missing, Arc::new(Registry::default()), no_socket());
    gone.poll().await;
    assert_eq!(value(&gone.status_json())["hex"], "missing");
}

#[test]
fn the_poll_is_fast_only_while_something_happens_or_a_ui_looks() {
    assert_eq!(interval_for(false, Duration::from_secs(31)), SLOW_POLL);
    assert_eq!(interval_for(false, Duration::from_secs(30)), SLOW_POLL);
    assert_eq!(interval_for(false, Duration::from_secs(29)), FAST_POLL);
    assert_eq!(interval_for(false, Duration::ZERO), FAST_POLL);
    assert_eq!(interval_for(true, Duration::from_secs(3_600)), FAST_POLL);
}

#[tokio::test]
async fn state_changed_fires_once_per_real_change() {
    let calls = Arc::new(AtomicU64::new(0));
    let seen = calls.clone();
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "status" => {
            let n = seen.fetch_add(1, Ordering::Relaxed);
            Ok(running(if n >= 2 { "recording" } else { "idle" }))
        }
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);

    app.poll().await;
    app.poll().await;
    assert_eq!(
        app.emissions().len(),
        1,
        "an identical poll is not a signal"
    );

    app.poll().await;
    assert_eq!(app.emissions().len(), 2, "recording is a change");
    let state = value(&app.emissions()[1]);
    assert_eq!(state["state"], "recording");
    // The signal is the contract's VoiceStatus and carries no text.
    assert!(state.get("text").is_none());
    assert!(state.get("transcript").is_none());
}

// ── StartDictation ───────────────────────────────────────────────────────────

#[tokio::test]
async fn targets_are_checked_before_hex_is_asked_anything() {
    let fake = Fake::new(|_: &[String]| panic!("hex must not be called for a bad target"));
    let app = voice(fake.clone());

    for bad in ["nonsense", "chat:1", "session:"] {
        match app.start_dictation(bad).await {
            Err(Failure::Invalid(_)) => {}
            other => panic!("{bad} should be Invalid, got {other:?}"),
        }
    }

    let registry = Arc::new(Registry::default());
    let app = Voice::new(fake.clone(), registry.clone(), no_socket());
    match app.start_dictation("session:local/claude/nope").await {
        Err(Failure::NotFound(_)) => {}
        other => panic!("a missing session should be NotFound, got {other:?}"),
    }
    add_session(&registry, "no-pane", None);
    match app.start_dictation("session:local/claude/no-pane").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("a session without a pane should be Invalid, got {other:?}"),
    }
    assert!(fake.calls().is_empty(), "no hex command was needed");
}

#[tokio::test]
async fn start_refuses_to_steal_a_recording_the_user_began() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("recording")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());
    match app.start_dictation("").await {
        Err(Failure::Invalid(message)) => assert!(message.contains("in progress")),
        other => panic!("expected Invalid, got {other:?}"),
    }
    assert!(
        !fake
            .commands()
            .iter()
            .any(|call| call.starts_with("dictation start")),
        "Hex's start was never run"
    );
}

#[tokio::test]
async fn start_reports_a_stopped_or_missing_hex_as_unavailable() {
    let stopped = Fake::new(|_: &[String]| Ok(not_running()));
    let app = voice(stopped);
    match app.start_dictation("").await {
        Err(Failure::Unavailable(code)) => assert_eq!(code, "hex-not-running"),
        other => panic!("expected Unavailable, got {other:?}"),
    }

    let missing = Fake::new(|_: &[String]| Err(HexError::Missing));
    let app = voice(missing);
    match app.start_dictation("").await {
        Err(Failure::Unavailable(code)) => assert_eq!(code, "hex-missing"),
        other => panic!("expected Unavailable, got {other:?}"),
    }
}

#[tokio::test]
async fn start_marks_the_target_and_stop_to_focus_lets_hex_paste() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "stop" => Ok(done()),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    app.start_dictation("").await.expect("started");
    let mid = value(&app.status_json());
    assert_eq!(mid["target"], "");

    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], true);
    assert_eq!(result["target"], "");
    assert_eq!(result["delivered"], "pasted");
    assert_eq!(result["chars"], 0);
    assert!(result["error"].is_null());
    assert!(
        result.get("text").is_none(),
        "Hex pasted; there is no text to return"
    );

    let calls = fake.commands();
    assert_eq!(calls[0], "status --json");
    assert!(calls.contains(&"dictation start --json".to_string()));
    assert!(calls.contains(&"dictation stop --json".to_string()));
    assert!(
        !calls.contains(&"dictation stop --print --json".to_string()),
        "the focus target must let Hex paste"
    );
}

#[tokio::test]
async fn a_session_target_is_typed_into_its_pane_not_submitted() {
    let dir = temp_dir();
    let (socket, seen) = pane_server(&dir);
    let registry = Arc::new(Registry::default());
    let id = add_session(&registry, "abc", Some("w4:p1"));

    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "stop" => Ok(transcript("hello there")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = Voice::new(fake.clone(), registry, deliver::Link::at(&socket));

    app.start_dictation(&format!("session:{id}"))
        .await
        .expect("started");
    assert_eq!(value(&app.status_json())["target"], format!("session:{id}"));

    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], true);
    assert_eq!(result["target"], format!("session:{id}"));
    assert_eq!(result["chars"], 11);
    assert_eq!(result["delivered"], "session");
    assert!(result["error"].is_null());
    assert!(
        result.get("text").is_none(),
        "session text never comes back"
    );

    let request = seen
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .pop()
        .expect("one pane request");
    assert!(request.contains("pane.send_text"), "{request}");
    assert!(request.contains("w4:p1"), "{request}");
    assert!(request.contains("hello there"), "{request}");
    assert!(!request.contains("enter"), "rule 9: not submitted");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_failed_delivery_says_so_and_keeps_the_text_out_of_the_reply() {
    let registry = Arc::new(Registry::default());
    let id = add_session(&registry, "abc", Some("w4:p1"));
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "stop" => Ok(transcript("private words")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = Voice::new(fake, registry, no_socket());

    app.start_dictation(&format!("session:{id}"))
        .await
        .expect("started");
    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], false);
    assert_eq!(result["delivered"], "none");
    assert_eq!(result["error"], "herdr-unavailable");
    assert_eq!(result["chars"], 13);
    assert!(
        result.get("text").is_none(),
        "a session's transcript is never returned, even when delivery fails"
    );
}

#[tokio::test]
async fn chat_returns_the_text_and_says_chat_is_not_in_this_build() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "stop" => Ok(transcript("hi")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);

    app.start_dictation("chat").await.expect("started");
    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], true);
    assert_eq!(result["target"], "chat");
    assert_eq!(result["delivered"], "none");
    assert_eq!(result["error"], "chat-unavailable");
    assert_eq!(result["chars"], 2);
    assert_eq!(result["text"], "hi", "the caller gets the text to deliver");
}

#[tokio::test]
async fn no_speech_is_a_voice_result_not_a_refusal() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "stop" => Ok(Output::failed(4, "")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);

    app.start_dictation("chat").await.expect("started");
    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], false);
    assert_eq!(result["delivered"], "none");
    assert_eq!(result["error"], "no-speech");
    assert_eq!(result["chars"], 0);
}

#[tokio::test]
async fn stop_without_a_start_is_not_recording() {
    let fake = Fake::new(|_: &[String]| panic!("stop must not reach Hex without a target"));
    let app = voice(fake.clone());
    let result = value(&app.stop_dictation().await);
    assert_eq!(result["ok"], false);
    assert_eq!(result["target"], "");
    assert_eq!(result["error"], "not-recording");
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn cancel_forgets_the_target_and_survives_a_stopped_hex() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "dictation" if args[1] == "start" => Ok(done()),
        "dictation" if args[1] == "cancel" => Ok(done()),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());
    app.start_dictation("chat").await.expect("started");
    app.cancel_dictation().await.expect("cancelled");
    assert_eq!(value(&app.status_json())["target"], "");
    assert!(fake
        .commands()
        .contains(&"dictation cancel --json".to_string()));

    let stopped = Fake::new(|_: &[String]| Ok(not_running()));
    let app = voice(stopped);
    app.cancel_dictation()
        .await
        .expect("nothing to cancel is fine");
}

// ── History and meetings ─────────────────────────────────────────────────────

const HISTORY: &str = r#"{"version": 1, "retention": "week", "truncated": false,
  "entries": [
    {"id": 1, "timestamp_ms": 1790000500000, "application": "Test App",
     "mode": null, "kind": "dictation", "final_text": "hello there"}]}"#;

#[tokio::test]
async fn history_asks_for_counts_and_hides_text_unless_asked() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "history" => Ok(Output::ok(HISTORY)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let quiet = value(&app.history("foo", 7, false).await.expect("history"));
    assert_eq!(quiet[0]["at"], "2026-09-21T14:21:40Z");
    assert_eq!(quiet[0]["app"], "Test App");
    assert_eq!(quiet[0]["chars"], 11);
    assert_eq!(quiet[0]["words"], 2);
    assert!(quiet[0].get("text").is_none());

    let with_text = value(&app.history("foo", 7, true).await.expect("history"));
    assert_eq!(with_text[0]["text"], "hello there");

    let calls = fake.commands();
    assert_eq!(calls[0], "history --json --limit 7 --grep foo");
    assert_eq!(calls[1], "history --json --limit 7 --grep foo");
}

const MEETINGS: &str = r#"{"version": 1, "skipped": [], "truncated": false,
  "meetings": [
    {"id": "1790000500000-1002", "title": "Test sync",
     "timestamp_ms": 1790000500000, "duration_ms": 1860000, "status": "complete"},
    {"id": "1790000600000-1003", "title": "Board review",
     "timestamp_ms": 1790000600000, "duration_ms": 40000, "status": "complete"}]}"#;

#[tokio::test]
async fn meetings_list_when_the_query_is_empty() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "meetings" => Ok(Output::ok(MEETINGS)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let items = value(&app.meetings("", 5).await.expect("meetings"));
    assert_eq!(items[0]["id"], "1790000500000-1002");
    assert_eq!(items[0]["title"], "Test sync");
    assert_eq!(items[0]["startedAt"], "2026-09-21T14:21:40Z");
    assert_eq!(items[0]["minutes"], 31);
    assert_eq!(items[1]["minutes"], 1);
    assert_eq!(fake.commands(), ["meetings list --json --limit 5"]);
}

#[tokio::test]
async fn meetings_search_uses_hexs_ranking_then_the_structured_list() {
    let search = "1 matching passages for board (stemmed, fuzzy) in 1 meetings.\n\
                  By meeting:\n\
                  - 1790000600000-1003 \"Board review\" · 1 passages · best 4.2\n\
                  \n[1] 1790000600000-1003 \"Board review\" · 0:12 @ 2026-09-21T14:23:32 · You · score 4.2 · matched board\n";
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "meetings" if args[1] == "search" => Ok(Output::ok(search)),
        "meetings" if args[1] == "list" => Ok(Output::ok(MEETINGS)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let items = value(&app.meetings("board", 10).await.expect("meetings"));
    assert_eq!(items.as_array().expect("array").len(), 1);
    assert_eq!(items[0]["id"], "1790000600000-1003");
    // Both meetings were listed; only the ranked hit came back, in its order.
    let calls = fake.commands();
    assert_eq!(calls[0], "meetings search --limit 10 -- board");
    assert!(calls[1].starts_with("meetings list --json --limit 200"));
}

#[tokio::test]
async fn a_search_whose_text_carries_no_id_falls_back_to_titles() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "meetings" if args[1] == "search" => {
            Ok(Output::ok("0 matching passages for nothing in 0 meetings."))
        }
        "meetings" if args[1] == "list" => Ok(Output::ok(MEETINGS)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);
    let items = value(&app.meetings("board", 10).await.expect("meetings"));
    assert_eq!(items.as_array().expect("array").len(), 1);
    assert_eq!(items[0]["title"], "Board review");
}

#[tokio::test]
async fn recording_and_stopping_a_meeting_are_thin_hex_calls() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "meetings" if args[1] == "record" || args[1] == "stop" => Ok(done()),
        "status" => Ok(running("idle")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());
    app.record_meeting().await.expect("recording");
    app.stop_meeting().await.expect("stopped");
    let calls = fake.commands();
    assert!(calls.contains(&"meetings record --json".to_string()));
    assert!(calls.contains(&"meetings stop --json".to_string()));
}

#[tokio::test]
async fn a_meeting_to_a_project_is_exported_0600_then_refused_without_storage() {
    let markdown = "# Test sync\n\nYou: hello\n";
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "meetings" => Ok(Output::ok(markdown)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let path = app
        .export_meeting("1790000500000-1002")
        .await
        .expect("exported");
    let written = std::fs::read_to_string(&path).expect("the export");
    assert_eq!(written, markdown);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "a transcript is owner-only");
    }
    let _ = std::fs::remove_file(&path);

    match app
        .meeting_to_project("1790000500000-1002", "test-project")
        .await
    {
        Err(Failure::Unavailable(message)) => assert!(message.contains("storage")),
        other => panic!("expected Unavailable, got {other:?}"),
    }
    assert!(fake
        .commands()
        .contains(&"meetings show 1790000500000-1002 --md".to_string()));
    // The refused export leaves nothing behind in the temp folder.
    let prefix = "coucou-meeting-1790000500000-1002-";
    let leftovers: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .expect("temp dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix))
        .collect();
    assert!(leftovers.is_empty(), "left behind: {leftovers:?}");

    match app.meeting_to_project("", "test-project").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("empty meeting should be Invalid, got {other:?}"),
    }
}

// ── Hex's own window ─────────────────────────────────────────────────────────

#[tokio::test]
async fn open_hex_starts_hex_when_it_is_not_running() {
    let calls = Arc::new(AtomicU64::new(0));
    let seen = calls.clone();
    let fake = Fake::new(
        move |args: &[String]| match (args[0].as_str(), args[1].as_str()) {
            ("window", "show") => {
                if seen.fetch_add(1, Ordering::Relaxed) == 0 {
                    Ok(not_running())
                } else {
                    Ok(done())
                }
            }
            ("start", _) => Ok(done()),
            ("status", _) => Ok(running("idle")),
            other => panic!("unexpected hex call: {other:?}"),
        },
    );
    let app = voice(fake.clone());

    app.open_hex("history").await.expect("opened");
    let calls = fake.commands();
    assert_eq!(calls[0], "window show history --json");
    assert_eq!(calls[1], "start --json");
    assert_eq!(calls[2], "window show history --json");
}

#[tokio::test]
async fn open_hex_reports_a_bad_pane_as_invalid() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "window" => Ok(Output::failed(2, "")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake);
    match app.open_hex("nowhere").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("expected Invalid, got {other:?}"),
    }
}

// ── Vocabulary, models, shortcut, paste and transcribe (2.0) ─────────────────

const VOCABULARY: &str = r#"{"version": 6, "status": "vocabulary", "entries": [
  {"term": "Coucou", "sounds_like": ["cuckoo"]},
  {"term": "Kokkos", "sounds_like": []}]}"#;

const MODELS: &str = r#"{"version": 6, "status": "models", "models": [
  {"id": "test_model", "name": "Test Model", "languages": ["en"],
   "size": "731 MB", "installed": true, "selected": true},
  {"id": "other_model", "name": "Other Model", "languages": ["fr"],
   "size": "1.2 GB", "installed": false, "selected": false}]}"#;

#[tokio::test]
async fn vocabulary_lists_adds_and_removes_through_hex() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "vocabulary" if args[1] == "list" => Ok(Output::ok(VOCABULARY)),
        "vocabulary" if args[1] == "add" || args[1] == "remove" => Ok(done()),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let items = value(&app.vocabulary().await.expect("vocabulary"));
    assert_eq!(items[0]["term"], "Coucou");
    assert_eq!(items[0]["soundsLike"][0], "cuckoo");
    assert_eq!(items[1]["soundsLike"].as_array().expect("array").len(), 0);

    assert!(app.add_word("  Coucou  ").await.expect("added"));
    assert!(app.remove_word("Kokkos").await.expect("removed"));

    let calls = fake.commands();
    assert_eq!(calls[0], "vocabulary list --json");
    assert_eq!(calls[1], "vocabulary add Coucou --json");
    assert_eq!(calls[2], "vocabulary remove Kokkos --json");
}

#[tokio::test]
async fn a_word_hex_could_read_as_a_flag_is_refused_before_any_call() {
    let fake = Fake::new(|_: &[String]| panic!("hex must not be called for a bad word"));
    let app = voice(fake.clone());

    let long = "x".repeat(201);
    for bad in ["", "   ", "-v", "two\nlines", long.as_str()] {
        match app.add_word(bad).await {
            Err(Failure::Invalid(_)) => {}
            other => panic!("{bad:?} should be Invalid, got {other:?}"),
        }
        match app.remove_word(bad).await {
            Err(Failure::Invalid(_)) => {}
            other => panic!("{bad:?} should be Invalid, got {other:?}"),
        }
    }
    assert!(fake.calls().is_empty(), "no hex command was needed");
}

#[tokio::test]
async fn models_are_listed_and_set_model_polls_the_new_model() {
    let calls = Arc::new(AtomicU64::new(0));
    let seen = calls.clone();
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "model" if args[1] == "list" => Ok(Output::ok(MODELS)),
        "model" if args[1] == "use" => Ok(done()),
        "status" => {
            let n = seen.fetch_add(1, Ordering::Relaxed);
            let model = if n == 0 { "Other Model" } else { "Test Model" };
            Ok(Output::ok(format!(
                r#"{{"version": 6, "status": "status",
                    "listener": {{"running": true, "shortcuts": [
                      {{"name": "Dictation", "trigger": "Ctrl+Alt+Space"}}]}},
                    "capture": {{"state": "idle"}},
                    "meeting": {{"state": "idle", "title": null, "elapsed_seconds": null}},
                    "model": {{"id": "test_model", "name": "{model}"}}}}"#
            )))
        }
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let models = value(&app.models().await.expect("models"));
    assert_eq!(models[0]["name"], "Test Model");
    assert_eq!(models[0]["installed"], true);
    assert_eq!(models[1]["installed"], false);

    app.set_model("  test_model  ").await.expect("set");
    assert_eq!(value(&app.status_json())["model"], "Other Model");

    let calls = fake.commands();
    assert_eq!(calls[0], "model list --json");
    assert_eq!(calls[1], "model use test_model --json");
    assert_eq!(calls[2], "status --json");
}

#[tokio::test]
async fn shortcut_prefers_the_bound_trigger_and_falls_back_to_the_setting() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());
    app.poll().await;
    assert_eq!(app.shortcut().await, "Ctrl+Alt+Space");
    assert_eq!(fake.calls().len(), 1, "only the status poll was needed");

    // X11: Hex omits the listener's shortcut list, so the stored setting is
    // the only place the trigger exists.
    let x11 = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(Output::ok(
            r#"{"version": 6, "status": "status", "listener": {"running": true},
                "capture": {"state": "idle"},
                "meeting": {"state": "idle"}, "model": {"name": "Test Model"}}"#,
        )),
        "settings" => Ok(Output::ok(
            r#"{"version": 6, "status": "settings", "settings": [
                {"key": "dictation_hotkey", "value": "control+option+space"}]}"#,
        )),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = Voice::new(x11.clone(), Arc::new(Registry::default()), no_socket());
    app.poll().await;
    assert_eq!(app.shortcut().await, "control+option+space");
    assert!(x11
        .commands()
        .contains(&"settings get dictation_hotkey --json".to_string()));

    // Nothing to read is "", never an error.
    let missing = Fake::new(|_: &[String]| Err(HexError::Missing));
    let app = Voice::new(missing, Arc::new(Registry::default()), no_socket());
    assert_eq!(app.shortcut().await, "");
}

#[tokio::test]
async fn paste_last_is_one_hex_call_and_its_failure_is_a_bus_error() {
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "paste-last" => Ok(done()),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());
    assert!(app.paste_last().await.expect("pasted"));
    assert_eq!(fake.commands(), ["paste-last --json"]);

    let stopped = Fake::new(|_: &[String]| Ok(not_running()));
    let app = voice(stopped);
    match app.paste_last().await {
        Err(Failure::Unavailable(code)) => assert_eq!(code, "hex-not-running"),
        other => panic!("expected Unavailable, got {other:?}"),
    }

    let usage = Fake::new(|_: &[String]| Ok(Output::failed(2, "")));
    let app = voice(usage);
    match app.paste_last().await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("expected Invalid, got {other:?}"),
    }
}

/// A transcription starts with a fresh temp file the fake Hex never reads.
fn sample_media(name: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir();
    let path = dir.join(name);
    std::fs::write(&path, b"RIFF-test").expect("the file");
    (dir, path)
}

async fn wait_transcribed(app: &Arc<Voice>, count: usize) -> Vec<(String, String)> {
    let mut last = Vec::new();
    for _ in 0..300 {
        last = app.transcribed();
        if last.len() >= count {
            return last;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no Transcribed after 3 s: {last:?}");
}

#[tokio::test]
async fn transcribe_returns_a_job_and_the_text_follows_in_a_signal() {
    let (dir, path) = sample_media("sampled.WAV");
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "transcribe" => Ok(transcript("a transcribed sentence")),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let job = app
        .transcribe(path.to_str().expect("UTF-8"))
        .await
        .expect("started");
    assert!(job.starts_with("tr-"), "{job}");

    let signals = wait_transcribed(&app, 1).await;
    assert_eq!(signals[0].0, job);
    let payload = value(&signals[0].1);
    assert_eq!(payload["ok"], true);
    assert_eq!(payload["chars"], 22);
    assert_eq!(payload["text"], "a transcribed sentence");
    assert!(payload["error"].is_null());

    let call = fake.commands().pop().expect("one call");
    assert_eq!(
        call,
        format!("transcribe {} --json", path.display()),
        "the chosen path reaches Hex as its own argument"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn transcribe_checks_the_file_before_hex_is_asked_anything() {
    let fake = Fake::new(|_: &[String]| panic!("hex must not be called for a bad file"));
    let app = voice(fake.clone());

    let (dir, media) = sample_media("note.wav");
    let text = dir.join("note.txt");
    std::fs::write(&text, b"words").expect("the file");
    let folder = dir.join("folder.wav");
    std::fs::create_dir(&folder).expect("the directory");

    for path in [dir.join("missing.wav"), text, folder] {
        match app.transcribe(path.to_str().expect("UTF-8")).await {
            Err(Failure::Invalid(_)) | Err(Failure::NotFound(_)) => {}
            other => panic!("{} should be refused, got {other:?}", path.display()),
        }
    }
    // A relative path would name something in the daemon's folder, not the
    // user's.
    match app.transcribe("note.wav").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("expected Invalid, got {other:?}"),
    }
    assert!(fake.calls().is_empty());
    assert!(media.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_transcription_that_fails_or_times_out_is_a_job_result_not_a_bus_error() {
    for (reply, expected) in [
        (Ok(Output::failed(4, "")), "no-speech"),
        (Err(HexError::Timeout), "hex-timeout"),
        (Err(HexError::Missing), "hex-missing"),
    ] {
        let (dir, path) = sample_media("note.m4a");
        let fake = Fake::new(move |_: &[String]| reply.clone());
        let app = voice(fake);
        let job = app
            .transcribe(path.to_str().expect("UTF-8"))
            .await
            .expect("started");
        let signals = wait_transcribed(&app, 1).await;
        assert_eq!(signals[0].0, job);
        let payload = value(&signals[0].1);
        assert_eq!(payload["ok"], false, "{expected}");
        assert_eq!(payload["error"], expected);
        assert_eq!(payload["chars"], 0);
        assert!(
            payload.get("text").is_none(),
            "a failed job carries no text"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A Hex that takes its time, so four jobs can be in flight at once.
struct SlowHex;

impl Hex for SlowHex {
    fn run(&self, _args: Vec<String>) -> BoxFuture<'_, Result<Output, HexError>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            Ok(transcript("slow"))
        })
    }
}

#[tokio::test]
async fn only_a_few_transcriptions_run_at_once() {
    let (dir, path) = sample_media("long.flac");
    let hex: Arc<dyn Hex> = Arc::new(SlowHex);
    let app = Voice::new(hex, Arc::new(Registry::default()), no_socket());
    let raw = path.to_str().expect("UTF-8");

    for _ in 0..super::MAX_TRANSCRIPTIONS {
        app.transcribe(raw).await.expect("started");
    }
    match app.transcribe(raw).await {
        Err(Failure::Unavailable(message)) => assert!(message.contains("transcriptions")),
        other => panic!("expected Unavailable, got {other:?}"),
    }
    assert_eq!(
        wait_transcribed(&app, super::MAX_TRANSCRIPTIONS)
            .await
            .len(),
        4
    );
    // The slots free up when the jobs finish.
    app.transcribe(raw).await.expect("a freed slot");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn search_meetings_returns_hexs_ranking_and_needs_a_query() {
    let search = "1 matching passages for board (stemmed, fuzzy) in 1 meetings.\n\
                  By meeting:\n\
                  - 1790000600000-1003 \"Board review\" · 1 passages · best 4.2\n";
    let fake = Fake::new(move |args: &[String]| match args[0].as_str() {
        "meetings" if args[1] == "search" => Ok(Output::ok(search)),
        "meetings" if args[1] == "list" => Ok(Output::ok(MEETINGS)),
        other => panic!("unexpected hex call: {other}"),
    });
    let app = voice(fake.clone());

    let items = value(&app.search_meetings("board").await.expect("search"));
    assert_eq!(items.as_array().expect("array").len(), 1);
    assert_eq!(items[0]["id"], "1790000600000-1003");
    let calls = fake.commands();
    assert_eq!(calls[0], "meetings search --limit 20 -- board");

    match app.search_meetings("  ").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("an empty query should be Invalid, got {other:?}"),
    }
    assert_eq!(fake.calls().len(), 2, "the empty query reached no hex");
}

// ── The bus surface ──────────────────────────────────────────────────────────

#[test]
fn the_interface_matches_the_frozen_xml() {
    use zbus::object_server::Interface;

    let fake = Fake::new(|_: &[String]| panic!("introspection must not call Hex"));
    let app = voice(fake);
    let iface = Voice1::new(app);
    let mut introspected = String::new();
    Interface::introspect_to_writer(&iface, &mut introspected, 0);

    let xml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Voice1.xml"),
    )
    .expect("the frozen contract");
    let members = contract_members(&xml);
    for (kind, name) in &members {
        let needle = format!("<{kind} name=\"{name}\"");
        assert!(
            introspected.contains(&needle),
            "{kind} {name} is in the contract but not served:\n{introspected}"
        );
    }
    for line in introspected.lines().map(str::trim) {
        for kind in ["method", "signal"] {
            if let Some(rest) = line.strip_prefix(&format!("<{kind} name=\"")) {
                let name = rest.split('"').next().unwrap_or_default();
                assert!(
                    members.iter().any(|(k, n)| *k == kind && n == name),
                    "served but not in the contract: {kind} {name}"
                );
            }
        }
    }
}

/// `(method|signal, name)` from the contract XML, without a parser dependency
/// (the same reading as the other interfaces' tests).
fn contract_members(xml: &str) -> Vec<(&'static str, String)> {
    let mut members = Vec::new();
    for kind in ["method", "signal"] {
        let marker = format!("<{kind} name=\"");
        let mut rest = xml;
        while let Some(at) = rest.find(&marker) {
            rest = &rest[at + marker.len()..];
            if let Some(end) = rest.find('"') {
                members.push((kind, rest[..end].to_string()));
            }
        }
    }
    members
}

#[test]
fn the_errors_are_under_the_daemons_name() {
    assert_eq!(
        BusError::NotFound("x".into()).name().as_str(),
        "org.coucou.Error.NotFound"
    );
    assert_eq!(
        BusError::Refused("x".into()).name().as_str(),
        "org.coucou.Error.Refused"
    );
    assert_eq!(
        BusError::Invalid("x".into()).name().as_str(),
        "org.coucou.Error.Invalid"
    );
    assert_eq!(
        BusError::Unavailable("x".into()).name().as_str(),
        "org.coucou.Error.Unavailable"
    );
    assert_eq!(
        BusError::from(Failure::NotFound("x".into()))
            .name()
            .as_str(),
        "org.coucou.Error.NotFound"
    );
}

// ── The 2.0 surface on a private bus ─────────────────────────────────────────

async fn next_signal(stream: &mut zbus::proxy::SignalStream<'_>) -> zbus::Message {
    use zbus::export::futures_core::Stream;
    std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx))
        .await
        .expect("a signal")
}

/// `Vocabulary`, `Shortcut` and `Transcribe` answer on a private bus; a write
/// from this test binary is refused until it is named in `COUCOUD_ALLOW_EXE`;
/// and the transcription's text arrives as `Transcribed`.
///
/// Opt-in like the suite's other bus tests: `COUCOUD_TEST_BUS=1` and
/// `dbus-run-session`. Run it alone, so the process-global allow-list is not
/// shared with another test.
#[tokio::test]
async fn the_voice_surface_answers_and_refuses_a_caller() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let dir = temp_dir();
    let media = dir.join("sample.wav");
    std::fs::write(&media, b"RIFF-test").expect("the file");
    let fake = Fake::new(|args: &[String]| match args[0].as_str() {
        "status" => Ok(running("idle")),
        "vocabulary" if args[1] == "list" => Ok(Output::ok(VOCABULARY)),
        "vocabulary" if args[1] == "add" => Ok(done()),
        "transcribe" => Ok(transcript("a private bus sentence")),
        other => panic!("unexpected hex call: {other}"),
    });

    let conn = zbus::Connection::session()
        .await
        .expect("a private session bus");
    crate::caller::init(&conn);
    let emitter = zbus::object_server::SignalEmitter::new(&conn, crate::OBJECT_PATH)
        .expect("a signal emitter");
    let app = Arc::new(Voice::with_emitter(
        fake,
        Arc::new(Registry::default()),
        no_socket(),
        Some(emitter),
    ));
    conn.object_server()
        .at(crate::OBJECT_PATH, Voice1::new(app))
        .await
        .expect("serve Voice1");

    let client = zbus::Connection::session().await.expect("a client");
    let destination = conn.unique_name().expect("a unique name").to_string();
    let proxy = zbus::Proxy::new(
        &client,
        destination.as_str(),
        crate::OBJECT_PATH,
        "org.coucou.Voice1",
    )
    .await
    .expect("a proxy");

    let status: String = proxy.call("Status", &()).await.expect("Status");
    assert_eq!(value(&status)["hex"], "running");
    let vocabulary: String = proxy.call("Vocabulary", &()).await.expect("Vocabulary");
    assert_eq!(value(&vocabulary)[0]["term"], "Coucou");
    let shortcut: String = proxy.call("Shortcut", &()).await.expect("Shortcut");
    assert_eq!(shortcut, "Ctrl+Alt+Space");

    // This test binary is not a Coucou UI.
    match proxy.call::<_, _, bool>("AddWord", &("Kokkos",)).await {
        Err(zbus::Error::MethodError(name, _, _)) => {
            assert_eq!(name.as_str(), "org.coucou.Error.Refused")
        }
        other => panic!("expected org.coucou.Error.Refused, got {other:?}"),
    }

    let exe = std::env::current_exe().expect("the test binary");
    std::env::set_var("COUCOUD_ALLOW_EXE", &exe);
    let added: bool = proxy
        .call("AddWord", &("Kokkos",))
        .await
        .expect("AddWord once allowed");
    assert!(added);

    let mut signals = proxy
        .receive_signal("Transcribed")
        .await
        .expect("the signal");
    let path = media.to_str().expect("UTF-8");
    let job: String = proxy
        .call("Transcribe", &(path,))
        .await
        .expect("Transcribe");
    assert!(job.starts_with("tr-"), "{job}");
    let message = tokio::time::timeout(Duration::from_secs(5), next_signal(&mut signals))
        .await
        .expect("a Transcribed within five seconds");
    let (signal_job, json): (String, String) = message.body().deserialize().expect("two strings");
    assert_eq!(signal_job, job);
    let payload = value(&json);
    assert_eq!(payload["ok"], true);
    assert_eq!(payload["text"], "a private bus sentence");
    assert_eq!(payload["chars"], 22);

    std::env::remove_var("COUCOUD_ALLOW_EXE");
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Live, read-only, opt-in ──────────────────────────────────────────────────

/// Reads the real Hex's status and prints only its availability, state and
/// model name (no shortcut, no title, no transcript). Never starts a recording.
/// Run it with `COUCOU_LIVE_HEX=1`; under a throwaway HOME set `HEX_BIN` and
/// `HEX_APPLICATION_SUPPORT_DIR` so the CLI finds the user's running Hex.
#[tokio::test]
async fn live_status_reads_the_real_hex() {
    if std::env::var("COUCOU_LIVE_HEX").as_deref() != Ok("1") {
        return;
    }
    let hex = hex::Real::discover();
    let status = match hex
        .run(vec!["status".to_string(), "--json".to_string()])
        .await
    {
        Ok(output) => hex::parse_status(&output),
        Err(error) => {
            println!("live hex: unavailable ({error})");
            return;
        }
    };
    println!(
        "live hex: hex={} state={} model={}",
        status.availability.as_str(),
        status.capture.as_str(),
        status.model.as_deref().unwrap_or("")
    );
}
