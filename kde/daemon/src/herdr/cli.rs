//! The `herdr` command line, used only where the socket API is not available
//! (spike 2 §4): a remote machine's snapshots and actions go through
//! `herdr --machine <label> …`, because herdr's forwarded sockets are its
//! private framing, not the public protocol.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

use super::client::{error_of, Error};

/// A remote snapshot takes 0.5–1.4 s (spike 2 §4); the CLI has to be given
/// room for a slow SSH round trip without stalling the local link.
pub const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);
/// `machine list` is local and instant.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(5);
/// A remote action is a forwarded request, not a long job.
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(10);

/// One saved SSH profile from `herdr machine list --json`.
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub label: String,
    /// What ssh is given to reach it (a host alias or user@host).
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub enabled: bool,
}

/// A located `herdr` binary. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Cli {
    bin: PathBuf,
}

impl Cli {
    /// `$HERDR_BIN`, then `~/.local/bin/herdr` (where the installer puts it and
    /// where a systemd user service's minimal PATH may not look), then `$PATH`.
    pub fn discover() -> Self {
        if let Some(bin) = std::env::var_os("HERDR_BIN") {
            return Cli {
                bin: PathBuf::from(bin),
            };
        }
        if let Some(home) = std::env::var_os("HOME") {
            let candidate = PathBuf::from(home).join(".local/bin/herdr");
            if candidate.is_file() {
                return Cli { bin: candidate };
            }
        }
        Cli {
            bin: PathBuf::from("herdr"),
        }
    }

    pub async fn machine_list(&self) -> Result<Vec<Profile>, Error> {
        let value = self
            .json(&["machine", "list", "--json"], LIST_TIMEOUT)
            .await?;
        serde_json::from_value(value).map_err(|_| Error::Json)
    }

    /// `herdr --machine <label> api snapshot`, unwrapped to the snapshot object.
    pub async fn machine_snapshot(&self, label: &str) -> Result<Value, Error> {
        let value = self
            .json(&["--machine", label, "api", "snapshot"], SNAPSHOT_TIMEOUT)
            .await?;
        value
            .get("result")
            .and_then(|result| result.get("snapshot"))
            .cloned()
            .ok_or(Error::Shape("remote snapshot"))
    }

    /// One remote action (`pane send-text`, `pane focus`, …), returning stdout.
    /// `pane read` prints plain text; the others print JSON that is not needed.
    pub async fn machine_action(&self, label: &str, args: &[String]) -> Result<String, Error> {
        let mut argv = vec!["--machine".to_string(), label.to_string()];
        argv.extend_from_slice(args);
        let output = self.output(&argv, ACTION_TIMEOUT).await?;
        if !output.status.success() {
            return Err(cli_error(
                output.status.code(),
                &output.stdout,
                &output.stderr,
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// One command on this machine (`machine` is None) or a saved one, as the
    /// JSON herdr prints.
    pub async fn action_json(&self, machine: Option<&str>, args: &[&str]) -> Result<Value, Error> {
        let mut argv: Vec<String> = Vec::new();
        if let Some(label) = machine {
            argv.push("--machine".into());
            argv.push(label.into());
        }
        argv.extend(args.iter().map(|arg| (*arg).to_string()));
        let output = self.output(&argv, ACTION_TIMEOUT).await?;
        if !output.status.success() {
            return Err(cli_error(output.status.code(), &output.stdout, &output.stderr));
        }
        // Some commands (`pane run`, `pane send-text`) succeed without printing anything.
        let text = String::from_utf8_lossy(&output.stdout);
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(text.trim()).map_err(|_| Error::Json)
    }

    async fn json(&self, args: &[&str], limit: Duration) -> Result<Value, Error> {
        let argv: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let output = self.output(&argv, limit).await?;
        if !output.status.success() {
            return Err(cli_error(
                output.status.code(),
                &output.stdout,
                &output.stderr,
            ));
        }
        serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
            .map_err(|_| Error::Json)
    }

    async fn output(
        &self,
        args: &[String],
        limit: Duration,
    ) -> Result<std::process::Output, Error> {
        let mut command = Command::new(&self.bin);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A timed-out herdr must not keep running in the background.
            .kill_on_drop(true);
        let child = command.spawn()?;
        match timeout(limit, child.wait_with_output()).await {
            Err(_) => Err(Error::Timeout),
            Ok(result) => Ok(result?),
        }
    }
}

/// herdr prints a JSON error object on success-shaped output or on stderr; keep
/// its code, never the message (which may quote a pane's content).
fn cli_error(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Error {
    for stream in [stdout, stderr] {
        let text = String::from_utf8_lossy(stream);
        for line in text.lines().rev() {
            if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
                if let Some(error) = error_of(&value) {
                    return error;
                }
            }
        }
    }
    Error::Exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_json_error_reply_becomes_a_herdr_error() {
        let error = cli_error(
            Some(1),
            b"",
            br#"{"id":"cli:pane:read","error":{"code":"pane_not_found","message":"x"}}"#,
        );
        assert!(error.is_code("pane_not_found"));
    }

    #[test]
    fn a_plain_failure_is_an_exit_status() {
        assert!(matches!(
            cli_error(Some(2), b"", b"usage error"),
            Error::Exit(Some(2))
        ));
    }

    #[test]
    fn profiles_need_only_a_label_and_keep_disabled_ones() {
        let profiles: Vec<Profile> = serde_json::from_value(serde_json::json!([
            {"id": "a", "label": "A", "target": "host", "enabled": true},
            {"id": "b", "label": "B", "enabled": false}
        ]))
        .expect("synthetic profiles");
        assert_eq!(profiles.len(), 2);
        assert!(profiles[0].enabled);
        assert!(!profiles[1].enabled);
    }
}
