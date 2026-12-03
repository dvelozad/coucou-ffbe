//! herdr's socket protocol (kde/spikes/2-herdr-events/REPORT.md 1): one request
//! per connection, newline-delimited JSON. The exception is `events.subscribe`,
//! which is one request followed by a push-only stream on the same connection.
//!
//! Errors never carry pane text, titles or paths: a herdr error is reduced to
//! its code, and a malformed reply to "unexpected reply". Callers log these
//! values, so nothing user-visible may be appended to them.

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::UnixStream;
use tokio::time::timeout;

/// A snapshot is ~11 KB and answers in about 1 ms; anything near five seconds
/// is a dead socket, and waiting longer would only delay the registry.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Timeout,
    Json,
    /// The server closed the connection before answering (or before an event).
    Closed,
    /// A well-formed herdr error reply (`{"error":{"code","message"}}`).
    Herdr {
        code: String,
        message: String,
    },
    /// A reply whose shape is not the one this build was written for.
    Shape(&'static str),
    /// The server announced a protocol this build does not speak.
    Protocol(u32),
    /// The herdr command line exited non-zero without a JSON error.
    Exit(Option<i32>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "socket: {}", e.kind()),
            Error::Timeout => write!(f, "timed out"),
            Error::Json => write!(f, "bad JSON from herdr"),
            Error::Closed => write!(f, "connection closed"),
            Error::Herdr { code, .. } => write!(f, "herdr {code}"),
            Error::Shape(what) => write!(f, "unexpected herdr reply ({what})"),
            Error::Protocol(version) => write!(f, "herdr speaks protocol {version}"),
            Error::Exit(code) => write!(f, "herdr exited {code:?}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Error::Json
    }
}

impl Error {
    pub fn is_code(&self, code: &str) -> bool {
        matches!(self, Error::Herdr { code: c, .. } if c == code)
    }
}

/// The `error` member of a herdr reply, if it is one.
pub fn error_of(value: &Value) -> Option<Error> {
    let error = value.get("error")?;
    Some(Error::Herdr {
        code: error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string(),
        message: error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    })
}

/// A client for one herdr server's socket. Cheap to clone; every call opens its
/// own connection.
#[derive(Clone, Debug)]
pub struct Client {
    path: PathBuf,
    timeout: Duration,
}

impl Client {
    /// `$HERDR_SOCKET_PATH`, else the documented default.
    pub fn local() -> Self {
        let path = std::env::var_os("HERDR_SOCKET_PATH")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".config/herdr/herdr.sock"))
            })
            .unwrap_or_else(|| PathBuf::from("/nonexistent/herdr.sock"));
        Client {
            path,
            timeout: CALL_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Client {
            path: path.into(),
            timeout: CALL_TIMEOUT,
        }
    }

    /// One request, one reply, connection closed (spike 2 §1.1). Returns the
    /// reply's `result` object.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, Error> {
        let (reader, mut writer) = self.connect().await?;
        let mut lines = reader.lines();
        let request = json!({"id": "1", "method": method, "params": params});
        let mut line = serde_json::to_vec(&request)?;
        line.push(b'\n');
        writer.write_all(&line).await?;
        let reply = timeout(self.timeout, lines.next_line())
            .await
            .map_err(|_| Error::Timeout)??;
        // The server closes its side after one request; shut ours down instead
        // of leaving it to a lingering reader (spike 2 §6).
        let _ = writer.shutdown().await;
        let reply = reply.ok_or(Error::Closed)?;
        parse_reply(&reply)
    }

    /// `session.snapshot`'s `snapshot` object, for callers that want it typed.
    pub async fn snapshot(&self) -> Result<Value, Error> {
        let result = self.call("session.snapshot", json!({})).await?;
        result
            .get("snapshot")
            .cloned()
            .ok_or(Error::Shape("snapshot"))
    }

    /// Opens a subscription. Returns once the server confirmed
    /// `subscription_started`, so a caller can build the replacement before
    /// closing the old stream (spike 2 §3).
    pub async fn subscribe(&self, subscriptions: Vec<Value>) -> Result<Subscription, Error> {
        let (reader, mut writer) = self.connect().await?;
        let mut lines = reader.lines();
        let request = json!({"id": "sub", "method": "events.subscribe",
                             "params": {"subscriptions": subscriptions}});
        let mut line = serde_json::to_vec(&request)?;
        line.push(b'\n');
        writer.write_all(&line).await?;
        let reply = timeout(self.timeout, lines.next_line())
            .await
            .map_err(|_| Error::Timeout)??;
        let reply = reply.ok_or(Error::Closed)?;
        let result = parse_reply(&reply)?;
        if result.get("type").and_then(Value::as_str) != Some("subscription_started") {
            return Err(Error::Shape("subscription"));
        }
        Ok(Subscription { lines, writer })
    }

    async fn connect(&self) -> Result<(BufReader<OwnedReadHalf>, OwnedWriteHalf), Error> {
        let stream = timeout(self.timeout, UnixStream::connect(&self.path))
            .await
            .map_err(|_| Error::Timeout)??;
        let (read, write) = stream.into_split();
        Ok((BufReader::new(read), write))
    }
}

/// A live push stream. `next` yields parsed events; `close` shuts the socket's
/// write side down before dropping it.
pub struct Subscription {
    lines: tokio::io::Lines<BufReader<OwnedReadHalf>>,
    writer: OwnedWriteHalf,
}

impl Subscription {
    /// The next event. Frames without an `event` member (there should be none
    /// after `subscription_started`) are skipped.
    pub async fn next(&mut self) -> Result<Envelope, Error> {
        loop {
            let line = self.lines.next_line().await?.ok_or(Error::Closed)?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(envelope) = Envelope::parse(&line) {
                return Ok(envelope);
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.writer.shutdown().await;
    }
}

/// One push frame. herdr uses two envelope shapes on the same stream (spike 2
/// §1.2): subscription events carry a dotted `event` name and no `data.type`;
/// general events carry an underscored one and repeat it in `data.type`.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    /// Normalised to herdr's subscription spelling (`pane.agent_status_changed`).
    pub event: String,
    pub data: Value,
}

impl Envelope {
    pub fn parse(line: &str) -> Option<Envelope> {
        let value: Value = serde_json::from_str(line).ok()?;
        let event = value.get("event")?.as_str()?;
        Some(Envelope {
            event: normalize_event(event),
            data: value.get("data").cloned().unwrap_or(Value::Null),
        })
    }

    pub fn pane_id(&self) -> Option<&str> {
        self.data.get("pane_id").and_then(Value::as_str)
    }

    pub fn agent_status(&self) -> Option<&str> {
        self.data.get("agent_status").and_then(Value::as_str)
    }

    /// `pane_agent_detected {released: true}` means the agent left the pane
    /// (spike 2 §2.3), not that it changed state.
    pub fn released(&self) -> bool {
        self.data
            .get("released")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

/// `pane_agent_status_changed` -> `pane.agent_status_changed`. The name in a
/// push is underscored only in the general envelope, and only the first
/// underscore separates the kind from the rest.
pub fn normalize_event(name: &str) -> String {
    if name.contains('.') {
        return name.to_string();
    }
    match name.find('_') {
        Some(i) => format!("{}.{}", &name[..i], &name[i + 1..]),
        None => name.to_string(),
    }
}

fn parse_reply(line: &str) -> Result<Value, Error> {
    let value: Value = serde_json::from_str(line)?;
    if let Some(error) = error_of(&value) {
        return Err(error);
    }
    value
        .get("result")
        .cloned()
        .ok_or(Error::Shape("no result"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_and_general_envelopes_normalise_to_one_name() {
        let dotted = Envelope::parse(
            r#"{"event":"pane.agent_status_changed",
                "data":{"pane_id":"w1:p1","workspace_id":"w1","agent_status":"done"}}"#,
        )
        .expect("dotted frame");
        let underscored = Envelope::parse(
            r#"{"event":"pane_agent_status_changed",
                "data":{"type":"pane_agent_status_changed","pane_id":"w1:p1",
                        "workspace_id":"w1","agent_status":"done"}}"#,
        )
        .expect("underscored frame");
        assert_eq!(dotted.event, underscored.event);
        assert_eq!(dotted.event, "pane.agent_status_changed");
        assert_eq!(dotted.pane_id(), Some("w1:p1"));
        assert_eq!(dotted.agent_status(), Some("done"));
        assert!(!dotted.released());

        let detected = Envelope::parse(
            r#"{"event":"pane_agent_detected",
                "data":{"type":"pane_agent_detected","pane_id":"w1:p1",
                        "workspace_id":"w1","released":true}}"#,
        )
        .expect("release frame");
        assert_eq!(detected.event, "pane.agent_detected");
        assert!(detected.released());
    }

    #[test]
    fn names_without_an_underscore_and_foreign_frames() {
        assert_eq!(normalize_event("layout.updated"), "layout.updated");
        assert_eq!(normalize_event("layout_updated"), "layout.updated");
        assert!(Envelope::parse("not json").is_none());
        assert!(Envelope::parse(r#"{"id":"1","result":{}}"#).is_none());
    }

    #[test]
    fn replies_carry_the_result_or_an_error_code() {
        let ok = parse_reply(r#"{"id":"1","result":{"type":"session_snapshot","snapshot":{}}}"#)
            .expect("result");
        assert_eq!(ok["type"], "session_snapshot");

        let err = parse_reply(
            r#"{"id":"sub","error":{"code":"pane_not_found","message":"pane w9:pZ not found"}}"#,
        )
        .expect_err("error reply");
        assert!(err.is_code("pane_not_found"));
        assert_eq!(err.to_string(), "herdr pane_not_found");

        let shape = parse_reply(r#"{"id":"1"}"#).expect_err("no result");
        assert!(matches!(shape, Error::Shape(_)));
    }
}
