//! Text into a herdr pane (CONTRACT.md rule 9: typed, never submitted).
//!
//! The herdr package keeps its socket client private to `Sessions1`, and its
//! `pane.send_text` helper is a method on that interface. The brief allows
//! speaking the same socket call from here instead; this is that call, and no
//! more: one request per connection, newline-delimited JSON, exactly the
//! protocol `kde/daemon/src/herdr/client.rs` documents.
//!
//! Never logs or returns the text: a delivery failure is an error code, and the
//! transcript then stays in Hex's own History.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::time::timeout;

/// herdr answers pane actions in about 2 ms; five seconds is a dead socket.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct Link {
    socket: PathBuf,
    timeout: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No socket, or it refused the connection: herdr is not running here.
    Unavailable,
    Timeout,
    /// herdr answered with an error (a pane id that is gone, for example).
    Refused,
}

impl Error {
    /// The `VoiceResult.error` value. A code, never herdr's message.
    pub fn code(self) -> &'static str {
        match self {
            Error::Unavailable => "herdr-unavailable",
            Error::Timeout => "herdr-timeout",
            Error::Refused => "herdr-refused",
        }
    }
}

impl Link {
    /// `$HERDR_SOCKET_PATH`, else herdr's documented default.
    pub fn local() -> Self {
        let socket = std::env::var_os("HERDR_SOCKET_PATH")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".config/herdr/herdr.sock"))
            })
            .unwrap_or_else(|| PathBuf::from("/nonexistent/herdr.sock"));
        Link {
            socket,
            timeout: CALL_TIMEOUT,
        }
    }

    /// A socket the test owns, so no test can reach the user's herdr.
    #[cfg(test)]
    pub fn at(socket: impl Into<PathBuf>) -> Self {
        Link {
            socket: socket.into(),
            timeout: CALL_TIMEOUT,
        }
    }

    pub async fn send_text(&self, pane: &str, text: &str) -> Result<(), Error> {
        let stream = timeout(self.timeout, UnixStream::connect(&self.socket))
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Unavailable)?;
        let (read, mut write) = stream.into_split();
        let request = json!({
            "id": "1",
            "method": "pane.send_text",
            "params": {"pane_id": pane, "text": text},
        });
        let mut line = serde_json::to_vec(&request).map_err(|_| Error::Unavailable)?;
        line.push(b'\n');
        write
            .write_all(&line)
            .await
            .map_err(|_| Error::Unavailable)?;
        let mut lines = BufReader::new(read).lines();
        let reply = timeout(self.timeout, lines.next_line())
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Unavailable)?
            .ok_or(Error::Unavailable)?;
        // The server closes after one request; shut our half down rather than
        // leave a lingering reader.
        let _ = write.shutdown().await;
        let value: serde_json::Value =
            serde_json::from_str(&reply).map_err(|_| Error::Unavailable)?;
        if value.get("error").is_some() {
            return Err(Error::Refused);
        }
        if value.get("result").is_none() {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex};
    use tokio::net::UnixListener;

    /// A herdr stand-in: one connection, one request, one reply, and the request
    /// kept for the assertion.
    fn server(dir: &std::path::Path, reply: &'static str) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
        let socket = dir.join("herdr.sock");
        let listener = UnixListener::bind(&socket).expect("a socket");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = seen.clone();
        tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            if let Ok(Some(line)) = lines.next_line().await {
                recorded
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push(line);
            }
            let _ = write.write_all(reply.as_bytes()).await;
            let _ = write.write_all(b"\n").await;
            let _ = write.shutdown().await;
        });
        (socket, seen)
    }

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "coucou-voice-deliver-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&path).expect("a temp dir");
        path
    }

    #[tokio::test]
    async fn text_goes_to_the_pane_and_is_never_submitted() {
        let dir = temp_dir();
        let (socket, seen) = server(&dir, r#"{"id":"1","result":{}}"#);
        Link::at(socket)
            .send_text("w4:p1", "hello from the test")
            .await
            .expect("delivered");
        let line = seen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pop()
            .expect("one request");
        let value: serde_json::Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(value["method"], "pane.send_text");
        assert_eq!(value["params"]["pane_id"], "w4:p1");
        assert_eq!(value["params"]["text"], "hello from the test");
        // Rule 9: there is no submit key in the request.
        assert!(!line.contains("enter"), "{line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_refusal_and_a_missing_socket_are_distinct() {
        let dir = temp_dir();
        let (socket, _) = server(
            &dir,
            r#"{"id":"1","error":{"code":"pane_not_found","message":"x"}}"#,
        );
        assert_eq!(
            Link::at(socket).send_text("w4:p9", "x").await,
            Err(Error::Refused)
        );
        let gone = Link::at(dir.join("nothing.sock"));
        assert_eq!(gone.send_text("w4:p1", "x").await, Err(Error::Unavailable));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
