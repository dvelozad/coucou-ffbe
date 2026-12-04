//! Running git in a session's folder, read-only, and turning its unified diff
//! into the contract's file objects (CONTRACT.md, "Added in 2.0: changes").
//!
//! Only `rev-parse`, `diff` and `ls-files` are ever run, and never through a
//! shell, so a name in the repository can never become a command. Reads take no
//! index lock (`GIT_OPTIONAL_LOCKS=0`), no external diff or pager is used, a
//! command that hangs is killed at [`LIMIT`], and stdout is read with a hard byte
//! cap so a giant diff cannot fill the daemon's memory.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;

pub const LIMIT: Duration = Duration::from_secs(5);
/// The contract's cap on the whole diff; it is also this module's read budget.
pub const MAX_BYTES: usize = 400 * 1024;
pub const MAX_LINES_PER_FILE: usize = 300;
pub const MAX_UNTRACKED_LINES: usize = 200;
/// Enough of an untracked file to tell text from binary.
const SNIFF: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub sign: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hunk {
    pub header: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct File {
    pub path: String,
    pub status: Status,
    pub added: u64,
    pub removed: u64,
    pub binary: bool,
    pub hunks: Vec<Hunk>,
    /// Lines were dropped beyond the per-file cap. Additive field: a UI that
    /// does not know it still draws the file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

#[derive(Debug)]
pub enum Error {
    Missing,
    Timeout,
    Spawn(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing => f.write_str("git is not installed"),
            Error::Timeout => f.write_str("git did not answer in time"),
            Error::Spawn(why) => write!(f, "git could not be started: {why}"),
        }
    }
}

struct Output {
    code: Option<i32>,
    stdout: Vec<u8>,
    truncated: bool,
}

/// The answer for a folder that is not a repository (or has no commits yet).
pub fn none() -> Value {
    json!({ "root": Value::Null, "branch": Value::Null, "files": [], "truncated": false })
}

/// What changed in `cwd`: the repository top, the branch, and every file's
/// state. A folder outside any repository is [`none`], not an error.
pub async fn local(cwd: &Path) -> Result<Value, Error> {
    let top = run(Some(cwd), &["rev-parse", "--show-toplevel"], 8 * 1024).await?;
    if top.code != Some(0) {
        return Ok(none());
    }
    let root = text(&top.stdout).trim().to_string();
    if root.is_empty() {
        return Ok(none());
    }
    let branch = run(Some(cwd), &["rev-parse", "--abbrev-ref", "HEAD"], 4 * 1024)
        .await
        .ok()
        .filter(|out| out.code == Some(0))
        .map(|out| text(&out.stdout).trim().to_string())
        .filter(|branch| !branch.is_empty());

    let diff = run(Some(cwd), &["diff", "HEAD", "--no-color", "--no-ext-diff"], MAX_BYTES).await?;
    let mut truncated = diff.truncated;
    let mut files = Vec::new();
    // An empty repository has no HEAD: `diff HEAD` fails and the untracked list
    // below is all there is. Any other failure is still worth showing as "no
    // changes" rather than an error the user cannot act on.
    if diff.code == Some(0) || diff.truncated {
        let mut raw = text(&diff.stdout);
        if truncated {
            raw = whole_lines(&raw);
        }
        files = parse(&raw, MAX_LINES_PER_FILE);
    }

    let listing = run(
        Some(cwd),
        &["ls-files", "--others", "--exclude-standard", "--full-name"],
        MAX_BYTES,
    )
    .await?;
    truncated |= listing.truncated;
    if listing.code == Some(0) || listing.truncated {
        let raw = if listing.truncated { whole_lines(&text(&listing.stdout)) } else { text(&listing.stdout) };
        let mut left = MAX_BYTES.saturating_sub(diff.stdout.len());
        for name in raw.lines() {
            let name = unquote(name);
            if name.is_empty() {
                continue;
            }
            if left == 0 {
                truncated = true;
                break;
            }
            let root = root.clone();
            let path = std::path::Path::new(&root).join(&name);
            let (file, used) = untracked(&path, &name, left).await;
            left = left.saturating_sub(used);
            files.push(file);
        }
    }

    Ok(json!({
        "root": root,
        "branch": branch,
        "files": files,
        "truncated": truncated,
    }))
}

/// A command's stdout as the repository wrote it, cut at a line boundary when
/// the byte cap stopped it, so no half line is parsed as a change.
fn whole_lines(raw: &str) -> String {
    match raw.rfind('\n') {
        Some(at) => raw[..=at].to_string(),
        None => String::new(),
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// One untracked file: its first lines as an addition, or just its name when it
/// is binary or cannot be read. `used` is how much of the read budget it took.
async fn untracked(path: &Path, name: &str, budget: usize) -> (File, usize) {
    let mut file = File {
        path: name.to_string(),
        status: Status::Untracked,
        added: 0,
        removed: 0,
        binary: false,
        hunks: Vec::new(),
        truncated: false,
    };
    let meta = match tokio::fs::symlink_metadata(path).await {
        Ok(meta) => meta,
        // Gone between the listing and the read: say nothing rather than fail
        // the whole page for one file.
        Err(_) => return (file, 0),
    };
    // A symlink could point anywhere, and a directory has no lines: neither is
    // shown as content (the entry still appears).
    if meta.file_type().is_symlink() || !meta.is_file() {
        file.binary = true;
        return (file, 0);
    }
    let cap = budget.min(MAX_BYTES);
    let (bytes, over) = match read_prefix(path, cap).await {
        Ok(read) => read,
        Err(_) => {
            file.binary = true;
            return (file, 0);
        }
    };
    let used = bytes.len();
    if bytes.iter().take(SNIFF).any(|byte| *byte == 0) {
        file.binary = true;
        return (file, used);
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    file.added = lines.len() as u64;
    let shown: Vec<Line> = lines
        .iter()
        .take(MAX_UNTRACKED_LINES)
        .map(|line| Line { sign: "+", text: (*line).to_string() })
        .collect();
    file.truncated = lines.len() > MAX_UNTRACKED_LINES || over;
    if !shown.is_empty() {
        file.hunks.push(Hunk {
            header: format!("@@ -0,0 +1,{} @@", shown.len()),
            lines: shown,
        });
    }
    (file, used)
}

/// Up to `cap` bytes of a file, and whether there was more.
async fn read_prefix(path: &Path, cap: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let file = tokio::fs::File::open(path).await?;
    let mut reader = file.take(cap as u64 + 1);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    if bytes.len() > cap {
        bytes.truncate(cap);
        Ok((bytes, true))
    } else {
        Ok((bytes, false))
    }
}

/// The parsed records of a unified diff. A block starts at `diff --git` and
/// runs to the next one; the metadata lines before its first hunk decide what
/// happened to the file.
pub fn parse(raw: &str, max_lines: usize) -> Vec<File> {
    let mut files = Vec::new();
    let mut block: Option<Builder> = None;
    for line in raw.lines() {
        if line.starts_with("diff --git ") {
            if let Some(builder) = block.take() {
                finish(builder, &mut files, max_lines);
            }
            block = Some(Builder::new(line));
            continue;
        }
        let Some(builder) = block.as_mut() else { continue };
        // A hunk header can follow previous hunk lines; content lines are only
        // read while a hunk is open, so `---`/`+++` metadata is unambiguous.
        if line.starts_with("@@") {
            builder.start_hunk(line);
            continue;
        }
        if builder.hunk.is_some() {
            builder.push_line(line);
            continue;
        }
        builder.metadata(line);
    }
    if let Some(builder) = block.take() {
        finish(builder, &mut files, max_lines);
    }
    files
}

struct Builder {
    hint: Option<String>,
    minus: Option<String>,
    plus: Option<String>,
    rename_to: Option<String>,
    binary_path: Option<String>,
    status: Status,
    added: u64,
    removed: u64,
    binary: bool,
    hunks: Vec<Hunk>,
    hunk: Option<Hunk>,
}

impl Builder {
    fn new(line: &str) -> Self {
        Builder {
            hint: git_hint(line),
            minus: None,
            plus: None,
            rename_to: None,
            binary_path: None,
            status: Status::Modified,
            added: 0,
            removed: 0,
            binary: false,
            hunks: Vec::new(),
            hunk: None,
        }
    }

    fn start_hunk(&mut self, header: &str) {
        if let Some(hunk) = self.hunk.take() {
            self.hunks.push(hunk);
        }
        self.hunk = Some(Hunk { header: header.to_string(), lines: Vec::new() });
    }

    fn push_line(&mut self, line: &str) {
        if line.starts_with('\\') {
            // "\ No newline at end of file" is not a line of either side.
            return;
        }
        let (sign, rest) = match line.chars().next() {
            Some('+') => ("+", &line[1..]),
            Some('-') => ("-", &line[1..]),
            Some(' ') => (" ", &line[1..]),
            // Anything else inside a hunk is not part of the patch shape.
            _ => return,
        };
        match sign {
            "+" => self.added += 1,
            "-" => self.removed += 1,
            _ => {}
        }
        if let Some(hunk) = self.hunk.as_mut() {
            hunk.lines.push(Line { sign, text: rest.to_string() });
        }
    }

    fn metadata(&mut self, line: &str) {
        if line.starts_with("new file mode") {
            self.status = Status::Added;
        } else if line.starts_with("deleted file mode") {
            self.status = Status::Deleted;
        } else if let Some(path) = line.strip_prefix("rename to ") {
            self.rename_to = Some(unquote(path));
            self.status = Status::Renamed;
        } else if let Some(rest) = line.strip_prefix("Binary files ") {
            self.binary = true;
            self.binary_path = binary_path(rest);
        } else if let Some(path) = line.strip_prefix("--- ") {
            self.minus = side(path, "a/");
        } else if let Some(path) = line.strip_prefix("+++ ") {
            self.plus = side(path, "b/");
        }
    }
}

fn finish(builder: Builder, files: &mut Vec<File>, max_lines: usize) {
    let Some(path) = builder
        .rename_to
        .or(builder.plus)
        .or(builder.minus)
        .or(builder.binary_path)
        .or(builder.hint)
    else {
        return;
    };
    if path.is_empty() || path == "/dev/null" {
        return;
    }
    let mut hunks = builder.hunks;
    if let Some(hunk) = builder.hunk {
        hunks.push(hunk);
    }
    let (hunks, truncated) = cap_lines(hunks, max_lines);
    files.push(File {
        path,
        status: builder.status,
        added: builder.added,
        removed: builder.removed,
        binary: builder.binary,
        hunks,
        truncated,
    });
}

/// Keeps at most `max` lines over the file's hunks, remembering that it cut.
fn cap_lines(hunks: Vec<Hunk>, max: usize) -> (Vec<Hunk>, bool) {
    let mut out = Vec::new();
    let mut left = max;
    let mut cut = false;
    for mut hunk in hunks {
        if left == 0 {
            cut = true;
            break;
        }
        if hunk.lines.len() > left {
            hunk.lines.truncate(left);
            cut = true;
        }
        left -= hunk.lines.len();
        out.push(hunk);
    }
    (out, cut)
}

/// `b/path` from a `---`/`+++` line, or none for `/dev/null`.
fn side(raw: &str, prefix: &str) -> Option<String> {
    let raw = unquote(raw);
    if raw == "/dev/null" {
        return None;
    }
    Some(raw.strip_prefix(prefix).unwrap_or(&raw).to_string())
}

/// `a/old and b/new differ` → the new path, or the old one when deleted.
fn binary_path(rest: &str) -> Option<String> {
    let rest = rest.strip_suffix(" differ")?;
    let (from, to) = rest.split_once(" and ")?;
    if to == "/dev/null" {
        side(from, "a/")
    } else {
        side(to, "b/")
    }
}

/// The new path from `diff --git a/old b/new`; only a fallback, because a path
/// may itself contain " b/".
fn git_hint(line: &str) -> Option<String> {
    let rest = line.strip_prefix("diff --git ")?;
    let at = rest.rfind(" b/")?;
    Some(rest[at + 3..].to_string())
}

/// Git C-quotes a path only for control characters, `"` and `\` now that
/// `core.quotePath=false` keeps the rest raw.
fn unquote(raw: &str) -> String {
    let raw = raw.trim_end_matches('\r');
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        return raw.to_string();
    }
    let mut out = String::new();
    let mut chars = raw[1..raw.len() - 1].chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            // Git writes a control byte as an octal escape (`\012` for a
            // newline); a path with one is rare but must not show as `\012`.
            Some(digit @ '0'..='7') => {
                let mut value = digit.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.peek().and_then(|next| next.to_digit(8)) {
                        Some(next) => {
                            chars.next();
                            value = value * 8 + next;
                        }
                        None => break,
                    }
                }
                out.push(char::from(value as u8));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

async fn run(cwd: Option<&Path>, args: &[&str], cap: usize) -> Result<Output, Error> {
    let mut command = Command::new("git");
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_PAGER", "cat")
        .env("PAGER", "cat")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-c")
        .arg("core.quotePath=false");
    if let Some(cwd) = cwd {
        command.arg("-C").arg(cwd);
    }
    command
        .arg("--no-pager")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // Nothing here reads git's diagnostics; leaving the pipe closed keeps a
        // chatty repository from blocking on a full stderr pipe.
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            Error::Missing
        } else {
            Error::Spawn(err.kind().to_string())
        }
    })?;
    let mut stdout = child.stdout.take().ok_or_else(|| Error::Spawn("no stdout pipe".into()))?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let mut truncated = false;
    let wait = async {
        loop {
            let read = stdout.read(&mut chunk).await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
            if read == 0 {
                break;
            }
            if bytes.len() + read > cap {
                bytes.extend_from_slice(&chunk[..cap - bytes.len()]);
                truncated = true;
                // The command keeps writing into a pipe nobody reads: stop it
                // now, or `wait` below would never return.
                let _ = child.kill().await;
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
        child.wait().await.map_err(|err| Error::Spawn(err.kind().to_string()))
    };
    let status = match timeout(LIMIT, wait).await {
        Err(_) => return Err(Error::Timeout),
        Ok(Err(error)) => return Err(error),
        Ok(Ok(status)) => status,
    };
    Ok(Output { code: status.code(), stdout: bytes, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modified_added_and_deleted_file_keep_their_lines() {
        let patch = "\
diff --git a/keep.txt b/keep.txt
index 1111111..2222222 100644
--- a/keep.txt
+++ b/keep.txt
@@ -1,3 +1,4 @@
 one
 two
+three
-old
diff --git a/new.txt b/new.txt
new file mode 100644
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+alpha
+beta
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
";
        let files = parse(patch, 300);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].path, "keep.txt");
        assert_eq!(files[0].status, Status::Modified);
        assert_eq!((files[0].added, files[0].removed), (1, 1));
        assert_eq!(files[0].hunks[0].header, "@@ -1,3 +1,4 @@");
        assert_eq!(files[0].hunks[0].lines[2], Line { sign: "+", text: "three".into() });
        assert_eq!(files[1].status, Status::Added);
        assert_eq!(files[1].hunks[0].lines.len(), 2);
        assert_eq!(files[2].status, Status::Deleted);
        assert_eq!((files[2].added, files[2].removed), (0, 1));
    }

    #[test]
    fn a_rename_takes_the_new_path_and_a_binary_file_has_no_lines() {
        let patch = "\
diff --git a/old.txt b/new.txt
similarity index 100%
rename from old.txt
rename to new.txt
diff --git a/pic.png b/pic.png
index 1111111..2222222 100644
Binary files a/pic.png and b/pic.png differ
diff --git a/space name.txt b/space name.txt
--- a/space name.txt
+++ b/space name.txt
@@ -1 +1 @@
-a
+b
";
        let files = parse(patch, 300);
        assert_eq!(files[0].status, Status::Renamed);
        assert_eq!(files[0].path, "new.txt");
        assert!(files[1].binary);
        assert!(files[1].hunks.is_empty());
        assert_eq!(files[2].path, "space name.txt");
    }

    #[test]
    fn a_path_with_spaces_and_a_git_prefix_is_not_split_wrongly() {
        let patch = "\
diff --git a/img with b/slash.png b/img with b/slash.png
Binary files a/img with b/slash.png and b/img with b/slash.png differ
";
        let files = parse(patch, 300);
        assert_eq!(files[0].path, "img with b/slash.png");
    }

    #[test]
    fn a_file_keeps_a_capped_number_of_lines_and_counts_them_all() {
        let mut patch = String::from("diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,400 +1,400 @@\n");
        for i in 0..400 {
            patch.push_str(&format!("-old {i}\n"));
            patch.push_str(&format!("+new {i}\n"));
        }
        let files = parse(&patch, 300);
        assert_eq!((files[0].added, files[0].removed), (400, 400));
        let shown: usize = files[0].hunks.iter().map(|hunk| hunk.lines.len()).sum();
        assert_eq!(shown, 300);
        assert!(files[0].truncated);
    }

    #[test]
    fn a_trailing_byte_cap_cuts_at_a_line_boundary() {
        assert_eq!(whole_lines("a\nb\nc"), "a\nb\n");
        assert_eq!(whole_lines("no newline at all"), "");
    }

    #[test]
    fn quoted_paths_are_unquoted() {
        assert_eq!(unquote("\"a\\tb\""), "a\tb");
        assert_eq!(unquote("\"a\\012b\""), "a\nb");
        assert_eq!(unquote("\"a\\\\b\""), "a\\b");
        assert_eq!(unquote("plain"), "plain");
    }
}
