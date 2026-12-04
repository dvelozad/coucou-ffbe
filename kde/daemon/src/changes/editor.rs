//! `OpenEditor`: hand a session's folder to VS Code (`code <folder>`), to the
//! desktop's own handler when `code` is not installed (`xdg-open <folder>`), or
//! to VS Code's Remote-SSH for a session on another machine.
//!
//! The editor is spawned without a shell and never waited on: a slow or failing
//! editor must not hold the daemon's answer open.

use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// The local editor: VS Code when it is installed, the desktop handler otherwise.
pub fn local(code: Option<&Path>, fallback: Option<&Path>, cwd: &str) -> Option<CommandLine> {
    let program = code.or(fallback)?;
    Some(CommandLine { program: program.to_path_buf(), args: vec![cwd.to_string()] })
}

/// VS Code's Remote-SSH, so the folder opens on the machine it lives on.
pub fn remote(code: Option<&Path>, target: &str, cwd: &str) -> Option<CommandLine> {
    let program = code?;
    Some(CommandLine {
        program: program.to_path_buf(),
        args: vec![
            "--remote".to_string(),
            format!("ssh-remote+{target}"),
            cwd.to_string(),
        ],
    })
}

/// An executable on `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    for dir in std::env::split_paths(&std::env::var_os("PATH")?) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                return Some(candidate);
            }
        }
    }
    None
}

/// Starts the editor and forgets it. No shell, no wait, no kill on drop.
pub fn spawn(command: &CommandLine) -> std::io::Result<()> {
    let child = tokio::process::Command::new(&command.program)
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Deliberately dropped, never waited on: the editor outlives this call.
    drop(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code() -> PathBuf {
        PathBuf::from("/usr/bin/code")
    }

    #[test]
    fn a_local_session_prefers_code_then_the_desktop_handler() {
        let with_code = local(Some(&code()), Some(Path::new("/usr/bin/xdg-open")), "/work/a").expect("a command");
        assert_eq!(with_code.program, code());
        assert_eq!(with_code.args, vec!["/work/a".to_string()]);

        let without = local(None, Some(Path::new("/usr/bin/xdg-open")), "/work/a").expect("a command");
        assert_eq!(without.program, PathBuf::from("/usr/bin/xdg-open"));
        assert_eq!(without.args, vec!["/work/a".to_string()]);

        assert!(local(None, None, "/work/a").is_none());
    }

    #[test]
    fn a_remote_session_opens_the_folder_on_its_own_machine() {
        let command = remote(Some(&code()), "user@lab", "/work/a").expect("a command");
        assert_eq!(command.program, code());
        assert_eq!(
            command.args,
            vec![
                "--remote".to_string(),
                "ssh-remote+user@lab".to_string(),
                "/work/a".to_string()
            ]
        );
        // No local `code` means no remote editor either: xdg-open cannot reach
        // another machine.
        assert!(remote(None, "user@lab", "/work/a").is_none());
    }
}
