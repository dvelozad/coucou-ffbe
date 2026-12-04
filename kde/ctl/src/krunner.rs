//! The KRunner service: `org.kde.krunner1` at `/coucou`, started on demand by
//! KRunner through the D-Bus activation file the installer writes.
//!
//! It answers `Match` by reading `Sessions1.Snapshot` and ranking it
//! ([`crate::matching`]), and `Run` by calling `Sessions1.Focus` for the
//! session the user picked. It has no actions and no configuration, and it
//! never answers an approval: a blocked session is something to open, not a
//! decision to make.
//!
//! KRunner's API (read from a live runner on this machine):
//! `Match(s query) -> a(sssida{sv})` — id, text, icon, type, relevance,
//! properties; `Run(s matchId, s actionId)`; `Actions() -> a(sss)`; `Config() ->
//! a{sv}`; `SetActivationToken(s)`; `Teardown()`.

use std::collections::HashMap;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use zbus::zvariant::OwnedValue;

use crate::client::Daemon;
use crate::matching;

/// The bus name the runner claims; the `.desktop` and service files use it.
pub const RUNNER_NAME: &str = "org.kde.coucou.runner";
/// The object path KRunner is pointed at.
pub const RUNNER_PATH: &str = "/coucou";

pub struct Runner {
    /// The session-bus connection: the daemon is called over it, and KRunner
    /// calls this service over it.
    conn: zbus::Connection,
    /// Fired by `Teardown`, so a service KRunner started does not stay alive
    /// for ever; `None` when the runner is embedded (a test).
    done: Option<UnboundedSender<()>>,
}

impl Runner {
    pub fn new(conn: zbus::Connection) -> Self {
        Runner { conn, done: None }
    }

    pub fn with_done(conn: zbus::Connection, done: UnboundedSender<()>) -> Self {
        Runner { conn, done: Some(done) }
    }

    /// The daemon's snapshot, or None when it is not running; a query with no
    /// daemon offers nothing rather than an error card.
    async fn snapshot(&self) -> Option<Value> {
        Daemon::new(self.conn.clone()).snapshot().await.ok()
    }
}

#[zbus::interface(name = "org.kde.krunner1")]
impl Runner {
    /// Sessions matching `query`: `Open <title> (<harness>, <machine>)`.
    #[zbus(name = "Match")]
    async fn matches(&self, query: String) -> Vec<(String, String, String, i32, f64, HashMap<String, OwnedValue>)> {
        let Some(snapshot) = self.snapshot().await else { return Vec::new() };
        let candidates = matching::candidates(&snapshot);
        matching::rank(&query, &candidates)
            .into_iter()
            .map(|row| {
                let properties = HashMap::<String, OwnedValue>::new();
                (row.id, row.text, row.icon, row.kind, row.relevance, properties)
            })
            .collect()
    }

    /// The session the user chose in KRunner.
    #[zbus(name = "Run")]
    async fn run(&self, match_id: String, _action_id: String) {
        if match_id.is_empty() {
            return;
        }
        if let Err(err) = Daemon::new(self.conn.clone()).focus(&match_id).await {
            // No id, no title: only the kind of failure goes to the journal.
            eprintln!("coucou-krunner: focus failed: {}", err.sentence());
        }
    }

    /// No actions: a result opens the session and that is all.
    #[zbus(name = "Actions")]
    async fn actions(&self) -> Vec<(String, String, String)> {
        Vec::new()
    }

    /// No configuration.
    #[zbus(name = "Config")]
    async fn config(&self) -> HashMap<String, OwnedValue> {
        HashMap::new()
    }

    /// Plasma 6 passes an activation token for windows the runner may open; we
    /// open none (the daemon focuses the session), so it is not kept.
    #[zbus(name = "SetActivationToken")]
    async fn set_activation_token(&self, _token: String) {}

    /// KRunner no longer needs this runner: let the binary exit.
    #[zbus(name = "Teardown")]
    async fn teardown(&self) {
        if let Some(done) = &self.done {
            let _ = done.send(());
        }
    }
}

/// Serve the runner at `path` on `conn`. The caller claims [`RUNNER_NAME`]
/// and waits for `done` (or a signal).
pub async fn serve(conn: &zbus::Connection, path: &str, done: Option<UnboundedSender<()>>) -> zbus::Result<()> {
    let runner = match done {
        Some(done) => Runner::with_done(conn.clone(), done),
        None => Runner::new(conn.clone()),
    };
    conn.object_server().at(path, runner).await.map(|_replaced| ())
}
