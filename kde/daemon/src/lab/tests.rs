//! The whole Mission Control path: a tiny HTTP server on a loopback port serving
//! synthetic JSON, the sections it becomes, the caps, the polling gate and the
//! once-a-minute signal.
//!
//! The server is written here with `tokio` alone (a request line, a status, a
//! body): no test dependency, no real dashboard, and nothing from the user's
//! mailbox or calendar. Every address is 127.0.0.1 on a port the kernel picked.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use super::http::Http;
use super::{due_at, Lab, POLL, WINDOW};

// ── A tiny HTTP server ───────────────────────────────────────────────────────

#[derive(Clone)]
struct Reply {
    status: u16,
    body: String,
    delay: Duration,
    location: Option<String>,
}

impl Reply {
    fn json(body: Value) -> Self {
        Reply { status: 200, body: body.to_string(), delay: Duration::ZERO, location: None }
    }

    fn status(code: u16) -> Self {
        Reply { status: code, body: "Internal Server Error".into(), delay: Duration::ZERO, location: None }
    }

    fn redirect(to: &str) -> Self {
        Reply { status: 302, body: String::new(), delay: Duration::ZERO, location: Some(to.to_string()) }
    }

    fn slow(delay: Duration, body: Value) -> Self {
        Reply { status: 200, body: body.to_string(), delay, location: None }
    }
}

/// A loopback HTTP server for one test. Every route is an exact path (query
/// string included); anything else is a 404. It records the request lines it saw
/// and closes each connection after one answer.
struct Server {
    addr: SocketAddr,
    hits: Arc<Mutex<Vec<String>>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Server {
    async fn start(routes: Vec<(&str, Reply)>) -> Server {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let routes: Arc<Vec<(String, Reply)>> =
            Arc::new(routes.into_iter().map(|(path, reply)| (path.to_string(), reply)).collect());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a loopback port");
        let addr = listener.local_addr().expect("an address");
        let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
        let (seen, routes) = (hits.clone(), routes.clone());
        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    _ = &mut stopped => break,
                    accepted = listener.accept() => accepted,
                };
                let Ok((mut stream, _)) = accepted else { continue };
                let (seen, routes) = (seen.clone(), routes.clone());
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 1024];
                    loop {
                        match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                        if buf.windows(4).any(|window| window == b"\r\n\r\n") || buf.len() > 16 * 1024 {
                            break;
                        }
                    }
                    let head = String::from_utf8_lossy(&buf).into_owned();
                    let request = head.lines().next().unwrap_or_default().to_string();
                    seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(request.clone());
                    let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let reply = routes
                        .iter()
                        .find(|(route, _)| *route == path)
                        .map(|(_, reply)| reply.clone())
                        .unwrap_or_else(|| Reply::status(404));
                    if !reply.delay.is_zero() {
                        tokio::time::sleep(reply.delay).await;
                    }
                    let reason = match reply.status {
                        200 => "OK",
                        302 => "Found",
                        404 => "Not Found",
                        _ => "Internal Server Error",
                    };
                    let mut head = format!(
                        "HTTP/1.1 {} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                        reply.status,
                        reply.body.len()
                    );
                    if let Some(location) = &reply.location {
                        head.push_str(&format!("Location: {location}\r\n"));
                    }
                    head.push_str("\r\n");
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(reply.body.as_bytes()).await;
                    let _ = stream.flush().await;
                });
            }
        });
        Server { addr, hits, stop: Some(stop) }
    }

    fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn paths(&self) -> Vec<String> {
        self.hits().iter().filter_map(|line| line.split_whitespace().nth(1).map(str::to_string)).collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

// ── Synthetic dashboard answers ──────────────────────────────────────────────

const MAIL_PATH: &str = "/api/mail?limit=60&role=inbox";

fn state() -> Value {
    json!({
        "generated": "2026-12-04T17:00:00Z",
        "status": { "agenda": "ok", "mail": "ok", "jobs": "ok", "health": "ok", "deadlines": "ok" },
        "agenda": [
            { "key": "2026-12-04", "label": "Today", "events": [
                { "title": "Stand-up", "start": "09:00", "end": "09:15", "sort": "2026-12-04T09:00",
                  "location": "Room 1", "account": "work", "all_day": false } ] },
            { "key": "2026-12-05", "label": "Tomorrow", "events": [
                { "title": "Review", "start": "14:00", "end": "15:00", "location": "", "all_day": false } ] }
        ],
        "mail": {
            "total": 12, "hidden": 0, "shown": 1, "unread": 3, "accounts": [],
            "items": [ { "account": "work", "subject": "Summary", "from": "Ada <ada@example.org>", "when": "14:13", "id": 7 } ]
        },
        "jobs": [
            { "cluster": "otter", "ok": true, "running": 1, "pending": 1, "failed": 0, "names": [],
              "jobs": [
                { "id": "101", "name": "waiting-job", "state": "PENDING", "elapsed": "00:10:00", "partition": "cpu", "nodes": "1" },
                { "id": "102", "name": "busy-job", "state": "RUNNING", "elapsed": "01:02:03", "partition": "gpu", "nodes": "2" } ] },
            { "cluster": "raven", "ok": false, "running": 0, "pending": 0, "failed": 0, "names": [], "jobs": [] }
        ],
        "health": { "tailscale": "ok" },
        "deadlines": [ { "title": "Report", "due": "2026-12-10", "due_label": "in 6 d", "days_left": 6, "project": "P" } ],
        "capture": [],
        "telos": { "focus": "f", "goals": [ { "title": "Goal A", "current": "half", "ideal": "done", "progress": 55 } ] }
    })
}

fn mail() -> Value {
    json!({ "items": [
        { "id": 7, "account": "work", "folder": "INBOX", "role": "inbox", "subject": "Hello there",
          "from": "Ada <ada@example.org>", "date": "2026-12-04T09:00:00+00:00", "is_read": false,
          "has_attach": false, "snippet": "a private snippet" },
        { "id": 8, "account": "work", "folder": "INBOX", "role": "inbox", "subject": "An older one",
          "from": "Grace <grace@example.org>", "date": "2026-12-03T09:00:00+00:00", "is_read": true,
          "has_attach": true, "snippet": "another private snippet" }
    ] })
}

/// A lab that asks nothing: no addresses, so every poll is "unreachable"
/// without a socket. The interface tests use it.
pub(crate) fn test_lab() -> Arc<Lab> {
    Arc::new(Lab::for_test(Http::new(Duration::from_millis(50)), Vec::new(), POLL, WINDOW, super::TICK, None))
}

fn served_lab(server: &Server) -> Lab {
    Lab::for_test(Http::new(Duration::from_millis(500)), vec![server.base()], POLL, WINDOW, super::TICK, None)
}

fn snapshot(lab: &Lab) -> Value {
    serde_json::from_str(&lab.snapshot_json()).expect("the snapshot is JSON")
}

// ── The sections ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_snapshot_has_the_contracts_shape() {
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::json(mail()))]).await;
    let lab = served_lab(&server);
    lab.poll(Instant::now(), SystemTime::now()).await;

    let value = snapshot(&lab);
    let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["reachable", "asOf", "mail", "calendar", "jobs", "goals", "deadlines"]);
    assert_eq!(value["reachable"], true);
    let as_of = value["asOf"].as_str().expect("a timestamp");
    assert!(as_of.ends_with('Z') && as_of.len() == 20, "{as_of}");

    // Mail: the dashboard's own unread count, from the dedicated endpoint's rows.
    assert_eq!(value["mail"]["unread"], 3);
    let items = value["mail"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let keys: Vec<&str> = items[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["from", "subject", "at", "id", "account"]);
    assert_eq!(items[0]["from"], "Ada <ada@example.org>");
    assert_eq!(items[0]["at"], "2026-12-04T09:00:00+00:00");
    assert_eq!(items[0]["id"], "7");
    assert_eq!(items[0]["account"], "work");

    // Calendar: the day the agenda row names plus the event's clock.
    let events = value["calendar"]["items"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["title"], "Stand-up");
    assert_eq!(events[0]["start"], "2026-12-04T09:00");
    assert_eq!(events[0]["end"], "2026-12-04T09:15");
    assert_eq!(events[0]["where"], "Room 1");
    assert_eq!(events[1]["start"], "2026-12-05T14:00");

    // Jobs: flattened, lowercase states, active first; no invented start time.
    let jobs = value["jobs"]["items"].as_array().unwrap();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0]["name"], "busy-job");
    assert_eq!(jobs[0]["state"], "running");
    assert_eq!(jobs[0]["cluster"], "otter");
    assert_eq!(jobs[0]["id"], "102");
    assert_eq!(jobs[0]["since"], "");
    assert_eq!(jobs[0]["elapsed"], "01:02:03");
    assert_eq!(jobs[1]["state"], "pending");
    let clusters = value["jobs"]["clusters"].as_array().unwrap();
    assert_eq!(clusters.len(), 2);
    assert_eq!(clusters[0]["cluster"], "otter");
    assert_eq!(clusters[0]["ok"], true);
    assert_eq!(clusters[0]["running"], 1);
    assert_eq!(clusters[1]["ok"], false, "a scheduler that did not answer says so");

    // Goals: the dashboard's percentage as done/total.
    let goals = value["goals"]["items"].as_array().unwrap();
    assert_eq!(goals[0]["done"], 55);
    assert_eq!(goals[0]["total"], 100);
    assert_eq!(goals[0]["current"], "half");

    // Deadlines.
    let deadlines = value["deadlines"]["items"].as_array().unwrap();
    assert_eq!(deadlines[0]["daysLeft"], 6);
    assert_eq!(deadlines[0]["dueLabel"], "in 6 d");

    // Nothing the dashboard sent beyond the sections travelled: no snippet, no
    // account list, no health block.
    let text = value.to_string();
    for private in ["private snippet", "tailscale", "generated"] {
        assert!(!text.contains(private), "{private} must not reach a UI");
    }
}

#[tokio::test]
async fn a_section_the_dashboard_does_not_serve_is_absent() {
    // No jobs, no telos, no deadlines; mail only as a count.
    let state = json!({ "agenda": [], "mail": { "unread": 0, "items": [] } });
    let server = Server::start(vec![("/api/state", Reply::json(state)), (MAIL_PATH, Reply::status(500))]).await;
    let lab = served_lab(&server);
    lab.poll(Instant::now(), SystemTime::now()).await;

    let value = snapshot(&lab);
    assert_eq!(value["reachable"], true);
    assert_eq!(value["mail"], json!({ "unread": 0, "items": [] }), "an empty mailbox is a served section");
    for absent in ["jobs", "goals", "deadlines"] {
        assert!(value.get(absent).is_none(), "{absent} must be absent, not empty");
    }
    assert_eq!(value["calendar"], json!({ "items": [] }), "the dashboard served an empty agenda");
}

#[tokio::test]
async fn mail_falls_back_to_the_dashboards_own_list_when_the_endpoint_fails() {
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::status(500))]).await;
    let lab = served_lab(&server);
    lab.poll(Instant::now(), SystemTime::now()).await;

    let value = snapshot(&lab);
    assert_eq!(value["reachable"], true, "the dashboard answered: only its mailbox endpoint failed");
    assert_eq!(value["mail"]["unread"], 3);
    let items = value["mail"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["subject"], "Summary");
    assert_eq!(items[0]["at"], "", "the summary has no ISO time, so none is invented");
    assert_eq!(items[0]["when"], "14:13");
}

#[tokio::test]
async fn long_text_and_many_jobs_are_capped_before_they_reach_a_ui() {
    let mut jobs = Vec::new();
    for i in 0..80 {
        jobs.push(json!({ "id": i, "name": format!("job-{i}"), "state": "PENDING", "elapsed": "00:01:00" }));
    }
    let long = "x".repeat(4000);
    let state = json!({
        "agenda": [],
        "mail": { "unread": 1, "items": [] },
        "jobs": [ { "cluster": "otter", "ok": true, "jobs": jobs } ],
        "deadlines": [ { "title": format!("{long}\n\u{7}bad"), "due": "", "due_label": "", "days_left": 0, "project": "" } ]
    });
    let payload = json!({ "items": [
        { "id": 1, "account": "work", "subject": long, "from": "A <a@example.org>", "date": "2026-12-04T09:00:00Z", "is_read": false }
    ] });
    let server = Server::start(vec![("/api/state", Reply::json(state)), (MAIL_PATH, Reply::json(payload))]).await;
    let lab = served_lab(&server);
    lab.poll(Instant::now(), SystemTime::now()).await;

    let value = snapshot(&lab);
    assert_eq!(value["jobs"]["items"].as_array().unwrap().len(), 40);
    let subject = value["mail"]["items"][0]["subject"].as_str().unwrap();
    assert_eq!(subject.chars().count(), 200);
    let title = value["deadlines"]["items"][0]["title"].as_str().unwrap();
    assert_eq!(title.chars().count(), 200);
    assert!(!title.chars().any(|c| c.is_control()));
}

#[tokio::test]
async fn an_unreachable_dashboard_keeps_the_last_good_answer_and_says_when() {
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::json(mail()))]).await;
    let lab = served_lab(&server);
    let at = SystemTime::now();
    lab.poll(Instant::now(), at).await;
    let before = snapshot(&lab);
    assert_eq!(before["reachable"], true);
    assert_eq!(before["asOf"].as_str(), Some(super::time::rfc3339(at).as_str()));

    // The dashboard goes away (and stays away for the length of the test).
    drop(server);
    tokio::time::sleep(Duration::from_millis(30)).await;
    lab.poll(Instant::now(), SystemTime::now()).await;
    let after = snapshot(&lab);
    assert_eq!(after["reachable"], false);
    assert_eq!(after["asOf"], before["asOf"], "the data is marked with when it was fetched");
    for section in ["mail", "calendar", "jobs", "goals", "deadlines"] {
        assert_eq!(after[section], before[section], "{section} is not emptied by a failure");
    }

    // A failed poll is retried on the next tick after the interval, not at once.
    assert!(!lab.due(Instant::now()), "the last attempt just happened");
}

#[tokio::test]
async fn a_redirect_is_not_followed_to_another_host() {
    let elsewhere = Server::start(vec![("/api/state", Reply::json(state()))]).await;
    let redirect = Reply::redirect(&format!("{}/api/state", elsewhere.base()));
    let front = Server::start(vec![("/api/state", redirect)]).await;
    let lab = served_lab(&front);
    lab.poll(Instant::now(), SystemTime::now()).await;

    let value = snapshot(&lab);
    assert_eq!(value["reachable"], false);
    assert!(value.get("jobs").is_none());
    assert!(elsewhere.hits().is_empty(), "the client did not visit the redirect target");
}

#[tokio::test]
async fn a_dashboard_that_is_too_slow_is_a_failure() {
    let server = Server::start(vec![
        ("/api/state", Reply::slow(Duration::from_millis(400), state())),
        (MAIL_PATH, Reply::json(mail())),
    ])
    .await;
    // The production budget is five seconds; the test's own is 100 ms, so this
    // does not wait for a real timeout.
    let lab = Lab::for_test(
        Http::new(Duration::from_millis(100)),
        vec![server.base()],
        POLL,
        WINDOW,
        super::TICK,
        None,
    );
    let started = Instant::now();
    lab.poll(Instant::now(), SystemTime::now()).await;
    assert!(started.elapsed() < Duration::from_millis(350), "the answer was cut at the timeout");
    assert_eq!(snapshot(&lab)["reachable"], false);
}

// ── Polling and signals ──────────────────────────────────────────────────────

#[test]
fn the_gate_asks_only_while_a_ui_is_looking_and_then_once_a_minute() {
    let t0 = Instant::now();
    let minute = Duration::from_secs(60);
    let five = Duration::from_secs(5 * 60);
    // Nobody has asked: nothing is fetched, however long the daemon runs.
    assert!(!due_at(t0, None, None, minute, five));
    // A UI asks: the first poll happens at once.
    assert!(due_at(t0, None, Some(t0), minute, five));
    // Not again inside the minute.
    assert!(!due_at(t0 + Duration::from_secs(30), Some(t0), Some(t0 + Duration::from_secs(30)), minute, five));
    // A minute after the last poll, while the UI is still looking.
    assert!(due_at(t0 + minute, Some(t0), Some(t0 + Duration::from_secs(55)), minute, five));
    // The UI stopped: five minutes later the poller is asleep.
    assert!(!due_at(t0 + Duration::from_secs(301), Some(t0), Some(t0), minute, five));
    assert!(!due_at(t0 + Duration::from_secs(301), Some(t0 + Duration::from_secs(290)), Some(t0), minute, five));
}

#[tokio::test]
async fn an_idle_desktop_makes_no_requests() {
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::json(mail()))]).await;
    let lab = Arc::new(Lab::for_test(
        Http::new(Duration::from_millis(500)),
        vec![server.base()],
        // Short timings so the test does not sleep for minutes.
        Duration::from_millis(50),
        Duration::from_millis(200),
        Duration::from_millis(10),
        None,
    ));
    let task = tokio::spawn({
        let lab = lab.clone();
        async move { lab.run().await }
    });

    // No UI has called Snapshot: the dashboard is not touched.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(server.hits().len(), 0, "no UI asked, so nothing was fetched");

    // A UI looks: the dashboard is asked at once, then on the interval.
    let _ = lab.snapshot();
    tokio::time::sleep(Duration::from_millis(150)).await;
    let paths = server.paths();
    assert!(paths.iter().any(|path| path == "/api/state"), "{paths:?}");
    assert!(paths.iter().any(|path| path == MAIL_PATH), "{paths:?}");

    // The UI goes quiet; one window later the poller stops.
    tokio::time::sleep(Duration::from_millis(350)).await;
    let quiet = server.hits().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(server.hits().len(), quiet, "an idle desktop makes no requests");
    task.abort();
}

#[tokio::test]
async fn changed_is_emitted_when_the_snapshot_changes_and_at_most_once_a_minute() {
    let lab = test_lab();
    let t0 = Instant::now();
    // The first data after the empty snapshot a UI already saw is a change.
    lab.announce(json!({ "reachable": true, "asOf": "x" }).to_string(), t0).await;
    assert_eq!(lab.signals().len(), 1);
    // The same snapshot again is not.
    lab.announce(json!({ "reachable": true, "asOf": "x" }).to_string(), t0 + Duration::from_secs(5)).await;
    assert_eq!(lab.signals().len(), 1);
    // A change inside the minute is held, not dropped...
    lab.announce(json!({ "reachable": true, "asOf": "y" }).to_string(), t0 + Duration::from_secs(10)).await;
    assert_eq!(lab.signals().len(), 1);
    // ...and sent when the minute is up.
    lab.announce(json!({ "reachable": true, "asOf": "y" }).to_string(), t0 + Duration::from_secs(60)).await;
    assert_eq!(lab.signals().len(), 2);
    assert!(lab.signals()[1].contains("\"y\""));
}

#[tokio::test]
async fn a_first_answer_after_an_empty_snapshot_is_announced() {
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::json(mail()))]).await;
    let lab = served_lab(&server);
    assert!(lab.signals().is_empty(), "nothing has been fetched yet");
    lab.poll(Instant::now(), SystemTime::now()).await;
    assert_eq!(lab.signals().len(), 1, "the UI saw `reachable: false` and must be told it changed");
    let sent: Value = serde_json::from_str(&lab.signals()[0]).unwrap();
    assert_eq!(sent["reachable"], true);
    assert_eq!(sent["jobs"]["items"].as_array().unwrap().len(), 2);
}

// ── On a private bus ─────────────────────────────────────────────────────────

/// `Snapshot` answers and the first answer arrives as `Changed`.
///
/// Opt-in exactly as the other packages' bus tests: `COUCOUD_TEST_BUS=1` under
/// `dbus-run-session`. The default suite (README rule 4) never touches the
/// user's session bus.
#[tokio::test]
async fn the_bus_surface_answers_and_signals_the_first_answer() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let server = Server::start(vec![("/api/state", Reply::json(state())), (MAIL_PATH, Reply::json(mail()))]).await;
    let conn = crate::dbus::connect().await.expect("the daemon's connection");
    let emitter = zbus::object_server::SignalEmitter::new(&conn, crate::OBJECT_PATH).expect("an emitter");
    let lab = Arc::new(Lab::for_test(
        Http::new(Duration::from_millis(500)),
        vec![server.base()],
        POLL,
        WINDOW,
        super::TICK,
        Some(emitter),
    ));
    conn.object_server()
        .at(crate::OBJECT_PATH, super::iface::Lab1::new(lab.clone()))
        .await
        .expect("serve Lab1");
    let destination = conn.unique_name().expect("a unique name").to_string();
    let proxy = zbus::Proxy::new(&conn, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Lab1")
        .await
        .expect("the proxy");

    let empty: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    assert_eq!(empty, r#"{"reachable":false,"asOf":null}"#);
    let mut changed = proxy.receive_signal("Changed").await.expect("the signal");

    // The UI asked; the poller's first answer is now a change.
    lab.poll(Instant::now(), SystemTime::now()).await;
    let sent = next_changed(&mut changed).await.expect("a Changed signal");
    let sent: Value = serde_json::from_str(&sent).expect("snapshot JSON");
    assert_eq!(sent["reachable"], true);
    assert_eq!(sent["mail"]["unread"], 3);

    let snapshot: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    let snapshot: Value = serde_json::from_str(&snapshot).expect("snapshot JSON");
    assert_eq!(snapshot["calendar"]["items"][0]["title"], "Stand-up");
}

async fn next_changed(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<String> {
    use zbus::export::futures_core::Stream;
    let next = std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx));
    let message = tokio::time::timeout(Duration::from_secs(3), next).await.ok()??;
    message.body().deserialize::<String>().ok()
}
