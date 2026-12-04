//! A remote session's changes: the same two read-only git commands as the local
//! case, run over ssh to the machine's herdr target. The connection options are
//! the ones `remote.rs` uses, so a transcript read and a diff share one
//! connection.
//!
//! The folder is never concatenated into a command: a fixed script is passed as
//! one quoted argument and the folder as another, so a name with spaces, `$` or
//! a quote cannot become shell syntax. Remote is allowed to fail with a
//! sentence; it is not allowed to run anything but git.

use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;

use super::git::{self, MAX_BYTES};

pub const LIMIT: Duration = Duration::from_secs(5);
const LIST_LIMIT: Duration = Duration::from_secs(5);
/// Headers and the untracked list sit around the diff, so read a little more
/// than the diff cap and trim the diff itself after.
const READ_CAP: usize = MAX_BYTES + 64 * 1024;

const DIFF_MARK: &str = "--COUCOU-DIFF--";
const UNTRACKED_MARK: &str = "--COUCOU-UNTRACKED--";

#[derive(Debug)]
pub enum Error {
    /// ssh's own failure (exit 255): no connection, bad target, no server.
    Unreachable,
    Timeout,
    Spawn(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreachable => f.write_str("the machine did not answer"),
            Error::Timeout => f.write_str("the machine did not answer in time"),
            Error::Spawn(why) => write!(f, "ssh could not be started: {why}"),
        }
    }
}

/// A target ssh takes as a host, never as an option.
pub fn safe_target(target: &str) -> bool {
    !target.is_empty()
        && !target.starts_with('-')
        && target.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@' | ':'))
}

/// A POSIX single-quoted word: every byte is literal.
pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The fixed script. It reads the folder from `$1`, so no path is ever part of
/// the script text.
pub fn script() -> &'static str {
    "cd \"$1\" || exit 91\n\
     root=$(git rev-parse --show-toplevel) || exit 92\n\
     branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null)\n\
     printf '%s\\n%s\\n' \"$root\" \"$branch\"\n\
     printf '%s\\n' '--COUCOU-DIFF--'\n\
     git --no-pager -c core.quotePath=false diff HEAD --no-color --no-ext-diff\n\
     printf '%s\\n' '--COUCOU-UNTRACKED--'\n\
     git --no-pager -c core.quotePath=false ls-files --others --exclude-standard --full-name\n"
}

/// The remote command line ssh runs: the quoted script, then the quoted folder.
pub fn command(cwd: &str) -> String {
    format!(
        "GIT_OPTIONAL_LOCKS=0 sh -c {} coucou {}",
        shell_quote(script()),
        shell_quote(cwd)
    )
}

/// The arguments after `ssh`, including the target and the remote command.
pub fn ssh_args(target: &str, cwd: &str) -> Vec<String> {
    let control = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| format!("{}/coucou-ssh-%C", dir.to_string_lossy()))
        .unwrap_or_else(|| "/tmp/coucou-ssh-%C".into());
    let control = format!("ControlPath={control}");
    let remote = command(cwd);
    [
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=6",
        "-o",
        "ControlMaster=auto",
        "-o",
        control.as_str(),
        "-o",
        "ControlPersist=180",
        "-T",
        "--",
        target,
        remote.as_str(),
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

/// The machine's changes, from a script that answers the same shape as
/// [`git::local`]. An untracked file on another machine is listed but its
/// content is not fetched: that would be one more command per file.
pub async fn diff(target: &str, cwd: &str) -> Result<Value, Error> {
    if !safe_target(target) {
        return Err(Error::Unreachable);
    }
    let mut command = Command::new("ssh");
    command
        .args(ssh_args(target, cwd))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Error::Unreachable
        } else {
            Error::Spawn(error.kind().to_string())
        }
    })?;
    let mut stdout = child.stdout.take().ok_or_else(|| Error::Spawn("no stdout pipe".into()))?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let mut truncated = false;
    let wait = async {
        loop {
            let read = stdout
                .read(&mut chunk)
                .await
                .map_err(|error| Error::Spawn(error.kind().to_string()))?;
            if read == 0 {
                break;
            }
            if bytes.len() + read > READ_CAP {
                bytes.extend_from_slice(&chunk[..READ_CAP - bytes.len()]);
                truncated = true;
                let _ = child.kill().await;
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
        child.wait().await.map_err(|error| Error::Spawn(error.kind().to_string()))
    };
    let status = match timeout(LIMIT, wait).await {
        Err(_) => return Err(Error::Timeout),
        Ok(Err(error)) => return Err(error),
        Ok(Ok(status)) => status,
    };
    let code = status.code();
    if code == Some(255) {
        return Err(Error::Unreachable);
    }
    // 91 is `cd` failing, 92 is `git rev-parse` finding no repository: both are
    // a folder with nothing to show, not a broken machine.
    if code == Some(91) || code == Some(92) {
        return Ok(git::none());
    }
    Ok(parse_output(&String::from_utf8_lossy(&bytes), truncated))
}

/// The script's answer back into the contract's shape: two header lines, the
/// diff between the markers, then the untracked names.
pub fn parse_output(raw: &str, mut truncated: bool) -> Value {
    let (head, rest) = raw.split_once(DIFF_MARK).unwrap_or((raw, ""));
    let (diff_text, names) = rest.split_once(UNTRACKED_MARK).unwrap_or((rest, ""));
    let mut head_lines = head.lines();
    let root = head_lines.next().unwrap_or("").trim().to_string();
    let branch = head_lines.next().unwrap_or("").trim().to_string();
    if root.is_empty() {
        return git::none();
    }
    let mut diff_text = diff_text;
    if diff_text.len() > MAX_BYTES {
        diff_text = match diff_text.rfind('\n') {
            Some(at) => &diff_text[..=at],
            None => "",
        };
        truncated = true;
    }
    let mut files = git::parse(diff_text, git::MAX_LINES_PER_FILE);
    for name in names.lines() {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        files.push(git::File {
            path: name.to_string(),
            status: git::Status::Untracked,
            added: 0,
            removed: 0,
            binary: false,
            hunks: Vec::new(),
            truncated: false,
        });
    }
    json!({
        "root": root,
        "branch": if branch.is_empty() { Value::Null } else { Value::String(branch) },
        "files": files,
        "truncated": truncated,
    })
}

#[derive(Clone, Debug, Deserialize)]
struct Profile {
    label: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    enabled: bool,
}

/// The ssh target herdr uses for `machine`, from `herdr machine list --json`.
pub async fn herdr_target(machine: &str) -> Option<String> {
    let bin = herdr_bin();
    let output = timeout(
        LIST_LIMIT,
        Command::new(bin)
            .args(["machine", "list", "--json"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let profiles: Vec<Profile> = serde_json::from_slice(&output.stdout).ok()?;
    profiles
        .into_iter()
        .find(|profile| profile.label == machine && profile.enabled && !profile.target.is_empty())
        .map(|profile| profile.target)
}

/// `$HERDR_BIN`, then `~/.local/bin/herdr` (where the installer puts it), then
/// `$PATH`: the same order as the herdr link.
fn herdr_bin() -> std::path::PathBuf {
    if let Some(bin) = std::env::var_os("HERDR_BIN") {
        return std::path::PathBuf::from(bin);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = std::path::PathBuf::from(home).join(".local/bin/herdr");
        if candidate.is_file() {
            return candidate;
        }
    }
    std::path::PathBuf::from("herdr")
}
