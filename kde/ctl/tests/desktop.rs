//! The desktop hooks against the mock daemon, on a private session bus.
//!
//! Gated like the daemon's other bus tests, because it starts a daemon and
//! must never meet the user's:
//!
//! ```sh
//! COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p coucou-ctl
//! ```
//!
//! It checks the command line's words and exit codes, the runner's `Match` and
//! `Run` against the mock's synthetic sessions, and that nothing here answers
//! anything: `Run` only logs a focus request in the mock.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use zbus::zvariant::OwnedValue;

use coucou_ctl::client::Daemon;

const RUNNER_NAME: &str = "org.coucou.TestRunner";
const RUNNER_PATH: &str = "/coucou";

struct Mock {
    child: Child,
    log: PathBuf,
}

impl Mock {
    fn start() -> Mock {
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../mock/coucoud-mock.py");
        let log = std::env::temp_dir().join(format!("coucou-ctl-mock-{}.log", std::process::id()));
        let out = fs::File::create(&log).expect("a log file");
        let child = Command::new("/usr/bin/python3")
            .arg(&script)
            .stdout(Stdio::null())
            .stderr(Stdio::from(out))
            .spawn()
            .expect("the mock daemon starts (it needs /usr/bin/python3 with gi)");
        Mock { child, log }
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.log);
    }
}

fn ctl(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_coucouctl"))
        .args(args)
        .output()
        .expect("coucouctl runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

async fn wait_for_daemon(timeout: Duration) -> Daemon {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(daemon) = Daemon::connect().await {
            if daemon.status().await.is_ok() {
                return daemon;
            }
        }
        if Instant::now() >= deadline {
            panic!("the mock daemon did not come up");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn matches(proxy: &zbus::Proxy<'_>, query: &str) -> Vec<(String, String, String, i32, f64, HashMap<String, OwnedValue>)> {
    tokio::time::timeout(
        Duration::from_secs(6),
        proxy.call::<_, _, Vec<(String, String, String, i32, f64, HashMap<String, OwnedValue>)>>("Match", &(query,)),
    )
    .await
    .expect("Match answers within its own budget")
    .expect("Match answers")
}

#[tokio::test]
async fn the_command_line_and_the_runner_work_against_the_mock() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    // No daemon yet: the CLI says so and the runner offers nothing.
    let status = ctl(&["status"]);
    assert!(!status.status.success());
    assert!(stderr(&status).contains("not running"), "{}", stderr(&status));

    let conn = zbus::Connection::session().await.expect("a private bus connection");
    coucou_ctl::krunner::serve(&conn, RUNNER_PATH, None).await.expect("serve the runner");
    conn.request_name(RUNNER_NAME).await.expect("own the runner name");
    let proxy = zbus::Proxy::new(&conn, RUNNER_NAME, RUNNER_PATH, "org.kde.krunner1")
        .await
        .expect("a runner proxy");
    assert!(matches(&proxy, "coucou").await.is_empty(), "no daemon, no sessions");

    let mock = Mock::start();
    let daemon = wait_for_daemon(Duration::from_secs(10)).await;

    // The command line against the mock.
    let status = ctl(&["status"]);
    assert!(status.status.success(), "{}", stderr(&status));
    assert!(stdout(&status).contains("contract"), "{}", stdout(&status));

    let sessions = ctl(&["sessions", "--json"]);
    assert!(sessions.status.success(), "{}", stderr(&sessions));
    let sessions: Value = serde_json::from_str(&stdout(&sessions)).expect("a session array");
    let sessions = sessions.as_array().expect("an array");
    assert!(!sessions.is_empty());
    let blocked = sessions
        .iter()
        .find(|session| session["state"] == "blocked")
        .and_then(|session| session["id"].as_str())
        .expect("the fixture has a blocked session")
        .to_string();
    let codex = sessions
        .iter()
        .find(|session| session["harness"] == "codex")
        .and_then(|session| session["id"].as_str())
        .expect("the fixture has a Codex session")
        .to_string();

    let table = ctl(&["sessions"]);
    assert!(table.status.success(), "{}", stderr(&table));
    assert!(stdout(&table).contains("ID") && stdout(&table).contains(&blocked));

    let focused = ctl(&["focus", &codex]);
    assert!(focused.status.success(), "{}", stderr(&focused));
    assert!(stdout(&focused).starts_with("Focused "));

    let rules = ctl(&["rules"]);
    assert!(rules.status.success(), "{}", stderr(&rules));
    assert!(stdout(&rules).contains("No allow rules."));

    let transcript = ctl(&["transcript", &codex, "--limit", "5"]);
    assert!(transcript.status.success(), "{}", stderr(&transcript));
    assert!(stdout(&transcript).contains("you: "), "{}", stdout(&transcript));
    assert!(stdout(&transcript).contains("agent: "), "{}", stdout(&transcript));

    // The mock answers the generic `Snapshot` handler for every interface that
    // declares one, so Usage1 hands back the sessions snapshot: the CLI says it
    // knows no plan usage. (A daemon that lacks the interface is covered by the
    // `Failure` unit tests.)
    let usage = ctl(&["usage"]);
    assert!(usage.status.success(), "{}", stderr(&usage));
    assert!(stdout(&usage).contains("No plan usage is known"), "{}", stdout(&usage));

    // drop prints the count it was given, and refuses what the contract lacks.
    let dropped = ctl(&["drop", "a.txt", "b.txt"]);
    // The mock refuses an unknown method with its own Invalid error; a real
    // daemon without the method answers UnknownMethod. Either way nothing is
    // sent and the missing method is named.
    assert!([Some(1), Some(2)].contains(&dropped.status.code()), "{}", stderr(&dropped));
    assert_eq!(stdout(&dropped).trim(), "2 files selected.");
    assert!(stderr(&dropped).contains("OfferFiles"), "{}", stderr(&dropped));
    assert!(stderr(&dropped).contains("Nothing was sent."), "{}", stderr(&dropped));

    // The runner lists the waiting sessions first, then searches by harness.
    let waiting = matches(&proxy, "coucou").await;
    assert!(!waiting.is_empty());
    assert_eq!(waiting[0].0, blocked, "a blocked session is offered first");
    assert!(waiting[0].1.starts_with("Open "), "{}", waiting[0].1);
    let codex_rows = matches(&proxy, "Codex").await;
    assert!(!codex_rows.is_empty());
    assert!(codex_rows.iter().all(|row| row.1.contains("Codex")), "the harness is in the text");

    // Run focuses the session it names, and nothing else happens.
    let before = mock.log().matches("\"ev\":\"focus\"").count();
    tokio::time::timeout(
        Duration::from_secs(6),
        proxy.call::<_, _, ()>("Run", &(waiting[0].0.as_str(), "")),
    )
    .await
    .expect("Run answers")
    .expect("Run succeeds");
    let mut focused = false;
    for _ in 0..40 {
        if mock.log().matches("\"ev\":\"focus\"").count() > before {
            focused = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(focused, "Run did not reach the daemon's Focus");

    // The interface's other methods are the quiet ones KRunner expects.
    let actions: Vec<(String, String, String)> = proxy.call("Actions", &()).await.expect("Actions");
    assert!(actions.is_empty());
    let config: HashMap<String, OwnedValue> = proxy.call("Config", &()).await.expect("Config");
    assert!(config.is_empty());
    proxy.call::<_, _, ()>("SetActivationToken", &("",)).await.expect("SetActivationToken");
    proxy.call::<_, _, ()>("Teardown", &()).await.expect("Teardown");

    drop(daemon);
    let _ = mock;
}
