//! The whole storage path against a throwaway home and fake commands: provider
//! discovery, the project register, recents, the transfer guardrails and the
//! two links, plus the bus surface on a private bus when one is asked for.
//!
//! Every test here writes only inside its own `Home`; the fake `Cli` answers
//! every command, so the real Dropbox, Drive, `systemctl` and home are never
//! touched.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use super::cli::fake::Fake;
use super::cli::Cli;
use super::{projects, Signal, Storage};

/// A throwaway home, 0700, removed afterwards.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-storage-{}-{}",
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

    fn mkdir(&self, relative: &str) -> PathBuf {
        let path = self.path.join(relative);
        std::fs::create_dir_all(&path).expect("a directory");
        path
    }

    /// A fake synced Dropbox folder, as the real one is `~/Dropbox`.
    fn dropbox(&self) -> PathBuf {
        self.mkdir("Dropbox")
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
        }
        std::fs::write(&path, bytes).expect("a fixture file");
        path
    }

    /// Sets a file's mtime, so "newest first" is decided by the test and not by
    /// how fast it wrote them.
    fn mtime(&self, relative: &str, seconds: u64) {
        let file = std::fs::File::options()
            .write(true)
            .open(self.path.join(relative))
            .expect("a fixture file");
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)).expect("mtime");
    }

    fn mounts(&self, text: &str) {
        std::fs::write(self.path.join("proc-mounts"), text).expect("the mount table");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn storage(home: &Home, fake: Arc<Fake>) -> Arc<Storage> {
    let cli: Arc<dyn Cli> = fake;
    Arc::new(Storage::in_home(home.path(), cli))
}

fn uptodate() -> Fake {
    Fake::new().on("dropbox", &["status"], "Up to date\n")
}

const UNIT: &str = "Id=rclone-gdrive.service\n\
                    ActiveState=activating\n\
                    ExecStart={ path=/usr/bin/rclone ; argv[]=/usr/bin/rclone mount gdrive: /run/media/u/Drive --vfs-cache-mode full ; ignore_errors=no }\n";

fn project_json(home: &Home, id: &str, cloud: Value) -> String {
    json!({
        "id": id,
        "label": id,
        "folders": [home.path().to_string_lossy()],
        "workspaceLabels": [id.to_uppercase()],
        "cloud": cloud,
    })
    .to_string()
}

async fn wait_done(app: &Storage, job: &str) -> Value {
    for _ in 0..600 {
        for signal in app.signals() {
            if let Signal::Done(seen, json) = signal {
                if seen == job {
                    return serde_json::from_str(&json).expect("JobDone JSON");
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no JobDone for {job}");
}

// ── Providers ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn status_reports_the_dropbox_client_and_a_mounted_remote() {
    let home = Home::new();
    home.dropbox();
    home.mounts("gdrive: /run/media/u/Drive fuse.rclone rw 0 0\n");
    let fake = Arc::new(
        uptodate()
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"used":60,"free":40}"#)
            .on("systemctl", &["--user", "show"], UNIT),
    );
    let app = storage(&home, fake);
    let status: Value = serde_json::from_str(&app.status_json().await).expect("StorageStatus JSON");
    let providers = status["providers"].as_array().expect("a list");
    assert_eq!(providers.len(), 2, "{status}");

    assert_eq!(providers[0]["id"], "dropbox");
    assert_eq!(providers[0]["kind"], "dropbox");
    assert_eq!(providers[0]["state"], "uptodate");
    assert_eq!(providers[0]["detail"], "Up to date");
    assert_eq!(providers[0]["root"], "~/Dropbox");

    assert_eq!(providers[1]["id"], "gdrive");
    assert_eq!(providers[1]["kind"], "rclone");
    assert_eq!(providers[1]["label"], "Google Drive");
    assert_eq!(providers[1]["remote"], "gdrive:");
    assert_eq!(providers[1]["state"], "mounted");
    assert_eq!(providers[1]["mountPath"], "/run/media/u/Drive");
    assert_eq!(providers[1]["free"], 40);
    assert_eq!(providers[1]["total"], 100);
}

#[tokio::test]
async fn an_unmounted_remote_still_knows_where_it_would_be_mounted() {
    let home = Home::new();
    let fake = Arc::new(
        Fake::new()
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"free":40}"#)
            .on("systemctl", &["--user", "show"], UNIT),
    );
    let app = storage(&home, fake);
    let json: Value = serde_json::from_str(&app.status_json().await).expect("JSON");
    let gdrive = &json["providers"][0];
    assert_eq!(gdrive["state"], "unmounted");
    assert_eq!(gdrive["mountPath"], "/run/media/u/Drive", "the unit names the path");
    assert_eq!(gdrive["detail"], "Not mounted");
}

#[tokio::test]
async fn a_missing_tool_is_missing_and_not_a_failure() {
    let home = Home::new();
    let app = storage(&home, Arc::new(Fake::new()));
    let json: Value = serde_json::from_str(&app.status_json().await).expect("JSON");
    assert_eq!(json["providers"], json!([]), "nothing installed, nothing found");

    // The client is gone but the synced folder is there: that is `missing`.
    home.dropbox();
    let app = storage(&home, Arc::new(Fake::new()));
    let json: Value = serde_json::from_str(&app.status_json().await).expect("JSON");
    assert_eq!(json["providers"][0]["state"], "missing");
    assert_eq!(json["providers"][0]["detail"], "The dropbox command is not installed");
}

#[tokio::test]
async fn a_failing_client_is_error_and_a_paused_one_is_paused() {
    let home = Home::new();
    home.dropbox();
    let failing = storage(&home, Arc::new(Fake::new().on_fail("dropbox", &["status"], 1, "oops")));
    let json: Value = serde_json::from_str(&failing.status_json().await).expect("JSON");
    assert_eq!(json["providers"][0]["state"], "error");

    let paused = storage(&home, Arc::new(Fake::new().on("dropbox", &["status"], "Paused\n")));
    let json: Value = serde_json::from_str(&paused.status_json().await).expect("JSON");
    assert_eq!(json["providers"][0]["state"], "paused");
    assert_eq!(json["providers"][0]["detail"], "Paused");
}

// ── Projects ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_project_is_validated_saved_and_matched_to_a_folder() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    home.dropbox();
    let run = home.mkdir("runs/coucou");
    let app = storage(&home, Arc::new(uptodate()));

    let saved = app
        .set_project(&project_json(
            &home,
            "coucou",
            json!([{ "provider": "dropbox", "path": "Research/Coucou" }]),
        ))
        .await
        .expect("SetProject");
    assert_eq!(saved.id, "coucou");

    let list: Value = serde_json::from_str(&app.projects_json()).expect("a JSON array");
    assert_eq!(list[0]["id"], "coucou");
    assert_eq!(list[0]["workspaceLabels"], json!(["COUCOU"]));
    assert_eq!(list[0]["cloud"][0]["path"], "Research/Coucou");

    let config = home.path().join(".config/coucou/projects.json");
    let mode = std::fs::metadata(&config).expect("the register").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the register is the user's alone");

    let cwd = run.join("src").to_string_lossy().into_owned();
    assert_eq!(projects::project_in(&app.projects(), &cwd, "").as_deref(), Some("coucou"));
    assert_eq!(projects::project_in(&app.projects(), "/elsewhere", "coucou").as_deref(), Some("coucou"));
    assert_eq!(projects::project_in(&app.projects(), "/elsewhere", ""), None);
}

#[tokio::test]
async fn a_project_naming_a_provider_this_machine_does_not_have_is_refused() {
    let home = Home::new();
    home.dropbox();
    let app = storage(&home, Arc::new(uptodate()));
    let result = app
        .set_project(&project_json(&home, "p", json!([{ "provider": "gdrive", "path": "Shared/p" }])))
        .await;
    assert!(result.is_err(), "no gdrive remote is configured here");
    assert_eq!(app.projects().len(), 0);
}

// ── Recent ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn recent_lists_the_newest_files_with_their_sync_state() {
    let home = Home::new();
    home.dropbox();
    home.write("Dropbox/Research/P/old.png", b"old");
    home.write("Dropbox/Research/P/new.png", b"new");
    home.write("Dropbox/Research/P/sub/deep.png", b"deep");
    home.write("Dropbox/Research/P/sub/too/deep.png", b"too deep");
    home.mtime("Dropbox/Research/P/old.png", 1_000);
    home.mtime("Dropbox/Research/P/new.png", 3_000);
    home.mtime("Dropbox/Research/P/sub/deep.png", 2_000);
    let fake = Arc::new(uptodate().on(
        "dropbox",
        &["filestatus"],
        "Research/P/new.png: up to date\nResearch/P/sub/deep.png: syncing\nResearch/P/old.png: up to date\n",
    ));
    let app = storage(&home, fake);
    app.set_project(&project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])))
        .await
        .expect("SetProject");

    let json: Value = serde_json::from_str(&app.recent_json("p", 10).await.expect("Recent")).expect("JSON");
    let files = json.as_array().expect("an array");
    assert_eq!(files.len(), 3, "{json}");
    assert!(files[0]["path"].as_str().expect("path").ends_with("new.png"));
    assert!(files[1]["path"].as_str().expect("path").ends_with("sub/deep.png"));
    assert!(files[2]["path"].as_str().expect("path").ends_with("old.png"));
    assert_eq!(files[0]["synced"], true);
    assert_eq!(files[1]["synced"], false, "still syncing");
    assert_eq!(files[0]["provider"], "dropbox");
    assert_eq!(files[0]["project"], "p");
    assert!(files[0]["modified"].as_str().expect("time") > files[1]["modified"].as_str().expect("time"));

    let limited: Value = serde_json::from_str(&app.recent_json("p", 1).await.expect("Recent")).expect("JSON");
    assert_eq!(limited.as_array().expect("an array").len(), 1);
    assert!(app.recent_json("nope", 5).await.is_err(), "unknown project");
}

#[tokio::test]
async fn an_unmounted_remote_is_listed_once_and_cached() {
    let home = Home::new();
    let fake = Arc::new(
        Fake::new()
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"free":40}"#)
            .on(
                "rclone",
                &["lsjson"],
                r#"[{"Path":"a.png","Name":"a.png","Size":3,"ModTime":"2026-12-03T10:00:00Z","IsDir":false}]"#,
            ),
    );
    let cli: Arc<dyn Cli> = fake.clone();
    let app = Arc::new(Storage::in_home(home.path(), cli));
    // The dropbox provider is not needed to set a project: only rclone is here.
    app.set_project(&project_json(&home, "p", json!([{ "provider": "gdrive", "path": "Shared/p" }])))
        .await
        .expect("SetProject");

    let first: Value = serde_json::from_str(&app.recent_json("p", 5).await.expect("Recent")).expect("JSON");
    assert_eq!(first.as_array().expect("an array").len(), 1);
    assert_eq!(first[0]["path"], "gdrive:Shared/p/a.png");
    assert_eq!(first[0]["synced"], true);
    let _ = app.recent_json("p", 5).await.expect("Recent again");
    assert_eq!(fake.count("rclone", &["lsjson"]), 1, "the list is cached for a minute");
}

// ── Transfers ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn file_to_copies_into_the_project_folder_and_leaves_the_source() {
    let home = Home::new();
    home.dropbox();
    let a = home.write("work/a.txt", b"alpha");
    let b = home.write("work/b.txt", b"beta");
    let app = storage(&home, Arc::new(uptodate()));
    app.set_project(&project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])))
        .await
        .expect("SetProject");

    let paths = vec![a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()];
    let job = app.file_to(&paths, "p", "", "").await.expect("FileTo");
    assert!(job.starts_with("j-"));
    let done = wait_done(&app, &job).await;
    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(done["files"].as_array().expect("files").len(), 2);
    assert_eq!(done["error"], Value::Null);

    let dest = home.path().join("Dropbox/Research/P");
    assert_eq!(std::fs::read(dest.join("a.txt")).expect("copied"), b"alpha");
    assert_eq!(std::fs::read(dest.join("b.txt")).expect("copied"), b"beta");
    assert!(a.exists() && b.exists(), "copy, never move");
    assert!(
        app.signals().iter().any(|signal| matches!(signal, Signal::Progress(job, _) if job == "j-1")),
        "progress was reported"
    );
}

#[tokio::test]
async fn a_subdirectory_is_honoured() {
    let home = Home::new();
    home.dropbox();
    let a = home.write("work/a.txt", b"alpha");
    let app = storage(&home, Arc::new(uptodate()));
    app.set_project(&project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])))
        .await
        .expect("SetProject");
    let job = app
        .file_to(&[a.to_string_lossy().into_owned()], "p", "runs/2026", "")
        .await
        .expect("FileTo");
    wait_done(&app, &job).await;
    assert!(home.path().join("Dropbox/Research/P/runs/2026/a.txt").is_file());
    assert!(
        app.file_to(&[a.to_string_lossy().into_owned()], "p", "../out", "").await.is_err(),
        "subdir cannot climb out"
    );
}

#[tokio::test]
async fn an_existing_name_is_numbered_and_a_case_twin_is_refused() {
    let home = Home::new();
    home.dropbox();
    let dest = home.mkdir("Dropbox/Research/P");
    std::fs::write(dest.join("a.txt"), b"there").expect("existing");
    let a = home.write("work/a.txt", b"mine");
    let app = storage(&home, Arc::new(uptodate()));
    app.set_project(&project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])))
        .await
        .expect("SetProject");

    let job = app.file_to(&[a.to_string_lossy().into_owned()], "p", "", "").await.expect("FileTo");
    wait_done(&app, &job).await;
    assert_eq!(std::fs::read(dest.join("a.txt")).expect("untouched"), b"there");
    assert_eq!(std::fs::read(dest.join("a (2).txt")).expect("numbered"), b"mine");

    // Overwrite says yes to the same name, never to a case twin.
    let job = app
        .file_to(&[a.to_string_lossy().into_owned()], "p", "", r#"{"overwrite":true}"#)
        .await
        .expect("FileTo");
    wait_done(&app, &job).await;
    assert_eq!(std::fs::read(dest.join("a.txt")).expect("overwritten"), b"mine");

    std::fs::write(dest.join("B.TXT"), b"twin").expect("twin");
    let b = home.write("work/b.txt", b"mine");
    let result = app.file_to(&[b.to_string_lossy().into_owned()], "p", "", "").await;
    assert!(result.is_err(), "a case-only twin is refused");
}

#[tokio::test]
async fn the_guardrails_refuse_before_a_job_exists() {
    let home = Home::new();
    home.dropbox();
    let app = storage(&home, Arc::new(uptodate()));
    app.set_project(&project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])))
        .await
        .expect("SetProject");
    let dir = home.mkdir("work/sub");
    let raw = home.write("work/run.xtc", b"x");

    assert!(app.file_to(&[dir.to_string_lossy().into_owned()], "p", "", "").await.is_err(), "directory");
    assert!(app.file_to(&[raw.to_string_lossy().into_owned()], "p", "", "").await.is_err(), "raw");
    assert!(
        app.file_to(
            &[raw.to_string_lossy().into_owned()],
            "p",
            "",
            r#"{"confirmRaw":true}"#
        )
        .await
        .is_ok()
    );
    assert!(app.file_to(&["relative.txt".into()], "p", "", "").await.is_err());
    assert!(app.file_to(&["/proc/self/status".into()], "p", "", "").await.is_err());
    assert!(app.file_to(&[], "p", "", "").await.is_err());
    assert!(app.file_to(&[raw.to_string_lossy().into_owned()], "nope", "", "").await.is_err());
    assert!(app.file_to(&[raw.to_string_lossy().into_owned()], "p", "", r#"{"nonsense":1}"#).await.is_err());

    // The accepted raw transfer runs to completion inside the temp home.
    let job = app
        .file_to(&[raw.to_string_lossy().into_owned()], "p", "", r#"{"confirmRaw":true}"#)
        .await
        .expect("a confirmed raw transfer");
    assert_eq!(wait_done(&app, &job).await["ok"], true);
}

#[tokio::test]
async fn upload_to_a_remote_runs_copyto_and_reports_its_stats() {
    let home = Home::new();
    let source = home.write("work/report.pdf", &vec![7u8; 2048]);
    let fake = Arc::new(
        Fake::new()
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"free":40}"#)
            .on("rclone", &["lsjson"], "[]")
            .on_stderr(
                "rclone",
                &["copyto"],
                "Transferred:   1 KiB / 2 KiB, 50%, 1 KiB/s, ETA 1s\nTransferred:   2 KiB / 2 KiB, 100%\n",
            ),
    );
    let cli: Arc<dyn Cli> = fake.clone();
    let app = Arc::new(Storage::in_home(home.path(), cli));

    let job = app
        .upload(&[source.to_string_lossy().into_owned()], "gdrive:Shared/results", "")
        .await
        .expect("Upload");
    let done = wait_done(&app, &job).await;
    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(done["files"][0]["to"], "gdrive:Shared/results/report.pdf");

    let copy = fake
        .calls()
        .into_iter()
        .find(|call| call.program == "rclone" && call.args.first().map(String::as_str) == Some("copyto"))
        .expect("a copyto call");
    assert_eq!(copy.args[2], "gdrive:Shared/results/report.pdf");
    assert!(copy.args.iter().any(|arg| arg == "--stats"), "{:?}", copy.args);
    assert_eq!(copy.args[1].as_str(), source.to_string_lossy().as_ref());

    let progress: Vec<Value> = app
        .signals()
        .into_iter()
        .filter_map(|signal| match signal {
            Signal::Progress(_, json) => serde_json::from_str(&json).ok(),
            _ => None,
        })
        .collect();
    assert!(!progress.is_empty());
    assert!(
        progress.iter().any(|p| p["bytes"].as_u64().unwrap_or(0) > 0),
        "the --stats line became bytes: {progress:?}"
    );
}

#[tokio::test]
async fn a_failed_upload_is_a_job_done_with_an_error() {
    let home = Home::new();
    let source = home.write("work/report.pdf", b"data");
    let fake = Arc::new(
        Fake::new()
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"free":40}"#)
            .on("rclone", &["lsjson"], "[]")
            .on_fail("rclone", &["copyto"], 1, "permission denied"),
    );
    let cli: Arc<dyn Cli> = fake;
    let app = Arc::new(Storage::in_home(home.path(), cli));
    let job = app
        .upload(&[source.to_string_lossy().into_owned()], "gdrive:Shared/results", "")
        .await
        .expect("Upload");
    let done = wait_done(&app, &job).await;
    assert_eq!(done["ok"], false);
    assert!(done["error"].as_str().expect("an error").contains("exit 1"));
    assert_eq!(done["files"][0]["ok"], false);
}

#[tokio::test]
async fn upload_only_takes_provider_paths() {
    let home = Home::new();
    let source = home.write("work/a.txt", b"a");
    let app = storage(&home, Arc::new(Fake::new()));
    let paths = [source.to_string_lossy().into_owned()];
    assert!(app.upload(&paths, "/home/u/Dropbox/x", "").await.is_err(), "a local path");
    assert!(app.upload(&paths, "~/x", "").await.is_err());
    assert!(app.upload(&paths, "", "").await.is_err());
    assert!(app.upload(&paths, "onedrive:x", "").await.is_err(), "unknown remote");
}

#[tokio::test]
async fn upload_to_dropbox_takes_a_provider_path() {
    let home = Home::new();
    home.dropbox();
    let source = home.write("work/a.txt", b"alpha");
    let app = storage(&home, Arc::new(uptodate()));
    let paths = [source.to_string_lossy().into_owned()];

    let job = app.upload(&paths, "dropbox:Research/X", "").await.expect("Upload");
    assert_eq!(wait_done(&app, &job).await["ok"], true);
    assert!(home.path().join("Dropbox/Research/X/a.txt").is_file());

    let job = app.upload(&paths, "Research/Y", "").await.expect("a bare path is Dropbox");
    assert_eq!(wait_done(&app, &job).await["ok"], true);
    assert!(home.path().join("Dropbox/Research/Y/a.txt").is_file());
}

// ── Links ────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn share_link_uses_the_client_that_owns_the_file() {
    let home = Home::new();
    home.dropbox();
    let file = home.write("Dropbox/Research/a.png", b"png");
    let fake = Arc::new(
        uptodate()
            .on("dropbox", &["sharelink"], "https://www.dropbox.com/s/abc?dl=0\n")
            .on("rclone", &["listremotes"], "gdrive:\n")
            .on("rclone", &["about"], r#"{"total":100,"free":40}"#)
            .on("rclone", &["link"], "https://drive.example/x\n"),
    );
    let cli: Arc<dyn Cli> = fake;
    let app = Arc::new(Storage::in_home(home.path(), cli));

    assert_eq!(
        app.share_link(&file.to_string_lossy()).await.expect("a Dropbox link"),
        "https://www.dropbox.com/s/abc?dl=0"
    );
    assert_eq!(
        app.share_link("gdrive:Shared/a.png").await.expect("a Drive link"),
        "https://drive.example/x"
    );
    assert!(app.share_link("/etc/passwd").await.is_err());
    assert!(app.share_link("~/Dropbox/missing.png").await.is_err(), "not a file");
}

#[tokio::test]
async fn reveal_asks_the_file_manager_and_falls_back_to_the_folder() {
    let home = Home::new();
    home.dropbox();
    let file = home.write("Dropbox/Research/a b.png", b"png");
    let good = Arc::new(uptodate().on("dbus-send", &["--session"], "method return\n"));
    let cli: Arc<dyn Cli> = good.clone();
    let app = Arc::new(Storage::in_home(home.path(), cli));
    app.reveal(&file.to_string_lossy()).await.expect("reveal");
    let call = good.calls().into_iter().find(|call| call.program == "dbus-send").expect("a dbus-send call");
    assert!(call.args.contains(&"org.freedesktop.FileManager1.ShowItems".to_string()));
    assert!(
        call.args.iter().any(|arg| arg.starts_with("array:string:file://") && arg.contains("a%20b.png")),
        "the URI is escaped: {:?}",
        call.args
    );

    let fallback = Arc::new(
        uptodate()
            .on_fail("dbus-send", &["--session"], 1, "no such service")
            .on("xdg-open", &[], ""),
    );
    let cli: Arc<dyn Cli> = fallback.clone();
    let app = Arc::new(Storage::in_home(home.path(), cli));
    app.reveal(&file.to_string_lossy()).await.expect("fallback");
    assert_eq!(fallback.count("xdg-open", &[]), 1);
    assert!(app.reveal("gdrive:Shared/a.png").await.is_err(), "nothing to show");
}

// ── The one live, read-only check ───────────────────────────────────────────

/// The brief's live check: `Status` and `Recent` on the real machine, printing
/// counts and states only. It writes nothing, runs no transfer and makes no
/// link, and it is ignored unless asked for:
///
/// ```text
/// COUCOU_LIVE_STORAGE=1 cargo test -p coucoud live_read_only -- --ignored --nocapture
/// ```
///
/// Run without the throwaway `HOME`: the point is the real Dropbox and the real
/// remotes, and only their states and counts are printed.
#[tokio::test]
#[ignore = "live: reads the real machine; gate with COUCOU_LIVE_STORAGE=1"]
async fn live_read_only_status_and_recent() {
    if std::env::var("COUCOU_LIVE_STORAGE").as_deref() != Ok("1") {
        eprintln!("live check skipped: COUCOU_LIVE_STORAGE=1 is not set");
        return;
    }
    let app = Storage::new();
    let status: Value = serde_json::from_str(&app.status_json().await).expect("StorageStatus JSON");
    let providers = status["providers"].as_array().expect("a list");
    println!("live storage: {} providers", providers.len());
    for provider in providers {
        // States only: no path, no account name, no file name.
        println!(
            "  provider kind={} state={} mounted={} space={}",
            provider["kind"].as_str().unwrap_or("?"),
            provider["state"].as_str().unwrap_or("?"),
            provider["mountPath"].is_string(),
            provider["total"].is_u64(),
        );
    }
    let projects = app.projects();
    println!("live storage: {} projects", projects.len());
    let project = projects.into_iter().next().unwrap_or_else(|| projects::Project {
        id: "live".into(),
        label: "live".into(),
        folders: Vec::new(),
        workspace_labels: Vec::new(),
        cloud: vec![projects::Cloud { provider: "dropbox".into(), path: String::new() }],
    });
    let providers = app.providers().await;
    let files = app.recent.for_project(app.cli.as_ref(), &providers, &project, 5).await;
    println!("live storage: {} recent files", files.len());
    for file in &files {
        println!("  recent synced={}", file.synced);
    }
}

// ── The bus surface, on a private bus ────────────────────────────────────────

/// The end-to-end check: `Status`, `Projects`, `Recent` answer, `SetProject`
/// from this test binary is accepted once it is allow-listed and refused as
/// `org.coucou.Error.Refused` when it is not.
///
/// Opt-in: the suite's default command (README rule 4) must never touch the
/// user's session bus. The report's command runs it under `dbus-run-session`
/// with `COUCOUD_TEST_BUS=1`.
#[tokio::test]
async fn the_bus_surface_answers_and_refuses_a_caller() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let home = Home::new();
    home.dropbox();
    let app = storage(&home, Arc::new(uptodate()));
    let conn = zbus::connection::Builder::session()
        .expect("a session bus")
        .serve_at(crate::OBJECT_PATH, super::iface::Storage1::new(app.clone()))
        .expect("serve Storage1")
        .build()
        .await
        .expect("the daemon's connection");
    crate::caller::init(&conn);
    let exe = std::env::current_exe().expect("our own path");
    std::env::set_var("COUCOUD_ALLOW_EXE", exe.display().to_string());

    let client = zbus::Connection::session().await.expect("a client connection");
    let destination = conn.unique_name().expect("a unique name").to_string();
    let proxy = zbus::Proxy::new(&client, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Storage1")
        .await
        .expect("the proxy");

    let projects: String = proxy.call("Projects", &()).await.expect("Projects");
    assert_eq!(projects, "[]");
    let status: String = proxy.call("Status", &()).await.expect("Status");
    let status: Value = serde_json::from_str(&status).expect("StorageStatus JSON");
    assert_eq!(status["providers"][0]["state"], "uptodate");
    let recent: String = proxy.call("Recent", &("", 5u32)).await.expect("Recent");
    assert_eq!(recent, "[]");

    let saved: String = proxy
        .call(
            "SetProject",
            &(project_json(&home, "p", json!([{ "provider": "dropbox", "path": "Research/P" }])),),
        )
        .await
        .expect("SetProject");
    assert_eq!(serde_json::from_str::<Value>(&saved).expect("JSON")["id"], "p");

    // The same caller, no longer allow-listed, is refused by name.
    std::env::remove_var("COUCOUD_ALLOW_EXE");
    match proxy
        .call::<_, _, String>(
            "SetProject",
            &(project_json(&home, "q", json!([])),),
        )
        .await
    {
        Err(zbus::Error::MethodError(name, _, _)) => {
            assert_eq!(name.as_str(), "org.coucou.Error.Refused")
        }
        other => panic!("expected org.coucou.Error.Refused, got {other:?}"),
    }
}
