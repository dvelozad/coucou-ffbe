//! One registry entry as the contract's `Harness`: is the program here, are
//! Coucou's hooks in its config, can a card be shown, and who else writes to the
//! same hook slots (CONTRACT.md, Harness; DESIGN.md 5.4).

use std::path::Path;

use serde::Serialize;

use super::install::{self, HookState};
use super::registry::Entry;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub id: String,
    pub kind: String,
    pub label: String,
    /// The launch command exists for this user.
    pub installed: bool,
    /// installed | missing | outdated | unsupported
    pub hooks: &'static str,
    /// full | shell-only | status-only
    pub approvals: &'static str,
    /// As the registry writes it (`~/.claude-fcc`).
    pub config_dir: String,
    /// Other tools' commands in the same hook events, by program file name.
    pub other_hooks: Vec<String>,
    /// Why the hooks cannot be managed, when they cannot: a file that is not
    /// JSON, one somebody else wrote, an unexpected type. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn of(entry: &Entry) -> Harness {
    let (hooks, error) = match install::state(entry) {
        HookState::Installed => ("installed", None),
        HookState::Missing => ("missing", None),
        HookState::Outdated => ("outdated", None),
        HookState::Unsupported(why) => ("unsupported", Some(why)),
    };
    let mut other_hooks: Vec<String> =
        install::others(entry).into_iter().map(|(_, program)| program).collect();
    other_hooks.sort();
    other_hooks.dedup();
    Harness {
        id: entry.id.clone(),
        kind: entry.kind.clone(),
        label: entry.label.clone(),
        installed: entry.launch.first().is_some_and(|command| on_path(command)),
        hooks,
        approvals: approvals(&entry.kind),
        config_dir: entry.config_dir.clone(),
        other_hooks,
        error,
    }
}

/// Where a card can be shown, per the agent survey (DESIGN.md 5.4): the Claude
/// family, Codex, OpenCode, Copilot and Muse answer permission requests;
/// Antigravity only for shell commands; the rest report state only.
pub fn approvals(kind: &str) -> &'static str {
    match kind {
        "claude" | "codex" | "opencode" | "copilot" | "muse" => "full",
        "agy" => "shell-only",
        _ => "status-only",
    }
}

/// Whether `command` exists: an absolute or relative path that is executable,
/// or a name with an executable on `PATH`.
pub fn on_path(command: &str) -> bool {
    if command.is_empty() {
        return false;
    }
    let path = Path::new(command);
    if path.components().count() > 1 {
        return executable(path);
    }
    std::env::var_os("PATH")
        .is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| executable(&dir.join(command))))
}

fn executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_approval_column_is_the_surveys() {
        for kind in ["claude", "codex", "opencode", "copilot", "muse"] {
            assert_eq!(approvals(kind), "full", "{kind}");
        }
        assert_eq!(approvals("agy"), "shell-only");
        for kind in ["gemini", "cursor", "amp", "hermes"] {
            assert_eq!(approvals(kind), "status-only", "{kind}");
        }
        // A kind nobody surveyed is not promised a card.
        assert_eq!(approvals("future"), "status-only");
    }

    #[test]
    fn a_program_counts_only_when_it_is_there_and_executable() {
        let dir = std::env::temp_dir().join(format!("coucou-status-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let plain = dir.join("plain");
        let runnable = dir.join("runnable");
        std::fs::write(&plain, b"#!/bin/sh\n").expect("write");
        std::fs::write(&runnable, b"#!/bin/sh\n").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&runnable, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }

        assert!(on_path(&runnable.display().to_string()));
        #[cfg(unix)]
        assert!(!on_path(&plain.display().to_string()), "not executable");
        assert!(!on_path(&dir.join("absent").display().to_string()));
        assert!(!on_path(""));
        // A name is looked up on PATH; this one is not there.
        assert!(!on_path("coucou-test-command-that-does-not-exist"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
