//! The changes package's tests: one throwaway repository each, built with the
//! real `git`, plus the command lines that are never run (ssh, the editor).
//!
//! Every repository lives under the process's temp directory and is removed on
//! drop; nothing reads the user's own tree.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde_json::Value;

use super::*;
use crate::registry::{Registry, Session, Update};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique(prefix: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "coucou-{prefix}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

struct Repo {
    dir: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = unique("changes");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let repo = Repo { dir };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "Coucou Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        // The user's global config must not decide whether a rename is detected.
        repo.git(&["config", "diff.renames", "true"]);
        repo
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.path(name), bytes).expect("write");
    }

    fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["commit", "-q", "-m", "init"]);
    }

    fn git(&self, args: &[&str]) -> std::process::Output {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
            .output()
            .expect("git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn diff_of(dir: &Path) -> Value {
    git::local(dir).await.expect("the git answer")
}

fn file<'a>(diff: &'a Value, path: &str) -> &'a Value {
    diff["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["path"] == path)
        .unwrap_or_else(|| panic!("no file {path} in {diff}"))
}

fn lines(file: &Value) -> usize {
    file["hunks"]
        .as_array()
        .expect("hunks")
        .iter()
        .map(|hunk| hunk["lines"].as_array().expect("lines").len())
        .sum()
}

#[tokio::test]
async fn a_repository_shows_modified_added_deleted_renamed_untracked_and_binary() {
    let repo = Repo::new();
    repo.write("keep.txt", b"one\ntwo\nthree\n");
    repo.write("gone.txt", b"bye\n");
    repo.write("old.txt", b"1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n");
    repo.write("pic.bin", b"\x00\x01\x02");
    repo.commit();

    repo.write("keep.txt", b"one\ntwo\nthree\nfour\n");
    repo.git(&["mv", "old.txt", "new.txt"]);
    std::fs::remove_file(repo.path("gone.txt")).expect("remove");
    repo.write("fresh.txt", b"alpha\nbeta\n");
    repo.write("pic.bin", b"\x00\x09\x09");
    repo.write("empty-new.txt", b"");

    let diff = diff_of(&repo.dir).await;
    let root = std::fs::canonicalize(&repo.dir).expect("canonical");
    assert_eq!(diff["root"].as_str(), root.to_str());
    assert_eq!(diff["branch"], "main");
    assert_eq!(diff["truncated"], false);

    let keep = file(&diff, "keep.txt");
    assert_eq!(keep["status"], "modified");
    assert_eq!((keep["added"].as_u64(), keep["removed"].as_u64()), (Some(1), Some(0)));
    assert_eq!(keep["binary"], false);
    assert!(keep["hunks"][0]["header"].as_str().expect("header").starts_with("@@ "));
    assert_eq!(
        keep["hunks"][0]["lines"][3],
        serde_json::json!({ "sign": "+", "text": "four" })
    );

    let gone = file(&diff, "gone.txt");
    assert_eq!(gone["status"], "deleted");
    assert_eq!(gone["removed"], 1);

    let renamed = file(&diff, "new.txt");
    assert_eq!(renamed["status"], "renamed");
    assert!(
        diff["files"].as_array().expect("files").iter().all(|file| file["path"] != "old.txt"),
        "the old name is not a second file"
    );

    let fresh = file(&diff, "fresh.txt");
    assert_eq!(fresh["status"], "untracked");
    assert_eq!(fresh["added"], 2);
    assert_eq!(
        fresh["hunks"][0]["lines"][1],
        serde_json::json!({ "sign": "+", "text": "beta" })
    );

    let pic = file(&diff, "pic.bin");
    assert_eq!(pic["status"], "modified");
    assert_eq!(pic["binary"], true);
    assert!(pic["hunks"].as_array().expect("hunks").is_empty());

    let empty = file(&diff, "empty-new.txt");
    assert_eq!(empty["status"], "untracked");
    assert_eq!(empty["added"], 0);
}

#[tokio::test]
async fn a_folder_that_is_not_a_repository_answers_with_a_null_root() {
    let dir = unique("changes-plain");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let diff = diff_of(&dir).await;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        diff,
        serde_json::json!({ "root": null, "branch": null, "files": [], "truncated": false })
    );
}

#[tokio::test]
async fn a_file_keeps_three_hundred_lines_and_says_it_was_cut() {
    let repo = Repo::new();
    let mut base = String::new();
    let mut changed = String::new();
    for i in 0..600 {
        base.push_str(&format!("line {i}\n"));
        changed.push_str(&format!("changed {i}\n"));
    }
    repo.write("big.txt", base.as_bytes());
    repo.commit();
    repo.write("big.txt", changed.as_bytes());

    let diff = diff_of(&repo.dir).await;
    let big = file(&diff, "big.txt");
    assert_eq!((big["added"].as_u64(), big["removed"].as_u64()), (Some(600), Some(600)));
    assert_eq!(big["truncated"], true);
    assert_eq!(lines(big), git::MAX_LINES_PER_FILE);
    // Only the per-file cap was reached: the whole diff is still here.
    assert_eq!(diff["truncated"], false);
}

#[tokio::test]
async fn a_diff_bigger_than_four_hundred_kilobytes_is_marked_truncated() {
    let repo = Repo::new();
    let mut base = String::new();
    let mut changed = String::new();
    for i in 0..12_000 {
        base.push_str(&format!("the quick brown fox jumps over the lazy dog {i}\n"));
        changed.push_str(&format!("the quick brown fox jumps over the lazy dog {i}!\n"));
    }
    repo.write("huge.txt", base.as_bytes());
    repo.commit();
    repo.write("huge.txt", changed.as_bytes());

    let diff = diff_of(&repo.dir).await;
    assert_eq!(diff["truncated"], true);
    // The cap is on the raw diff, not on the daemon's memory: the answer is
    // still bounded (JSON escapes each newline as two bytes).
    let size = serde_json::to_vec(&diff).expect("json").len();
    assert!(size < 700 * 1024, "the answer stayed bounded: {size} bytes");
}

#[tokio::test]
async fn an_untracked_file_shows_at_most_two_hundred_lines() {
    let repo = Repo::new();
    let mut text = String::new();
    for i in 0..300 {
        text.push_str(&format!("untracked {i}\n"));
    }
    repo.write("fresh.txt", text.as_bytes());

    let diff = diff_of(&repo.dir).await;
    let fresh = file(&diff, "fresh.txt");
    assert_eq!(fresh["status"], "untracked");
    assert_eq!(fresh["added"], 300);
    assert_eq!(fresh["truncated"], true);
    assert_eq!(lines(fresh), git::MAX_UNTRACKED_LINES);
}

#[tokio::test]
async fn the_registrys_folder_is_what_is_read() {
    let repo = Repo::new();
    repo.write("a.txt", b"a\n");
    repo.commit();
    repo.write("a.txt", b"a\nb\n");

    let registry = Arc::new(Registry::default());
    let mut session = Session::new("local", "claude", "claude", "s1");
    session.cwd = Some(repo.dir.to_string_lossy().into_owned());
    registry.apply(Update::Upsert(session.clone()));
    let changes = Changes::new(registry.clone());

    let diff = changes.diff(&session.id).await.expect("the session's diff");
    assert_eq!(diff["files"][0]["path"], "a.txt");
    assert_eq!(diff["files"][0]["added"], 1);
    assert!(matches!(
        changes.diff("local/claude/none").await,
        Err(Failure::NotFound(_))
    ));

    session.cwd = None;
    registry.apply(Update::Upsert(session.clone()));
    assert!(matches!(changes.diff(&session.id).await, Err(Failure::Invalid(_))));
    assert!(matches!(
        changes.open_editor(&session.id).await,
        Err(Failure::Invalid(_))
    ));
}

/// `Diff` answers on a real bus with the same JSON the method returns.
///
/// Opt-in exactly as the other packages' bus tests: `COUCOUD_TEST_BUS=1` under
/// `dbus-run-session`. `OpenEditor` is deliberately not called here: a caller
/// check that passed would start the user's editor.
#[tokio::test]
async fn the_bus_surface_answers_with_the_same_diff() {
    if std::env::var("COUCOUD_TEST_BUS").as_deref() != Ok("1") {
        eprintln!("bus test skipped: run under dbus-run-session with COUCOUD_TEST_BUS=1");
        return;
    }
    let repo = Repo::new();
    repo.write("a.txt", b"a\n");
    repo.commit();
    repo.write("a.txt", b"a\nb\n");

    let registry = Arc::new(Registry::default());
    let mut session = Session::new("local", "claude", "claude", "s1");
    session.cwd = Some(repo.dir.to_string_lossy().into_owned());
    registry.apply(Update::Upsert(session.clone()));

    let conn = crate::dbus::connect().await.expect("the daemon's connection");
    start(registry, &conn).await.expect("serve Changes1");
    let destination = conn.unique_name().expect("a unique name").to_string();
    let proxy = zbus::Proxy::new(&conn, destination.as_str(), crate::OBJECT_PATH, "org.coucou.Changes1")
        .await
        .expect("the proxy");
    let json: String = proxy
        .call("Diff", &(session.id.as_str(),))
        .await
        .expect("Diff");
    let diff: Value = serde_json::from_str(&json).expect("the diff as JSON");
    assert_eq!(diff["files"][0]["path"], "a.txt");
    assert_eq!(diff["files"][0]["added"], 1);
}

#[test]
fn the_remote_command_quotes_the_folder_and_keeps_the_script_fixed() {
    assert_eq!(remote::shell_quote("a b'c"), "'a b'\\''c'");
    assert!(remote::safe_target("user@192.0.2.7"));
    assert!(remote::safe_target("labhost"));
    assert!(!remote::safe_target("-oProxyCommand=x"));
    assert!(!remote::safe_target("a b"));

    let args = remote::ssh_args("user@lab", "/home/a b/c'd");
    let at = args.iter().position(|arg| arg == "--").expect("--");
    assert_eq!(args[at + 1], "user@lab");
    let command = args.last().expect("the remote command");
    assert!(command.starts_with("GIT_OPTIONAL_LOCKS=0 sh -c '"));
    assert!(command.contains(&remote::shell_quote(remote::script())));
    assert!(command.ends_with(&remote::shell_quote("/home/a b/c'd")));
    // The unquoted folder never appears as a word of its own.
    assert!(!command.contains("'/home/a b/c'd'"));
    assert!(remote::script().contains("git --no-pager -c core.quotePath=false diff HEAD --no-color --no-ext-diff"));
    assert!(remote::script().contains("--COUCOU-UNTRACKED--"));
}

#[test]
fn the_remote_answer_is_read_back_into_the_same_shape() {
    let raw = "\
/home/me/project
kde
--COUCOU-DIFF--
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-a
+b
--COUCOU-UNTRACKED--
fresh.txt
";
    let diff = remote::parse_output(raw, false);
    assert_eq!(diff["root"], "/home/me/project");
    assert_eq!(diff["branch"], "kde");
    let modified = file(&diff, "a.txt");
    assert_eq!(modified["status"], "modified");
    assert_eq!(file(&diff, "fresh.txt")["status"], "untracked");
    assert_eq!(diff["truncated"], false);
}
