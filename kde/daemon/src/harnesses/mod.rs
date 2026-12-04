//! The harness registry, the hook installers and `org.coucou.Harnesses1`
//! (DESIGN.md 5.4 and 6.1; CONTRACT.md).
//!
//! Four jobs, in four files:
//!
//! * `registry` — the shipped `harnesses.toml` and the user's overlay: variants
//!   as data, plus `classify`, which names the variant a pane is running;
//! * `install` — one entry's HookPlan, the apply through the safe writer, and
//!   what the config says afterwards;
//! * `status` — the contract's `Harness` row;
//! * `iface` — `org.coucou.Harnesses1`, a thin adapter that does the caller
//!   check and maps failures to `org.coucou.Error.*`.
//!
//! The registry is re-read on every call: the file is small, edits should not
//! need a daemon restart, and there is then nothing to invalidate.

mod iface;
mod install;
pub mod registry;
mod status;

#[cfg(test)]
mod tests;

pub use registry::Registry;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

/// What can go wrong before a failure becomes a D-Bus error (CONTRACT.md,
/// errors). Each variant is one `org.coucou.Error.*` name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NotFound(String),
    Refused(String),
    Invalid(String),
    // Part of the contract's error set; nothing here is unavailable by nature.
    #[allow(dead_code)]
    Unavailable(String),
    Stale(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Failure::NotFound(message)
            | Failure::Refused(message)
            | Failure::Invalid(message)
            | Failure::Unavailable(message)
            | Failure::Stale(message) => message,
        };
        f.write_str(message)
    }
}

pub struct Harnesses {
    /// `~/.config/coucou/harnesses.toml`.
    user_path: PathBuf,
    /// The home entry paths are expanded with and display paths shortened
    /// against (`~`).
    home: PathBuf,
}

impl Harnesses {
    pub fn new() -> Self {
        Harnesses { user_path: Registry::user_path(), home: coucou_core::platform::home_dir() }
    }

    /// A registry whose home is `home` — what every test uses, never the real
    /// one.
    #[cfg(test)]
    pub fn in_home(home: &std::path::Path) -> Self {
        Harnesses {
            user_path: home.join(".config").join("coucou").join("harnesses.toml"),
            home: home.to_path_buf(),
        }
    }

    fn registry(&self) -> Registry {
        let registry = Registry::load(&self.home, &self.user_path);
        if let Some(error) = &registry.error {
            // Never the path (privacy, README rule 7): the user owns one file.
            eprintln!("harnesses: {}", error.replace('\n', " "));
        }
        registry
    }

    /// The registry with each entry's install state: a JSON array of `Harness`.
    pub fn list(&self) -> String {
        let registry = self.registry();
        let rows: Vec<Value> = registry
            .entries
            .iter()
            .map(|entry| serde_json::to_value(status::of(entry)).unwrap_or(Value::Null))
            .collect();
        Value::Array(rows).to_string()
    }

    /// The change installing (or removing) Coucou's hooks would make: a
    /// `HookPlan`. Writes nothing.
    pub fn preview(&self, harness: &str, install: bool) -> Result<Value, Failure> {
        let registry = self.registry();
        let entry = registry.get(harness).ok_or_else(|| unknown(harness))?;
        install::preview(entry, install, &self.home)
    }

    /// Applies exactly the plan that was previewed. The fingerprint is the one
    /// the caller looked at; a config that moved since is refused with `Stale`.
    pub fn apply(&self, harness: &str, install: bool, fingerprint: &str) -> Result<Value, Failure> {
        let registry = self.registry();
        let entry = registry.get(harness).ok_or_else(|| unknown(harness))?;
        install::apply(entry, install, fingerprint, &self.home)
    }
}

impl Default for Harnesses {
    fn default() -> Self {
        Self::new()
    }
}

fn unknown(harness: &str) -> Failure {
    Failure::NotFound(format!("no harness {harness:?} in the registry"))
}

/// Serves `org.coucou.Harnesses1` on the daemon's connection. Returns once the
/// interface is registered; nothing here runs in the background.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let app = Arc::new(Harnesses::new());
    conn.object_server().at(crate::OBJECT_PATH, iface::Harnesses1::new(app)).await?;
    Ok(())
}
