//! Running the two command line tools this package reads (`gh`,
//! `kdeconnect-cli`) and the one it starts (`xdg-open`), behind a small runner
//! so every test uses fake scripts and never the real GitHub account or phone.
//!
//! Two rules from the brief live here: no call may outlive its timeout (a hung
//! `gh` must not freeze the page, and a timed-out read must not keep running
//! behind the daemon), and the programs are looked for on an explicit PATH so a
//! test never touches the process's own.
//!
//! A program that is simply not installed is [`Error::Missing`], which the
//! sections report as `available: false` with a reason, never as an empty list.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

/// What a finished command printed. Kept as text: every answer here is parsed
/// as JSON or as a small line protocol, and none of it is trusted beyond that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The program is not installed (or is not executable).
    Missing,
    /// The call took longer than it was given; it was killed.
    Timeout,
    /// It could not be started at all.
    Spawn(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing => f.write_str("not installed"),
            Error::Timeout => f.write_str("timed out"),
            Error::Spawn(why) => f.write_str(why),
        }
    }
}

/// Where the tools are found and what home they see. The real daemon searches
/// its own PATH and inherits HOME; a test points both at a scratch directory.
#[derive(Clone, Debug)]
pub struct Programs {
    /// The PATH to search; None uses the daemon's own.
    pub path: Option<OsString>,
    /// The HOME the tool sees; None inherits the daemon's (gh's login lives
    /// under it, so the real run must inherit).
    pub home: Option<PathBuf>,
    /// How long one command may run.
    pub limit: Duration,
}

impl Programs {
    pub fn system(limit: Duration) -> Self {
        Programs { path: None, home: None, limit }
    }

    /// A PATH of one directory, and a home inside it: what every test uses.
    #[cfg(test)]
    pub fn in_dir(dir: &std::path::Path) -> Self {
        Programs {
            path: Some(dir.as_os_str().to_os_string()),
            home: Some(dir.to_path_buf()),
            limit: Duration::from_secs(20),
        }
    }

    /// Runs `program` with `args`, killing it at `limit`.
    pub async fn run(&self, program: &str, args: &[&str]) -> Result<Output, Error> {
        let Some(exe) = program_on_path(program, self.path.as_deref()) else {
            return Err(Error::Missing);
        };
        let mut command = Command::new(exe);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A timed-out tool must not keep running behind the daemon.
            .kill_on_drop(true);
        if let Some(home) = &self.home {
            command
                .env("HOME", home)
                .env("XDG_CONFIG_HOME", home.join(".config"))
                .env("XDG_DATA_HOME", home.join(".local/share"));
        }
        match timeout(self.limit, command.output()).await {
            Err(_) => Err(Error::Timeout),
            Ok(Err(err)) => Err(if err.kind() == std::io::ErrorKind::NotFound {
                Error::Missing
            } else {
                Error::Spawn(err.kind().to_string())
            }),
            Ok(Ok(output)) => Ok(Output {
                code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            }),
        }
    }
}

/// Starts `program` with `args` and does not wait: nothing of ours reads its
/// answer, and its lifetime is not the daemon's. False when it could not be
/// started at all (no `xdg-open` on this machine).
///
/// `home` is set for the child exactly as [`Programs::run`] sets it, so a test's
/// fake viewer writes into the test's directory and never the user's home.
pub fn spawn_detached(
    program: &str,
    args: &[&str],
    path: Option<&OsStr>,
    home: Option<&std::path::Path>,
) -> bool {
    let Some(exe) = program_on_path(program, path) else {
        return false;
    };
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(home) = home {
        command
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"));
    }
    match command.spawn() {
        Ok(mut child) => {
            // Reaped by a task of its own, so a long viewer leaves no zombie.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            true
        }
        Err(_) => false,
    }
}

/// The program at `name` on `path` (the daemon's own PATH when None), if it is
/// a file we may execute.
pub fn program_on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = match path {
        Some(path) => path.to_os_string(),
        None => std::env::var_os("PATH")?,
    };
    for dir in std::env::split_paths(&path) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_only_if_it_is_executable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("coucou-integrations-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let plain = dir.join("gh");
        std::fs::write(&plain, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        let path = dir.as_os_str().to_os_string();
        assert!(program_on_path("gh", Some(&path)).is_none(), "not executable");
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(program_on_path("gh", Some(&path)), Some(plain));
        assert!(program_on_path("kdeconnect-cli", Some(&path)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_missing_program_is_missing_and_nothing_else() {
        let programs = Programs { path: Some(OsString::new()), home: None, limit: Duration::from_secs(1) };
        assert_eq!(programs.run("gh", &[]).await, Err(Error::Missing));
        assert_eq!(Error::Missing.to_string(), "not installed");
    }
}
