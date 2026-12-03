//! The whole path against a throwaway home: preview, apply, the status flip,
//! remove, and the file returned to its original bytes — for every shipped
//! harness, plus the cases where writing would be wrong.
//!
//! Every test here writes only inside its own `Home`, and sets `COUCOUD_TEST`
//! first: from then on the installer refuses any path under the account's real
//! home, so a fixture that slipped back to the real one fails instead of
//! writing there.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Once};

use serde_json::{json, Value};

use super::install;
use super::registry::{Entry, Registry};
use super::{status, Failure, Harnesses};

/// The brief's rule: tests point HOME at a throwaway directory and say so, so
/// the installer can refuse the real home if one of them ever forgets.
fn test_mode() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| std::env::set_var("COUCOUD_TEST", "1"));
}

/// A throwaway home, removed afterwards.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-harnesses-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a throwaway home");
        Home { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn entry(&self, id: &str) -> Entry {
        registry(self)
            .get(id)
            .unwrap_or_else(|| panic!("{id} is in the shipped registry"))
            .clone()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn registry(home: &Home) -> Registry {
    Registry::load(home.path(), &home.path().join(".config/coucou/harnesses.toml"))
}

/// Writes `value` the way the safe writer writes it (pretty, one trailing
/// newline) and returns the bytes, so "back to its original bytes" is a real
/// comparison rather than a parsed one.
fn write_json(path: &Path, value: &Value) -> Vec<u8> {
    let mut text = serde_json::to_string_pretty(value).expect("a JSON value");
    text.push('\n');
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("parent directory");
    }
    std::fs::write(path, text.as_bytes()).expect("fixture");
    text.into_bytes()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).expect("the file is there")).expect("valid JSON")
}

fn orca() -> Value {
    json!({ "matcher": "Bash", "hooks": [{ "type": "command", "command": "orca-hook --permission-request" }] })
}

/// What each shipped harness's config holds before Coucou arrives. Synthetic:
/// one other tool's hook and enough other keys to notice a careless rewrite.
fn fixture(id: &str) -> Option<Value> {
    match id {
        "claude" | "fcc-claude" | "claude-omni" => Some(json!({
            "model": "opus",
            "statusLine": { "type": "command", "command": "/usr/local/bin/my-statusline" },
            "hooks": { "PermissionRequest": [orca()] },
            "permissions": { "allow": ["Bash(echo:*)"] },
        })),
        "codex" => Some(json!({ "trusted": true, "hooks": { "PermissionRequest": [orca()] } })),
        "opencode" => None, // Coucou's own plugin file: it does not exist yet.
        "agy" => Some(json!({ "orca": { "PreToolUse": [{ "command": "orca-hook" }] } })),
        "gemini" => Some(json!({
            "theme": "dark",
            "hooks": { "BeforeTool": [{ "matcher": "*", "hooks": [{ "type": "command", "command": "orca-hook" }] }] },
        })),
        other => panic!("no fixture for {other}"),
    }
}

fn assert_plan(plan: &Value, id: &str, home: &Path, target: &Path) {
    assert_eq!(plan["harness"], id);
    let files = plan["files"].as_array().unwrap_or_else(|| panic!("{id}: files"));
    let shown = files[0]["path"].as_str().unwrap_or_default();
    let expected = format!("~/{}", target.strip_prefix(home).expect("under the fixture home").display());
    assert_eq!(shown, expected, "{id}: the plan names the entry's own config file");
    assert!(
        plan["fingerprint"].as_str().is_some_and(|print| !print.is_empty()),
        "{id}: a fingerprint"
    );
    let relay = plan["relay"]["path"].as_str().unwrap_or_default();
    assert!(relay.ends_with("coucou/bin/coucou-hook"), "{id}: the relay is {relay}");
    assert!(plan["keeps"].is_array(), "{id}: keeps");
}

fn round_trip(id: &str) {
    test_mode();
    let home = Home::new();
    let entry = home.entry(id);
    let target = install::files(&entry).first().cloned().expect("a target file");
    let original = fixture(id).map(|value| write_json(&target, &value));

    assert_eq!(status::of(&entry).hooks, "missing", "{id}: nothing installed yet");

    let plan = install::preview(&entry, true, home.path()).expect("preview install");
    assert_plan(&plan, id, home.path(), &target);
    assert!(
        plan["files"][0]["diff"].as_str().unwrap_or_default().contains("coucou-hook"),
        "{id}: the diff shows the relay: {plan}"
    );

    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    let applied = install::apply(&entry, true, &fingerprint, home.path()).expect("apply install");
    assert_eq!(applied["applied"], true, "{id}");
    assert!(target.exists(), "{id}: the config is there");

    assert_eq!(status::of(&entry).hooks, "installed", "{id}: the status flips");
    let quiet = install::preview(&entry, true, home.path()).expect("preview again");
    assert_eq!(quiet["files"][0]["diff"], "No change.", "{id}: a second install is a no-op");

    let plan = install::preview(&entry, false, home.path()).expect("preview remove");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, false, &fingerprint, home.path()).expect("apply remove");
    assert_eq!(status::of(&entry).hooks, "missing", "{id}: removed");

    match original {
        Some(bytes) => {
            let now = std::fs::read(&target).expect("the file is still there");
            assert_eq!(now, bytes, "{id}: the file is back to its original bytes");
        }
        None => assert!(!target.exists(), "{id}: the plugin file is gone"),
    }
}

#[test]
fn every_shipped_harness_installs_and_removes_cleanly() {
    for id in ["claude", "fcc-claude", "claude-omni", "codex", "opencode", "agy", "gemini"] {
        round_trip(id);
    }
}

#[test]
fn a_foreign_permission_hook_and_a_status_line_survive_both_ways() {
    test_mode();
    let home = Home::new();
    let entry = home.entry("claude");
    let target = install::files(&entry)[0].clone();
    let original = write_json(&target, &fixture("claude").expect("the Claude fixture"));
    assert!(String::from_utf8_lossy(&original).contains("orca-hook"));

    let plan = install::preview(&entry, true, home.path()).expect("preview");
    assert_eq!(plan["keeps"], json!(["orca-hook on PermissionRequest"]), "{plan}");
    assert_eq!(status::of(&entry).other_hooks, vec!["orca-hook".to_string()]);

    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, true, &fingerprint, home.path()).expect("apply");

    let installed = read_json(&target);
    assert_eq!(installed["statusLine"]["command"], "/usr/local/bin/my-statusline");
    assert_eq!(installed["permissions"]["allow"][0], "Bash(echo:*)");
    assert_eq!(installed["model"], "opus");
    let permission = installed["hooks"]["PermissionRequest"].as_array().expect("a list");
    assert_eq!(permission[0], orca(), "the other tool's group is first, untouched");
    assert!(
        serde_json::to_string(&permission[1]).unwrap_or_default().contains("coucou-hook"),
        "ours is added after it"
    );

    let plan = install::preview(&entry, false, home.path()).expect("preview remove");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, false, &fingerprint, home.path()).expect("apply remove");
    assert_eq!(std::fs::read(&target).expect("read"), original, "byte for byte");
}

#[test]
fn the_fcc_and_omni_variants_write_their_own_settings_files() {
    test_mode();
    let home = Home::new();
    let app = Harnesses::in_home(home.path());
    for (id, dir) in [("claude", "~/.claude"), ("fcc-claude", "~/.claude-fcc"), ("claude-omni", "~/.claude-omni")] {
        let plan: Value = app.preview(id, true).expect("preview");
        assert_eq!(plan["files"][0]["path"], format!("{dir}/settings.json"), "{id}");
        assert_eq!(plan["harness"], id);
    }
    // The variant's file is written; the plain harness's is not.
    let fcc = home.entry("fcc-claude");
    let plan: Value = app.preview("fcc-claude", true).expect("preview");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    app.apply("fcc-claude", true, &fingerprint).expect("apply");
    assert!(install::files(&fcc)[0].exists());
    assert!(!home.path().join(".claude/settings.json").exists(), "the daemon's own environment is untouched");
}

#[test]
fn a_config_that_moved_after_the_preview_is_refused() {
    test_mode();
    let home = Home::new();
    let entry = home.entry("codex");
    let target = install::files(&entry)[0].clone();
    write_json(&target, &fixture("codex").expect("the Codex fixture"));

    let plan = install::preview(&entry, true, home.path()).expect("preview");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    let edited = b"{\"someone\":\"else\"}\n";
    std::fs::write(&target, edited).expect("another program writes");

    match install::apply(&entry, true, &fingerprint, home.path()) {
        Err(Failure::Stale(_)) => {}
        other => panic!("expected Stale, got {other:?}"),
    }
    assert_eq!(std::fs::read(&target).expect("read"), edited, "the other program's bytes stay");
}

#[test]
fn a_relay_path_that_moved_reads_as_outdated() {
    test_mode();
    let home = Home::new();
    let entry = home.entry("claude");
    let target = install::files(&entry)[0].clone();
    write_json(&target, &fixture("claude").expect("fixture"));

    let plan = install::preview(&entry, true, home.path()).expect("preview");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, true, &fingerprint, home.path()).expect("apply");

    // An older Coucou wrote another relay path: the entries are there but not
    // what this build would write.
    let mut value = read_json(&target);
    let ours = value["hooks"]["Stop"][0]["hooks"][0]["command"]
        .as_str()
        .expect("our Stop entry")
        .to_string();
    value["hooks"]["Stop"][0]["hooks"][0]["command"] = json!(ours.replace("coucou-hook", "").replace('/', "/old/"));
    write_json(&target, &value);
    assert_eq!(status::of(&entry).hooks, "outdated");
}

#[test]
fn a_plugin_file_someone_else_wrote_is_refused_and_left_alone() {
    test_mode();
    let home = Home::new();
    let entry = home.entry("opencode");
    let target = install::files(&entry)[0].clone();
    let foreign = b"// my own plugin, not Coucou's\n";
    std::fs::create_dir_all(target.parent().expect("plugins")).expect("dirs");
    std::fs::write(&target, foreign).expect("someone else's file");

    let status = status::of(&entry);
    assert_eq!(status.hooks, "unsupported");
    assert!(status.error.as_deref().unwrap_or_default().contains("was not written by Coucou"));
    assert!(matches!(install::preview(&entry, true, home.path()), Err(Failure::Invalid(_))));
    assert_eq!(std::fs::read(&target).expect("read"), foreign);
}

#[test]
fn a_config_file_created_by_coucou_is_left_as_an_empty_object() {
    // Upstream's installer behaves this way for JSON configs: it empties the
    // file rather than deleting one it did not find. The removal promise is
    // "Coucou's entries are gone", not "the file disappears".
    test_mode();
    let home = Home::new();
    let entry = home.entry("claude");
    let target = install::files(&entry)[0].clone();
    assert!(!target.exists());

    let plan = install::preview(&entry, true, home.path()).expect("preview");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, true, &fingerprint, home.path()).expect("apply");
    let plan = install::preview(&entry, false, home.path()).expect("preview remove");
    let fingerprint = plan["fingerprint"].as_str().expect("fingerprint").to_string();
    install::apply(&entry, false, &fingerprint, home.path()).expect("apply remove");
    assert_eq!(std::fs::read_to_string(&target).expect("read"), "{}\n");
    assert_eq!(status::of(&entry).hooks, "missing");
}

#[test]
fn list_is_the_contracts_array() {
    let home = Home::new();
    let app = Harnesses::in_home(home.path());
    let rows: Vec<Value> = serde_json::from_str(&app.list()).expect("a JSON array");
    let ids: Vec<&str> = rows.iter().map(|row| row["id"].as_str().unwrap_or_default()).collect();
    assert_eq!(ids, ["claude", "fcc-claude", "claude-omni", "codex", "opencode", "agy", "gemini"]);
    for row in &rows {
        for key in ["kind", "label", "hooks", "approvals", "configDir"] {
            assert!(row[key].is_string(), "{key} is a string in {row}");
        }
        assert!(row["installed"].is_boolean());
        assert!(row["otherHooks"].is_array());
        assert!(
            ["installed", "missing", "outdated", "unsupported"].contains(&row["hooks"].as_str().unwrap_or("?")),
            "{row}"
        );
        assert!(["full", "shell-only", "status-only"].contains(&row["approvals"].as_str().unwrap_or("?")));
        assert!(row.get("error").is_none(), "a clean home has nothing to report: {row}");
    }
    assert_eq!(rows[1]["configDir"], "~/.claude-fcc");
    assert_eq!(rows[5]["configDir"], "~/.gemini/config");
}

#[test]
fn an_unknown_harness_is_not_found() {
    let home = Home::new();
    let app = Harnesses::in_home(home.path());
    assert!(matches!(app.preview("nope", true), Err(Failure::NotFound(_))));
    assert!(matches!(app.preview("nope", false), Err(Failure::NotFound(_))));
    assert!(matches!(app.apply("nope", true, "0"), Err(Failure::NotFound(_))));
    assert!(matches!(app.apply("nope", false, "0"), Err(Failure::NotFound(_))));
}

/// The whole bus path, on a **private** bus: `PreviewInstall`, then
/// `ApplyInstall` from this test binary — which the caller check accepts because
/// it is allow-listed and is not an interpreter — then the same fingerprint
/// again, which must come back as `org.coucou.Error.Stale` by name.
///
/// Opt-in on purpose. The suite's default command (README rule 4) must never
/// touch the user's session bus, and a desktop session always exports
/// `DBUS_SESSION_BUS_ADDRESS`; so this runs only when
/// `COUCOUD_BUS_TEST=1` is set, which the report's command does under
/// `dbus-run-session`.
#[test]
fn the_bus_surface_installs_for_an_allowed_caller() {
    test_mode();
    if std::env::var_os("COUCOUD_BUS_TEST").as_deref() != Some(std::ffi::OsStr::new("1")) {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_BUS_TEST=1");
        return;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a tokio runtime");
    runtime.block_on(async {
        let home = Home::new();
        let app = Arc::new(Harnesses::in_home(home.path()));
        let daemon = zbus::connection::Builder::session()
            .expect("a session bus")
            .serve_at(crate::OBJECT_PATH, super::iface::Harnesses1::new(app))
            .expect("serve Harnesses1")
            .build()
            .await
            .expect("the daemon's connection");
        crate::caller::init(&daemon);

        // The caller is this test binary; the caller check reads
        // /proc/<pid>/exe, and the allow-list takes an extra path from here.
        let exe = std::env::current_exe().expect("our own path");
        std::env::set_var("COUCOUD_ALLOW_EXE", exe.display().to_string());

        let client = zbus::Connection::session().await.expect("a client connection");
        let destination = daemon.unique_name().expect("a unique name").to_string();
        let proxy = zbus::Proxy::new(&client, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Harnesses1")
            .await
            .expect("the proxy");

        let listed: String = proxy.call("List", &()).await.expect("List");
        let rows: Vec<Value> = serde_json::from_str(&listed).expect("a JSON array");
        assert_eq!(rows.len(), 7);

        let plan: String = proxy.call("PreviewInstall", &("fcc-claude",)).await.expect("PreviewInstall");
        let plan: Value = serde_json::from_str(&plan).expect("HookPlan JSON");
        let fingerprint = plan["fingerprint"].as_str().expect("a fingerprint").to_string();
        assert_eq!(plan["files"][0]["path"], "~/.claude-fcc/settings.json");

        let applied: String = proxy
            .call("ApplyInstall", &("fcc-claude", fingerprint.clone()))
            .await
            .expect("ApplyInstall");
        let applied: Value = serde_json::from_str(&applied).expect("JSON");
        assert_eq!(applied["applied"], true, "{applied}");
        assert!(home.path().join(".claude-fcc/settings.json").exists());

        // The fingerprint has been consumed: the same call is Stale, by name.
        match proxy.call::<_, _, String>("ApplyInstall", &("fcc-claude", fingerprint)).await {
            Err(zbus::Error::MethodError(name, _, _)) => assert_eq!(name.as_str(), "org.coucou.Error.Stale"),
            other => panic!("expected org.coucou.Error.Stale, got {other:?}"),
        }
    });
}

