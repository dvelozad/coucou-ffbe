//! The whole integrations path: fake `gh` and `kdeconnect-cli` scripts on a
//! throwaway PATH, a throwaway HOME they write their calls into, synthetic JSON,
//! a canned KDE Connect bus, the caps, both "not available" paths, the poll
//! gate, the signal, `OpenUrl` and `Ping`.
//!
//! Nothing here touches the real GitHub account, the real phone, the user's
//! PATH or the user's session bus (the one bus test is opt-in, exactly as the
//! other packages': `COUCOUD_TEST_BUS=1` under `dbus-run-session`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cmd::Programs;
use super::phone::{Bus, Look, Looking};
use super::{text, Integrations, Timings};

// ── A scratch directory of fake tools ───────────────────────────────────────

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fake {
    dir: PathBuf,
}

impl Fake {
    fn new() -> Fake {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("coucou-integrations-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Fake { dir }
    }

    /// A fake program: `#!/bin/sh` plus `body`, executable.
    fn script(&self, name: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}")).expect("write the fake tool");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    fn file(&self, name: &str, value: &Value) {
        std::fs::write(self.dir.join(name), value.to_string()).expect("write a fixture");
    }

    fn text_file(&self, name: &str, body: &str) {
        std::fs::write(self.dir.join(name), body).expect("write a fixture");
    }

    fn programs(&self) -> Programs {
        Programs::in_dir(&self.dir)
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn count(&self, prefix: &str) -> usize {
        self.calls().iter().filter(|call| call.starts_with(prefix)).count()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The calls a fake has logged so far, waiting a moment for a detached child.
async fn wait_calls(fake: &Fake, at_least: usize) -> Vec<String> {
    for _ in 0..100 {
        let calls = fake.calls();
        if calls.len() >= at_least {
            return calls;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    fake.calls()
}

/// A `gh` that answers the four reads from files and logs every call.
const GH: &str = r#"
printf 'gh %s\n' "$*" >> "$HOME/calls.log"
case "$1 $2" in
  "api user") printf 'octocat\n' ;;
  "search prs") cat "$HOME/review.json" 2>/dev/null ;;
  "api graphql") cat "$HOME/prs.json" 2>/dev/null ;;
  "api notifications?per_page=100") cat "$HOME/notifications.json" 2>/dev/null ;;
  *) printf 'unexpected: %s\n' "$*" >&2; exit 1 ;;
esac
"#;

/// A `kdeconnect-cli` that lists the devices in a file and reports a ping.
const KDE: &str = r#"
printf 'kdeconnect-cli %s\n' "$*" >> "$HOME/calls.log"
case "$1" in
  "-l") cat "$HOME/devices.txt" 2>/dev/null ;;
  "--ping") printf 'Ping sent\n' ;;
  *) exit 1 ;;
esac
"#;

/// What KDE Connect's D-Bus would say, without a phone.
struct Phones {
    paired: bool,
    reachable: bool,
    battery: Option<u8>,
}

impl Bus for Phones {
    fn look<'a>(&'a self, _id: &'a str) -> Looking<'a> {
        Box::pin(async move {
            Look { paired: Some(self.paired), reachable: Some(self.reachable), battery: self.battery }
        })
    }
}

fn quick() -> Timings {
    Timings {
        gh_interval: Duration::from_secs(5 * 60),
        gh_window: Duration::from_secs(10 * 60),
        phone_interval: Duration::from_secs(60),
        phone_window: Duration::from_secs(10 * 60),
        tick: Duration::from_secs(5),
    }
}

fn review(node: Value) -> Value {
    let mut base = json!({
        "number": 12,
        "title": "Fix the thing",
        "url": "https://github.com/owner/repo/pull/12",
        "updatedAt": "2026-12-04T09:00:00Z",
        "author": { "login": "ada" },
        "repository": { "nameWithOwner": "owner/repo" },
    });
    if let (Some(map), Some(extra)) = (base.as_object_mut(), node.as_object()) {
        map.extend(extra.clone());
    }
    base
}

fn mine(node: Value) -> Value {
    let mut base = json!({
        "number": 21,
        "title": "My change",
        "url": "https://github.com/me/proj/pull/21",
        "updatedAt": "2026-12-04T08:00:00Z",
        "reviewDecision": "APPROVED",
        "repository": { "nameWithOwner": "me/proj" },
        "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "SUCCESS" } } } ] },
    });
    if let (Some(map), Some(extra)) = (base.as_object_mut(), node.as_object()) {
        map.extend(extra.clone());
    }
    base
}

fn served(fake: &Fake, devices: &str) -> Integrations {
    fake.script("gh", GH);
    fake.script("kdeconnect-cli", KDE);
    fake.text_file("devices.txt", devices);
    Integrations::for_test(
        fake.programs(),
        Some(Box::new(Phones { paired: true, reachable: true, battery: Some(80) })),
        quick(),
        None,
    )
}

// ── The snapshot ────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_snapshot_has_the_contracts_shape() {
    let fake = Fake::new();
    fake.file(
        "review.json",
        &json!([review(json!({ "number": 12 })), review(json!({
            "number": 9, "title": "Older", "updatedAt": "2026-12-03T09:00:00Z",
            "url": "http://example.com/not-github"
        }))]),
    );
    fake.file(
        "prs.json",
        &json!({ "data": { "search": { "nodes": [
            mine(json!({})),
            mine(json!({
                "number": 22, "title": "Red", "reviewDecision": "CHANGES_REQUESTED",
                "updatedAt": "2026-12-04T09:30:00Z",
                "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "FAILURE" } } } ] }
            })),
            mine(json!({
                "number": 23, "title": "Waiting", "reviewDecision": null,
                "updatedAt": "2026-12-04T09:10:00Z",
                "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "PENDING" } } } ] }
            })),
            mine(json!({
                "number": 24, "title": "No checks", "reviewDecision": null,
                "updatedAt": "2026-12-04T09:05:00Z",
                "commits": { "nodes": [ { "commit": { "statusCheckRollup": null } } ] }
            }))
        ] } } }),
    );
    fake.file("notifications.json", &json!([{"id": "1"}, {"id": "2"}, {"id": "3"}]));
    let app = served(&fake, "abcdef0123456789 Pixel 7\n0123456789abcdef: Tablet\n");
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["github", "phone"]);
    assert_eq!(app.signals().len(), 1, "the first answer is announced");

    let github = &value["github"];
    let keys: Vec<&str> = github.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["available", "why", "login", "reviewRequests", "myPullRequests", "notifications", "asOf"]
    );
    assert_eq!(github["available"], true);
    assert_eq!(github["why"], "");
    assert_eq!(github["login"], "octocat");
    assert_eq!(github["notifications"], 3);
    assert!(github["asOf"].as_str().unwrap().ends_with('Z'));

    // Review requests: newest first, and only a GitHub link survives.
    let requests = github["reviewRequests"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    let keys: Vec<&str> = requests[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["repo", "number", "title", "author", "url", "updatedAt"]);
    assert_eq!(requests[0]["repo"], "owner/repo");
    assert_eq!(requests[0]["number"], 12);
    assert_eq!(requests[0]["author"], "ada");
    assert_eq!(requests[1]["number"], 9, "newest first");
    assert_eq!(requests[1]["url"], "", "a link that is not GitHub is dropped");

    // The user's own: check state and review decision as the contract names them.
    let prs = github["myPullRequests"].as_array().unwrap();
    assert_eq!(prs.len(), 4);
    let keys: Vec<&str> = prs[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["repo", "number", "title", "checks", "reviewDecision", "url", "updatedAt"]);
    assert_eq!(prs[0]["number"], 22, "newest first");
    assert_eq!(prs[0]["checks"], "failing");
    assert_eq!(prs[0]["reviewDecision"], "changes_requested");
    assert_eq!(prs[1]["checks"], "pending");
    assert_eq!(prs[1]["reviewDecision"], "");
    assert_eq!(prs[2]["checks"], "none");
    assert_eq!(prs[3]["checks"], "passing");
    assert_eq!(prs[3]["reviewDecision"], "approved");

    // The phone: the CLI's list, the bus's three fields.
    let phone = &value["phone"];
    let keys: Vec<&str> = phone.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["available", "why", "devices", "asOf"]);
    assert_eq!(phone["available"], true);
    let devices = phone["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 2);
    let keys: Vec<&str> = devices[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["id", "name", "reachable", "paired", "battery"]);
    assert_eq!(devices[0]["id"], "abcdef0123456789");
    assert_eq!(devices[0]["name"], "Pixel 7");
    assert_eq!(devices[0]["paired"], true);
    assert_eq!(devices[0]["reachable"], true);
    assert_eq!(devices[0]["battery"], 80);
    assert_eq!(devices[1]["name"], "Tablet", "a colon between id and name reads too");

    // What was asked, and how: read-only commands, the cap, and no write.
    let calls = fake.calls();
    assert!(calls.iter().any(|call| call == "gh api user --jq .login"), "{calls:?}");
    let search = calls
        .iter()
        .find(|call| call.starts_with("gh search prs"))
        .expect("a search call");
    assert!(search.contains("--review-requested @me"), "{search}");
    assert!(search.contains("--state open"), "{search}");
    assert!(search.contains("--limit 30"), "{search}");
    assert!(search.contains("--json repository,number,title,author,url,updatedAt"), "{search}");
    assert_eq!(fake.count("gh api graphql"), 1);
    assert_eq!(fake.count("gh api notifications?per_page=100"), 1);
    assert_eq!(fake.count("kdeconnect-cli -l --id-name-only"), 1);
    assert_eq!(fake.count("kdeconnect-cli --ping"), 0, "a read never pings");
}

#[tokio::test]
async fn long_text_and_many_rows_are_capped_before_a_ui_sees_them() {
    let fake = Fake::new();
    let long = format!("{}\u{7}\u{1b}[2J", "x".repeat(4000));
    let rows: Vec<Value> = (0..40)
        .map(|i| {
            review(json!({
                "number": i + 1,
                "title": long,
                "updatedAt": format!("2026-12-04T09:{:02}:00Z", i),
            }))
        })
        .collect();
    fake.file("review.json", &Value::Array(rows));
    let prs: Vec<Value> = (0..40).map(|i| mine(json!({ "number": i + 1 }))).collect();
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": prs } } }));
    fake.file("notifications.json", &json!([]));
    let app = served(&fake, &format!("abcdef0123456789 {long}\n"));
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    let requests = value["github"]["reviewRequests"].as_array().unwrap();
    assert_eq!(requests.len(), 30, "the brief's cap");
    let title = requests[0]["title"].as_str().unwrap();
    assert_eq!(title.chars().count(), text::MAX_TITLE);
    assert!(!title.chars().any(char::is_control));
    assert_eq!(value["github"]["myPullRequests"].as_array().unwrap().len(), 30);
    let name = value["phone"]["devices"][0]["name"].as_str().unwrap();
    assert_eq!(name.chars().count(), text::MAX_DEVICE);
    assert!(!name.chars().any(char::is_control));
}

#[tokio::test]
async fn an_empty_answer_is_an_empty_list_not_an_unavailable_section() {
    let fake = Fake::new();
    fake.file("review.json", &json!([]));
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [] } } }));
    fake.file("notifications.json", &json!([]));
    let app = served(&fake, "");
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    assert_eq!(value["github"]["available"], true);
    assert_eq!(value["github"]["reviewRequests"], json!([]));
    assert_eq!(value["github"]["myPullRequests"], json!([]));
    assert_eq!(value["github"]["notifications"], 0);
    assert_eq!(value["phone"]["available"], true);
    assert_eq!(value["phone"]["devices"], json!([]), "no phone paired is not a failure");
}

// ── When a tool is missing, logged out or failing ───────────────────────────

#[tokio::test]
async fn a_missing_tool_is_said_and_never_invented() {
    let fake = Fake::new();
    let app = Integrations::for_test(fake.programs(), None, quick(), None);
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    assert_eq!(value["github"]["available"], false);
    assert_eq!(value["github"]["why"], "gh is not installed");
    assert!(value["github"]["reviewRequests"].is_null());
    assert!(value["github"]["myPullRequests"].is_null());
    assert!(value["github"]["notifications"].is_null(), "no invented number");
    assert_eq!(value["github"]["login"], "");
    assert_eq!(value["phone"]["available"], false);
    assert_eq!(value["phone"]["why"], "kdeconnect-cli is not installed");
    assert_eq!(value["phone"]["devices"], json!([]));
}

#[tokio::test]
async fn not_being_logged_in_is_said_plainly_and_nothing_is_read() {
    let fake = Fake::new();
    fake.script(
        "gh",
        r#"
printf 'gh %s\n' "$*" >> "$HOME/calls.log"
printf 'To get started with GitHub CLI, please run:  gh auth login\n' >&2
exit 4
"#,
    );
    let app = Integrations::for_test(fake.programs(), None, quick(), None);
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    assert_eq!(value["github"]["available"], false);
    assert_eq!(value["github"]["why"], "gh is not logged in");
    assert!(value["github"]["notifications"].is_null());
    assert_eq!(fake.count("gh "), 1, "the login check is the only call");
}

#[tokio::test]
async fn a_list_that_could_not_be_read_is_null_and_the_rest_still_travels() {
    let fake = Fake::new();
    fake.script(
        "gh",
        r#"
printf 'gh %s\n' "$*" >> "$HOME/calls.log"
case "$1 $2" in
  "api user") printf 'octocat\n' ;;
  "search prs") printf 'HTTP 502\n' >&2; exit 1 ;;
  "api graphql") cat "$HOME/prs.json" 2>/dev/null ;;
  "api notifications?per_page=100") cat "$HOME/notifications.json" 2>/dev/null ;;
esac
"#,
    );
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [ mine(json!({})) ] } } }));
    fake.file("notifications.json", &json!([{}]));
    let app = Integrations::for_test(fake.programs(), None, quick(), None);
    app.snapshot();
    app.refresh().await;

    let value = app.snapshot_value();
    assert_eq!(value["github"]["available"], true);
    assert_eq!(value["github"]["login"], "octocat");
    assert!(value["github"]["reviewRequests"].is_null(), "null, not []");
    assert_eq!(value["github"]["why"], "gh search prs failed");
    assert_eq!(value["github"]["myPullRequests"].as_array().unwrap().len(), 1);
    assert_eq!(value["github"]["notifications"], 1);

    // An answer that is not JSON is a failure too, not an empty list.
    let fake = Fake::new();
    fake.script(
        "gh",
        "printf 'gh %s\\n' \"$*\" >> \"$HOME/calls.log\"\n\
         case \"$1 $2\" in\n  \"api user\") printf 'octocat\\n' ;;\n  *) printf 'not json' ;;\n esac\n",
    );
    let app = Integrations::for_test(fake.programs(), None, quick(), None);
    app.snapshot();
    app.refresh().await;
    let value = app.snapshot_value();
    assert!(value["github"]["reviewRequests"].is_null());
    assert!(value["github"]["myPullRequests"].is_null());
    assert!(value["github"]["notifications"].is_null());
}

#[tokio::test]
async fn a_tool_that_hangs_is_cut_at_its_limit() {
    let fake = Fake::new();
    fake.script("gh", "exec sleep 5\n");
    let mut programs = fake.programs();
    programs.limit = Duration::from_millis(150);
    let app = Integrations::for_test(programs, None, quick(), None);
    app.snapshot();
    let started = Instant::now();
    app.refresh().await;
    assert!(started.elapsed() < Duration::from_secs(2), "the command was cut at its limit");
    let value = app.snapshot_value();
    assert_eq!(value["github"]["available"], false);
    assert_eq!(value["github"]["why"], "gh did not answer in time");
}

// ── Polling and the signal ──────────────────────────────────────────────────

#[tokio::test]
async fn an_idle_desktop_asks_nothing_and_a_page_wakes_the_round() {
    let fake = Fake::new();
    fake.script("gh", GH);
    fake.script("kdeconnect-cli", KDE);
    fake.file("review.json", &json!([]));
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [] } } }));
    fake.file("notifications.json", &json!([]));
    fake.text_file("devices.txt", "");
    let app = Integrations::for_test(
        fake.programs(),
        Some(Box::new(Phones { paired: true, reachable: true, battery: None })),
        Timings {
            gh_interval: Duration::from_millis(50),
            gh_window: Duration::from_millis(200),
            phone_interval: Duration::from_millis(50),
            phone_window: Duration::from_millis(200),
            tick: Duration::from_millis(10),
        },
        None,
    );
    let app = std::sync::Arc::new(app);
    let task = tokio::spawn({
        let app = app.clone();
        async move { app.run().await }
    });

    // No page has asked: neither tool is run.
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(fake.calls().len(), 0, "an idle desktop asks nothing");

    // A page opens: a round at once, then on the interval.
    app.snapshot();
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(fake.count("gh api user") >= 1);
    assert!(fake.count("kdeconnect-cli -l") >= 1);
    assert!(app.snapshot_value().get("github").is_some());

    // The page closes; one window later nothing is asked, even on the interval.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let quiet = fake.calls().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.calls().len(), quiet, "a closed page stops asking");
    task.abort();
}

#[tokio::test]
async fn changed_is_sent_on_a_change_and_at_most_once_a_minute() {
    let app = Integrations::for_test(Programs::in_dir(&PathBuf::from("/nonexistent")), None, quick(), None);
    let t0 = Instant::now();
    app.announce(json!({ "github": { "available": true } }).to_string(), t0).await;
    assert_eq!(app.signals().len(), 1, "the first answer after the empty snapshot is a change");
    let same = json!({ "github": { "available": true } }).to_string();
    app.announce(same, t0 + Duration::from_secs(5)).await;
    assert_eq!(app.signals().len(), 1, "an identical snapshot is not a change");
    // A change inside the minute is held, not dropped...
    let changed = json!({ "github": { "available": false } }).to_string();
    app.announce(changed.clone(), t0 + Duration::from_secs(10)).await;
    assert_eq!(app.signals().len(), 1);
    // ...and goes out when the minute is up.
    app.announce(changed, t0 + Duration::from_secs(60)).await;
    assert_eq!(app.signals().len(), 2);
    assert!(app.signals()[1].contains("\"available\":false"));
}

// ── The two writes ──────────────────────────────────────────────────────────

#[tokio::test]
async fn openurl_starts_xdg_open_with_one_github_link_and_nothing_else() {
    let fake = Fake::new();
    fake.script("xdg-open", "printf 'xdg-open %s\\n' \"$*\" >> \"$HOME/calls.log\"\n");
    let app = Integrations::for_test(fake.programs(), None, quick(), None);

    assert!(app.open_url("https://github.com/owner/repo/pull/12").await);
    // Detached: the answer comes back before the viewer has run.
    let calls = wait_calls(&fake, 1).await;
    assert_eq!(calls, vec!["xdg-open https://github.com/owner/repo/pull/12"]);
    assert!(!app.open_url("https://example.com/owner/repo/pull/12").await);
    assert!(!app.open_url("https://github.com/").await);
    assert!(!app.open_url("file:///etc/passwd").await);
    assert_eq!(fake.calls().len(), 1, "a refused URL starts nothing");

    // A desktop without xdg-open answers false rather than raising.
    let bare = Fake::new();
    let app = Integrations::for_test(bare.programs(), None, quick(), None);
    assert!(!app.open_url("https://github.com/owner/repo/pull/1").await);
}

#[tokio::test]
async fn ping_goes_only_to_a_paired_device_the_last_read_saw() {
    let fake = Fake::new();
    fake.file("review.json", &json!([]));
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [] } } }));
    fake.file("notifications.json", &json!([]));
    let app = served(&fake, "abcdef0123456789 Pixel 7\n0123456789abcdef Tablet\n");
    app.snapshot();
    app.refresh().await;

    assert!(app.ping("abcdef0123456789").await.expect("a known device"));
    assert_eq!(
        fake.calls().iter().filter(|call| call.starts_with("kdeconnect-cli --ping")).count(),
        1
    );
    let ping = fake
        .calls()
        .into_iter()
        .find(|call| call.starts_with("kdeconnect-cli --ping"))
        .expect("the ping");
    assert!(ping.contains("-d abcdef0123456789"), "{ping}");
    assert!(ping.contains("--ping-msg"), "{ping}");
    // Not a device, not this desktop's, not an option, not a path.
    assert!(!app.ping("ffffffffffffffff").await.expect("unknown, not an error"));
    assert!(matches!(app.ping("--shutdown").await, Err(super::Failure::Invalid(_))));
    assert!(matches!(app.ping("../../x").await, Err(super::Failure::Invalid(_))));
    assert_eq!(fake.count("kdeconnect-cli --ping"), 1, "only the one real ping ran");

    // A device that is not paired is not pinged.
    let fake = Fake::new();
    fake.file("review.json", &json!([]));
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [] } } }));
    fake.file("notifications.json", &json!([]));
    let app = Integrations::for_test(
        fake.programs(),
        Some(Box::new(Phones { paired: false, reachable: true, battery: None })),
        quick(),
        None,
    );
    app.snapshot();
    app.refresh().await;
    assert!(!app.ping("abcdef0123456789").await.expect("known but unpaired"));
    assert_eq!(fake.count("kdeconnect-cli --ping"), 0);
}

// ── On a private bus ────────────────────────────────────────────────────────

struct FakeDevice {
    paired: bool,
    reachable: bool,
}

#[zbus::interface(name = "org.kde.kdeconnect.Device")]
impl FakeDevice {
    // The real service's members are camelCase; zbus would PascalCase a name it
    // derived itself, which is why they are written here.
    #[zbus(property, name = "isPaired")]
    fn is_paired(&self) -> bool {
        self.paired
    }

    #[zbus(property, name = "isReachable")]
    fn is_reachable(&self) -> bool {
        self.reachable
    }
}

struct FakeBattery(i32);

#[zbus::interface(name = "org.kde.kdeconnect.device.battery")]
impl FakeBattery {
    #[zbus(property, name = "charge")]
    fn charge(&self) -> i32 {
        self.0
    }
}

/// `Snapshot` answers, the first answer arrives as `Changed`, and the three
/// phone fields come from a (fake) KDE Connect service on the same bus.
///
/// Opt-in exactly as the other packages' bus tests: `COUCOUD_TEST_BUS=1` under
/// `dbus-run-session`. The default suite never touches the user's session bus.
#[tokio::test]
async fn the_bus_surface_answers_and_reads_kde_connect() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let fake = Fake::new();
    fake.script("gh", GH);
    fake.script("kdeconnect-cli", KDE);
    fake.file("review.json", &json!([review(json!({}))]));
    fake.file("prs.json", &json!({ "data": { "search": { "nodes": [ mine(json!({})) ] } } }));
    fake.file("notifications.json", &json!([{}]));
    fake.text_file("devices.txt", "abcdef0123456789 Pixel 7\n");

    let conn = crate::dbus::connect().await.expect("the daemon's connection");
    let device = "/modules/kdeconnect/devices/abcdef0123456789";
    conn.object_server()
        .at(device, FakeDevice { paired: true, reachable: false })
        .await
        .expect("serve the device");
    conn.object_server()
        .at(format!("{device}/battery"), FakeBattery(77))
        .await
        .expect("serve the battery");
    let service = conn.unique_name().expect("a unique name").to_string();

    let emitter = zbus::object_server::SignalEmitter::new(&conn, crate::OBJECT_PATH).expect("an emitter");
    let app = std::sync::Arc::new(Integrations::for_test(
        fake.programs(),
        Some(Box::new(super::phone::KdeBus::new(conn.clone(), &service))),
        quick(),
        Some(emitter),
    ));
    conn.object_server()
        .at(crate::OBJECT_PATH, super::iface::Integrations1::new(app.clone()))
        .await
        .expect("serve Integrations1");
    let proxy = zbus::Proxy::new(&conn, service.as_str(), crate::OBJECT_PATH, "org.coucou.Integrations1")
        .await
        .expect("the proxy");

    let empty: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    assert_eq!(empty, "{}");
    let mut changed = proxy.receive_signal("Changed").await.expect("the signal");

    app.refresh().await;
    let sent = next_changed(&mut changed).await.expect("a Changed signal");
    let sent: Value = serde_json::from_str(&sent).expect("snapshot JSON");
    assert_eq!(sent["github"]["login"], "octocat");
    assert_eq!(sent["phone"]["devices"][0]["paired"], true);
    assert_eq!(sent["phone"]["devices"][0]["reachable"], false);
    assert_eq!(sent["phone"]["devices"][0]["battery"], 77);

    let snapshot: String = proxy.call("Snapshot", &()).await.expect("Snapshot");
    let snapshot: Value = serde_json::from_str(&snapshot).expect("snapshot JSON");
    assert_eq!(snapshot, sent, "Snapshot and Changed carry the same object");
}

async fn next_changed(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<String> {
    use zbus::export::futures_core::Stream;
    let next = std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx));
    let message = tokio::time::timeout(Duration::from_secs(3), next).await.ok()??;
    message.body().deserialize::<String>().ok()
}
