//! A session's whole change set, and the way out to the editor (FEATURES.md
//! 1.5.4 and 3.6.3; CONTRACT.md, "Added in 2.0: changes").
//!
//! `Sessions1` is frozen and belongs to the herdr package, so this is its own
//! interface, `org.coucou.Changes1`. `Diff` runs only read-only git commands in
//! the session's working folder (or the same commands over ssh for a session on
//! another machine) and returns the contract's file objects. `OpenEditor`
//! starts VS Code, or the desktop's handler when `code` is absent, detached and
//! never waited on; it is caller-checked, because it starts a program.

mod editor;
mod git;
mod iface;
mod remote;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use crate::registry::Registry;

/// The registry's id for this computer (`CONTRACT.md`, Identifiers).
const LOCAL: &str = "local";

/// The contract's errors (`CONTRACT.md`). The message is for the caller, never
/// for the daemon's log, and never carries a path.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum Failure {
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
}

pub struct Changes {
    registry: Arc<Registry>,
}

impl Changes {
    pub fn new(registry: Arc<Registry>) -> Self {
        Changes { registry }
    }

    /// The session's working folder, which both methods need.
    fn folder(&self, session: &str) -> Result<(crate::registry::Session, String), Failure> {
        let session = self
            .registry
            .get(session)
            .ok_or_else(|| Failure::NotFound("no such session".into()))?;
        let cwd = session
            .cwd
            .clone()
            .filter(|cwd| !cwd.is_empty())
            .ok_or_else(|| Failure::Invalid("the session has no working folder".into()))?;
        if !Path::new(&cwd).is_absolute() {
            return Err(Failure::Invalid("the session's working folder is not absolute".into()));
        }
        Ok((session, cwd))
    }

    /// What changed in the session's folder. A folder outside a repository is
    /// `{ "root": null, "files": [] }`, not an error.
    pub async fn diff(&self, session: &str) -> Result<Value, Failure> {
        let (session, cwd) = self.folder(session)?;
        if session.machine == LOCAL {
            git::local(Path::new(&cwd))
                .await
                .map_err(|error| Failure::Unavailable(error.to_string()))
        } else {
            let target = remote::herdr_target(&session.machine).await.ok_or_else(|| {
                Failure::Unavailable(format!("no ssh target is known for the machine {}", session.machine))
            })?;
            remote::diff(&target, &cwd)
                .await
                .map_err(|error| Failure::Unavailable(error.to_string()))
        }
    }

    /// Opens the folder in VS Code (or the desktop's handler). `false` is never
    /// returned: a call that could not start anything is a refusal with a
    /// sentence, so a UI can tell "nothing to open" from "opened".
    pub async fn open_editor(&self, session: &str) -> Result<bool, Failure> {
        let (session, cwd) = self.folder(session)?;
        let code = editor::which("code");
        let command = if session.machine == LOCAL {
            editor::local(code.as_deref(), editor::which("xdg-open").as_deref(), &cwd)
        } else {
            let target = remote::herdr_target(&session.machine).await.ok_or_else(|| {
                Failure::Unavailable(format!("no ssh target is known for the machine {}", session.machine))
            })?;
            editor::remote(code.as_deref(), &target, &cwd)
        };
        let Some(command) = command else {
            return Err(Failure::Unavailable("no editor is installed".into()));
        };
        match editor::spawn(&command) {
            Ok(()) => Ok(true),
            Err(error) => {
                // The program's own name is safe; the folder is not logged.
                eprintln!(
                    "changes: could not start {}: {}",
                    command.program.display(),
                    error.kind()
                );
                Err(Failure::Unavailable("the editor could not be started".into()))
            }
        }
    }
}

/// Serves `org.coucou.Changes1` on the daemon's connection. Nothing runs in the
/// background: a diff is computed when a UI asks for it.
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
    conn.object_server()
        .at(
            crate::OBJECT_PATH,
            iface::Changes1::new(Arc::new(Changes::new(registry))),
        )
        .await?;
    Ok(())
}
