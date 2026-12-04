//! The relay socket: `$XDG_RUNTIME_DIR/coucou.sock`.
//!
//! `coucou-hook` (upstream, unchanged) writes one JSON line per event and, for a
//! permission request, waits for one line back: `allow`, `deny`, or
//! `{"answers":{…}}` for a question. Closing without a line means "ask in the
//! terminal", which is exactly what the daemon must do when no presenter can
//! show the card. Upstream's own server (`windows/src-tauri/src/pipe.rs`) keeps
//! the pending map and emits to a webview; here the queue does that job, so the
//! wire protocol is all this file implements — and the end-to-end test runs the
//! real relay binary against it.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

use super::Approvals;

/// Upstream reads at most this from the app, and coucou-hook caps its fields;
/// anything larger is not our protocol.
const MAX_PAYLOAD: usize = 1 << 20;
/// The relay writes its line immediately after connecting (it gives the whole
/// run 2 s). A connection that says nothing for this long is not a relay.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// A failed accept is usually a resource limit, not a reason to stop serving.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(200);

/// `$XDG_RUNTIME_DIR/coucou.sock`, or `/run/user/<uid>/coucou.sock` when the
/// variable is missing — the same two rules as `coucou-hook` (`hook/src/unix.rs`).
/// None when the directory is not ours and closed to everyone else: another
/// user's socket is not ours to serve.
pub fn socket_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    private_dir(&dir).then(|| dir.join("coucou.sock"))
}

fn private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(dir)
        .map(|m| m.file_type().is_dir() && m.uid() == unsafe { libc::getuid() } && m.mode() & 0o077 == 0)
        .unwrap_or(false)
}

/// Binds the relay socket, 0600. A socket file left by a crash is removed; one
/// that answers belongs to a living daemon, and serving on top of it would steal
/// its relay (upstream's `first_pipe_instance`).
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        if std::os::unix::net::UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, "another coucoud already serves the relay socket"));
        }
        let _ = std::fs::remove_file(path);
    }
    let listener = UnixListener::bind(path)?;
    // The runtime directory is already 0700; this is belt and braces, as upstream.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Whether the relay socket is served now, for `Daemon1.Status`.
static LISTENING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn listening() -> bool {
    LISTENING.load(std::sync::atomic::Ordering::Relaxed)
}

pub async fn run(app: Arc<Approvals>, path: PathBuf) {
    let listener = match bind(&path) {
        Ok(listener) => {
            LISTENING.store(true, std::sync::atomic::Ordering::Relaxed);
            listener
        }
        Err(err) => {
            // The path is the user's runtime directory: log the error's kind, not
            // the path itself.
            eprintln!("approvals: cannot serve the relay socket: {}", err.kind());
            return;
        }
    };
    serve(app, listener).await;
}

pub async fn serve(app: Arc<Approvals>, listener: UnixListener) {
    let uid = unsafe { libc::getuid() };
    loop {
        let (stream, _addr) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        // Only the relay run by our own user may drive the daemon. The runtime
        // directory is 0700 already; this is the same second check upstream makes.
        match stream.peer_cred() {
            Ok(cred) if cred.uid() == uid => {}
            Ok(_) => {
                eprintln!("approvals: refused a relay connection from another user");
                continue;
            }
            Err(_) => continue,
        }
        let app = app.clone();
        tokio::spawn(async move {
            // A panic in one connection must not take the queue with it.
            let task = tokio::spawn(handle(app, stream));
            if let Err(err) = task.await {
                eprintln!("approvals: relay connection failed: {err}");
            }
        });
    }
}

/// One connection.
async fn handle(app: Arc<Approvals>, stream: UnixStream) {
    let mut peer = Peer { stream };
    let Some(payload) = peer.read_payload().await else { return };
    let event = payload.get("hook_event_name").and_then(Value::as_str).unwrap_or_default();

    // Claude Code's plan limits: account-wide numbers, not a session's, and no
    // reply is ever read for them (usage/mod.rs).
    if event == "StatusLine" {
        crate::usage::note_statusline(&payload).await;
    }

    // Antigravity has no permission request: its relay waits for this line. Phase
    // 1 shows no Antigravity card, so answer `ask` at once — its own prompt
    // decides, and the tool call is not delayed by our 3 s first-line budget.
    if event == "PreToolUse" && payload.get("coucou_kind").and_then(Value::as_str) == Some("agy_pre_tool") {
        app.on_hook(&payload).await;
        peer.write_line("ask").await;
        return;
    }

    if event != "PermissionRequest" {
        // Fire and forget: the relay does not read a reply and closes its side.
        app.on_hook(&payload).await;
        return;
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    let Some(id) = app.permission(&payload, tx).await else {
        // No session id: there is nothing a card could be attached to. Silence
        // is the terminal's answer.
        return;
    };
    // The 800 ms / 108 s promises are met by this timer, not by a polling loop.
    super::watch(app.clone(), id.clone());
    let decision = tokio::select! {
        answer = rx => answer.ok().flatten(),
        () = peer.gone() => {
            // The agent was answered in its own terminal (spike 4: Claude Code
            // ends the relay) or it gave up: the card is stale everywhere.
            app.relay_gone(&id).await;
            return;
        }
    };
    if let Some(line) = decision {
        peer.write_line(&line).await;
    }
    // No line: dropping the connection is how the terminal gets its prompt back.
}

struct Peer {
    stream: UnixStream,
}

impl Peer {
    /// The first JSON object the relay wrote, or None (bad JSON, a non-object, a
    /// client that never wrote, or more than the protocol's maximum).
    async fn read_payload(&mut self) -> Option<Value> {
        let read = async {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match self.stream.read(&mut chunk).await {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.contains(&b'\n') || buf.len() > MAX_PAYLOAD {
                            break;
                        }
                    }
                    Err(_) => return None,
                }
            }
            Some(buf)
        };
        let buf = tokio::time::timeout(READ_TIMEOUT, read).await.ok().flatten()?;
        let line = match buf.iter().position(|b| *b == b'\n') {
            Some(end) => &buf[..end],
            None => &buf[..],
        };
        match serde_json::from_slice::<Value>(line) {
            Ok(value) if value.is_object() => Some(value),
            _ => None,
        }
    }

    /// Resolves when the relay has gone. It sends nothing after its one line, so
    /// any read result means it is done (upstream's `client_gone`).
    async fn gone(&mut self) {
        let mut probe = [0u8; 64];
        loop {
            match self.stream.read(&mut probe).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    }

    async fn write_line(&mut self, line: &str) {
        let _ = self.stream.write_all(format!("{line}\n").as_bytes()).await;
        let _ = self.stream.flush().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_socket_that_answers_is_not_stolen() {
        let dir = crate::approvals::tests::TestDir::new();
        let path = dir.sock();
        let first = bind(&path).expect("first bind");
        // A second daemon on the same path must refuse rather than serve on top.
        let err = bind(&path).expect_err("the second bind must fail");
        assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
        drop(first);
        // Once the owner is gone, the stale file is cleaned up and replaced.
        let again = bind(&path).expect("a stale socket is removed");
        drop(again);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_socket_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::approvals::tests::TestDir::new();
        let path = dir.sock();
        let listener = bind(&path).expect("bind");
        let mode = std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        drop(listener);
    }

    #[test]
    fn a_public_runtime_directory_is_not_used() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::approvals::tests::TestDir::new();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert!(!private_dir(dir.path()));
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).expect("chmod");
        assert!(private_dir(dir.path()));
    }
}
