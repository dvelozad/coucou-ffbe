//! The command line tools storage talks to (`dropbox`, `rclone`, `dbxcli`,
//! `systemctl`, `dbus-send`, `xdg-open`), behind one trait so every test runs
//! against fakes and never the real Dropbox or Drive.
//!
//! No call may outlive its timeout: a hung sync client must not freeze the
//! daemon's status card. A program that is simply not installed is
//! [`Error::Missing`], which the caller reports as `missing`, not as a failure.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::time::timeout;

/// What a finished command printed. Kept as text: every caller here parses a
/// small line protocol, and none of it is trusted beyond that parse.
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

    /// Successful stdout, or the whole thing for a tool that prints its answer
    /// on stderr (dropbox does on some versions).
    pub fn text(&self) -> &str {
        if self.stdout.trim().is_empty() {
            &self.stderr
        } else {
            &self.stdout
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The program is not installed.
    Missing,
    /// The call took longer than it was given; it was killed.
    Timeout,
    /// The program ran and failed.
    Exit(Option<i32>),
    /// It could not be started at all.
    Spawn(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing => f.write_str("not installed"),
            Error::Timeout => f.write_str("timed out"),
            Error::Exit(Some(code)) => write!(f, "exited {code}"),
            Error::Exit(None) => f.write_str("was killed"),
            Error::Spawn(why) => f.write_str(why),
        }
    }
}

pub type Running<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The few commands storage needs, and nothing else: a test can then answer
/// every one of them without a network or a sync client.
pub trait Cli: Send + Sync {
    /// Runs `program` with `args`, killing it at `limit`.
    fn run<'a>(&'a self, program: &'a str, args: &'a [String], limit: Duration) -> Running<'a, Result<Output, Error>>;

    /// The same, feeding each output line to `on_line` as it arrives. The
    /// default collects first, which is all a fake needs; a real long upload
    /// overrides it so `--stats` lines become progress.
    fn run_lines<'a>(
        &'a self,
        program: &'a str,
        args: &'a [String],
        limit: Duration,
        on_line: &'a mut (dyn FnMut(&str) + Send),
    ) -> Running<'a, Result<Output, Error>> {
        Box::pin(async move {
            let output = self.run(program, args, limit).await?;
            for line in output.stderr.lines().chain(output.stdout.lines()) {
                on_line(line);
            }
            Ok(output)
        })
    }
}

/// The real commands, as the user's desktop runs them.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

impl Cli for System {
    fn run<'a>(&'a self, program: &'a str, args: &'a [String], limit: Duration) -> Running<'a, Result<Output, Error>> {
        Box::pin(async move {
            let child = Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                // A timed-out client must not keep running behind the daemon.
                .kill_on_drop(true)
                .spawn()
                .map_err(spawn_error)?;
            match timeout(limit, child.wait_with_output()).await {
                Err(_) => Err(Error::Timeout),
                Ok(Ok(output)) => Ok(finish(output)),
                Ok(Err(err)) => Err(Error::Spawn(err.kind().to_string())),
            }
        })
    }

    fn run_lines<'a>(
        &'a self,
        program: &'a str,
        args: &'a [String],
        limit: Duration,
        on_line: &'a mut (dyn FnMut(&str) + Send),
    ) -> Running<'a, Result<Output, Error>> {
        Box::pin(async move {
            let mut child = Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(spawn_error)?;
            let stderr = child.stderr.take().ok_or_else(|| Error::Spawn("no stderr pipe".into()))?;
            let mut lines = BufReader::new(stderr).lines();
            let deadline = tokio::time::Instant::now() + limit;
            let mut tail = String::new();
            loop {
                let next = tokio::time::timeout_at(deadline, lines.next_line()).await;
                match next {
                    Err(_) => return Err(Error::Timeout),
                    Ok(Err(_)) => break,
                    Ok(Ok(None)) => break,
                    Ok(Ok(Some(line))) => {
                        on_line(&line);
                        // A tool that ignores its time limit can still fill memory.
                        if tail.len() < 8 * 1024 {
                            tail.push_str(&line);
                            tail.push('\n');
                        }
                    }
                }
            }
            let status = child.wait().await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
            Ok(Output { code: status.code(), stdout: String::new(), stderr: tail })
        })
    }
}

fn spawn_error(err: std::io::Error) -> Error {
    if err.kind() == std::io::ErrorKind::NotFound {
        Error::Missing
    } else {
        Error::Spawn(err.kind().to_string())
    }
}

fn finish(output: std::process::Output) -> Output {
    Output {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// The program at `name` on `path`, if it is a file we may execute. Used to tell
/// "not installed" (a state, not an error) before a call, and by the tests.
pub fn program_on_path(name: &str, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = path?;
    for dir in std::env::split_paths(path) {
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

/// The arguments as `Vec<String>`, which is what the trait takes.
pub fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

/// A file's path for a message, never a whole directory listing.
pub fn name_of(path: &Path) -> String {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_missing_and_nothing_else() {
        let err = spawn_error(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert_eq!(err, Error::Missing);
        assert_eq!(err.to_string(), "not installed");
    }

    #[test]
    fn the_parse_sees_stdout_or_stderr_whichever_answered() {
        let out = Output { code: Some(0), stdout: "Up to date\n".into(), stderr: String::new() };
        assert!(out.ok());
        assert_eq!(out.text(), "Up to date\n");
        let out = Output { code: Some(0), stdout: String::new(), stderr: "gdrive:\n".into() };
        assert_eq!(out.text(), "gdrive:\n");
    }

    #[test]
    fn a_program_is_found_only_if_it_is_executable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("coucou-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let plain = dir.join("dropbox");
        std::fs::write(&plain, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        let path = std::ffi::OsString::from(dir.as_os_str());
        assert!(program_on_path("dropbox", Some(&path)).is_none(), "not executable");
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(program_on_path("dropbox", Some(&path)), Some(plain));
        assert!(program_on_path("rclone", Some(&path)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A test double: canned answers keyed by program and a leading-argument
/// prefix; anything unasked is `Missing`, exactly like a machine that does not
/// have the tool.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    #[derive(Clone, Debug)]
    pub struct Call {
        pub program: String,
        pub args: Vec<String>,
    }

    struct Reply {
        program: String,
        prefix: Vec<String>,
        output: Result<Output, Error>,
    }

    #[derive(Default)]
    pub struct Fake {
        calls: Mutex<Vec<Call>>,
        replies: Mutex<Vec<Reply>>,
    }

    impl Fake {
        pub fn new() -> Self {
            Fake::default()
        }

        /// `program args…` answers `stdout` and exits 0.
        pub fn on(self, program: &str, prefix: &[&str], stdout: &str) -> Self {
            self.push(program, prefix, Ok(Output { code: Some(0), stdout: stdout.into(), stderr: String::new() }))
        }

        /// The same with a chosen exit code and stderr.
        pub fn on_fail(self, program: &str, prefix: &[&str], code: i32, stderr: &str) -> Self {
            self.push(program, prefix, Ok(Output { code: Some(code), stdout: String::new(), stderr: stderr.into() }))
        }

        pub fn on_stderr(self, program: &str, prefix: &[&str], stderr: &str) -> Self {
            self.push(program, prefix, Ok(Output { code: Some(0), stdout: String::new(), stderr: stderr.into() }))
        }

        fn push(self, program: &str, prefix: &[&str], output: Result<Output, Error>) -> Self {
            self.replies.lock().unwrap_or_else(|p| p.into_inner()).push(Reply {
                program: program.to_string(),
                prefix: prefix.iter().map(|s| (*s).to_string()).collect(),
                output,
            });
            self
        }

        pub fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }

        /// How many calls `program` got whose arguments start with `prefix`.
        pub fn count(&self, program: &str, prefix: &[&str]) -> usize {
            self.calls()
                .iter()
                .filter(|call| {
                    call.program == program
                        && call.args.len() >= prefix.len()
                        && call.args.iter().zip(prefix).all(|(arg, want)| arg == want)
                })
                .count()
        }

        fn answer(&self, program: &str, args: &[String]) -> Result<Output, Error> {
            let replies = self.replies.lock().unwrap_or_else(|p| p.into_inner());
            replies
                .iter()
                .find(|reply| reply.program == program && starts_with(args, &reply.prefix))
                .map(|reply| reply.output.clone())
                .unwrap_or(Err(Error::Missing))
        }
    }

    fn starts_with(args: &[String], prefix: &[String]) -> bool {
        args.len() >= prefix.len() && args[..prefix.len()] == *prefix
    }

    impl Cli for Fake {
        fn run<'a>(&'a self, program: &'a str, args: &'a [String], _limit: Duration) -> Running<'a, Result<Output, Error>> {
            Box::pin(async move {
                self.calls.lock().unwrap_or_else(|p| p.into_inner()).push(Call {
                    program: program.to_string(),
                    args: args.to_vec(),
                });
                self.answer(program, args)
            })
        }
    }
}
