//! The D-Bus client both programs use: thin, read-only calls to the daemon's
//! contract, each with a timeout so a wedged daemon cannot hang the command
//! line or KRunner.
//!
//! Nothing here retries a refused call or works around the caller check
//! (CONTRACT.md, "Caller check"): a refusal is reported in words and that is
//! all. The calls this client makes are all read-only; `focus` is the one
//! action, and the daemon lets any local caller focus a session.

use std::time::Duration;

use serde_json::Value;

/// The daemon's contract (kde/dbus/CONTRACT.md).
pub const BUS_NAME: &str = "org.coucou.Daemon";
pub const OBJECT_PATH: &str = "/org/coucou/Daemon";
const INTERFACE_STATUS: &str = "org.coucou.Daemon1";
const INTERFACE_SESSIONS: &str = "org.coucou.Sessions1";
const INTERFACE_APPROVALS: &str = "org.coucou.Approvals1";
const INTERFACE_USAGE: &str = "org.coucou.Usage1";
const INTERFACE_LAB: &str = "org.coucou.Lab1";
/// A CLI that waits longer than this is broken, not patient.
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// What went wrong, in the words a person needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No `org.coucou.Daemon` on the session bus.
    NotRunning,
    /// The name is owned but no answer came within [`CALL_TIMEOUT`].
    Timeout,
    /// This daemon does not serve that interface or method (an older contract).
    Missing(String, String),
    /// `org.coucou.Error.Refused`: the caller is not one of Coucou's UIs.
    Refused,
    /// `org.coucou.Error.NotFound`.
    NotFound(String),
    /// Another `org.coucou.Error.*`, with the daemon's own sentence.
    Daemon(String),
    /// Anything else the bus or the connection said.
    Bus(String),
}

impl Failure {
    /// One sentence for stderr; no session ids, no commands.
    pub fn sentence(&self) -> String {
        match self {
            Failure::NotRunning => {
                format!("Coucou is not running ({BUS_NAME} is not on the session bus).")
            }
            Failure::Timeout => {
                format!("The daemon did not answer within {} s.", CALL_TIMEOUT.as_secs())
            }
            Failure::Missing(interface, method) => {
                format!("This daemon does not serve {interface}.{method} (an older contract).")
            }
            Failure::Refused => {
                "The daemon refused: this program is not one of Coucou's UI windows.".to_string()
            }
            Failure::NotFound(detail) => {
                let detail = detail.trim();
                if detail.is_empty() || detail.eq_ignore_ascii_case("no such session") {
                    "No such session.".to_string()
                } else {
                    format!("No such session: {detail}")
                }
            }
            Failure::Daemon(detail) => format!("The daemon answered: {detail}"),
            Failure::Bus(detail) => format!("D-Bus: {detail}"),
        }
    }
}

/// A connection to the session bus and the daemon on it.
pub struct Daemon {
    conn: zbus::Connection,
}

impl Daemon {
    pub async fn connect() -> Result<Daemon, Failure> {
        let conn = zbus::Connection::session()
            .await
            .map_err(|err| Failure::Bus(format!("no session bus: {err}")))?;
        Ok(Daemon::new(conn))
    }

    pub fn new(conn: zbus::Connection) -> Self {
        Daemon { conn }
    }

    /// The daemon's Protocol::Status (Daemon1.Status).
    pub async fn status(&self) -> Result<Value, Failure> {
        self.json(INTERFACE_STATUS, "Status", &()).await
    }

    /// Every session: Sessions1.Snapshot.
    pub async fn snapshot(&self) -> Result<Value, Failure> {
        self.json(INTERFACE_SESSIONS, "Snapshot", &()).await
    }

    /// Usage1.Snapshot.
    pub async fn usage(&self) -> Result<Value, Failure> {
        self.json(INTERFACE_USAGE, "Snapshot", &()).await
    }

    /// Lab1.Snapshot.
    pub async fn lab(&self) -> Result<Value, Failure> {
        self.json(INTERFACE_LAB, "Snapshot", &()).await
    }

    /// The recorded allow rules: a JSON array.
    pub async fn rules(&self) -> Result<Value, Failure> {
        let value = self.json(INTERFACE_APPROVALS, "Rules", &()).await?;
        Ok(if value.is_array() { value } else { Value::Array(Vec::new()) })
    }

    /// A session's conversation: Sessions1.Transcript.
    pub async fn transcript(&self, session: &str, limit: u32) -> Result<Value, Failure> {
        self.json(INTERFACE_SESSIONS, "Transcript", &(session, limit)).await
    }

    /// Hand file paths to the widget's Drop page (Daemon1.OfferFiles). The
    /// method is not in the contract yet; a daemon without it answers
    /// `UnknownMethod`, which becomes [`Failure::Missing`].
    pub async fn offer_files(&self, paths: &[String]) -> Result<Value, Failure> {
        self.json(INTERFACE_STATUS, "OfferFiles", &(paths.to_vec(),)).await
    }

    /// Bring a session's pane forward. The one action this crate takes.
    pub async fn focus(&self, session: &str) -> Result<(), Failure> {
        let proxy = tokio::time::timeout(CALL_TIMEOUT, self.proxy(INTERFACE_SESSIONS))
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(|err| Failure::Bus(err.to_string()))?;
        tokio::time::timeout(CALL_TIMEOUT, proxy.call::<_, _, ()>("Focus", &(session,)))
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(|err| failure(err, INTERFACE_SESSIONS, "Focus"))
    }

    async fn proxy(&self, interface: &'static str) -> Result<zbus::Proxy<'static>, zbus::Error> {
        zbus::Proxy::new(&self.conn, BUS_NAME, OBJECT_PATH, interface).await
    }

    /// One method that takes no arguments and answers one JSON string.
    async fn json<B>(&self, interface: &'static str, method: &'static str, args: &B) -> Result<Value, Failure>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let call = async {
            let proxy = self.proxy(interface).await?;
            let json: String = proxy.call(method, args).await?;
            Ok::<String, zbus::Error>(json)
        };
        let json = tokio::time::timeout(CALL_TIMEOUT, call)
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(|err| failure(err, interface, method))?;
        serde_json::from_str(&json)
            .map_err(|_| Failure::Daemon(format!("{method} did not answer JSON")))
    }
}

/// Turn a zbus error into the sentence a person should read. Error names are
/// the contract's (`org.coucou.Error.*`) or the bus's (`org.freedesktop.*`).
fn failure(err: zbus::Error, interface: &str, method: &str) -> Failure {
    match err {
        zbus::Error::MethodError(name, detail, _) => {
            let name = name.as_str();
            match name {
                "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner" => Failure::NotRunning,
                "org.coucou.Error.Refused" => Failure::Refused,
                "org.coucou.Error.NotFound" => Failure::NotFound(detail.unwrap_or_default()),
                "org.coucou.Error.Invalid" | "org.coucou.Error.Unavailable" | "org.coucou.Error.Stale" => {
                    Failure::Daemon(detail.unwrap_or_else(|| name.to_string()))
                }
                name if name.ends_with("UnknownMethod") || name.ends_with("UnknownInterface") => {
                    Failure::Missing(interface.to_string(), method.to_string())
                }
                _ => Failure::Bus(format!("{name}: {}", detail.unwrap_or_default())),
            }
        }
        zbus::Error::FDO(fdo) => match *fdo {
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_) => Failure::NotRunning,
            zbus::fdo::Error::UnknownMethod(_) | zbus::fdo::Error::UnknownInterface(_) => {
                Failure::Missing(interface.to_string(), method.to_string())
            }
            other => Failure::Bus(other.to_string()),
        },
        other => Failure::Bus(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_reads_as_one_sentence() {
        assert!(Failure::NotRunning.sentence().contains("not running"));
        assert!(Failure::Timeout.sentence().contains("5 s"));
        assert_eq!(
            Failure::Missing("org.coucou.Usage1".into(), "Snapshot".into()).sentence(),
            "This daemon does not serve org.coucou.Usage1.Snapshot (an older contract)."
        );
        assert!(Failure::Refused.sentence().contains("UI windows"));
        assert_eq!(Failure::NotFound(String::new()).sentence(), "No such session.");
        assert_eq!(Failure::NotFound("no such session".into()).sentence(), "No such session.");
        assert_eq!(Failure::NotFound("the pane is gone".into()).sentence(), "No such session: the pane is gone");
        assert_eq!(Failure::Daemon("bad request".into()).sentence(), "The daemon answered: bad request");
        assert!(Failure::Bus("boom".into()).sentence().starts_with("D-Bus: "));
    }
}
