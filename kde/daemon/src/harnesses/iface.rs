//! `org.coucou.Harnesses1` (kde/dbus/org.coucou.Harnesses1.xml): a thin
//! adapter. Each method either reads (no caller check — a harness list is not
//! sensitive) or hands the work to [`Harnesses`] after the caller check the
//! contract requires (`ApplyInstall`, `ApplyRemove`).

use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{interface, DBusError};

use super::{Failure as Inner, Harnesses};

/// The contract's errors (CONTRACT.md). The message is for the caller; the
/// daemon's log says what it refused and why, never a config path.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum BusError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
    Stale(String),
}

impl From<Inner> for BusError {
    fn from(error: Inner) -> Self {
        match error {
            Inner::NotFound(message) => BusError::NotFound(message),
            Inner::Refused(message) => BusError::Refused(message),
            Inner::Invalid(message) => BusError::Invalid(message),
            Inner::Unavailable(message) => BusError::Unavailable(message),
            Inner::Stale(message) => BusError::Stale(message),
        }
    }
}

pub struct Harnesses1 {
    app: Arc<Harnesses>,
}

impl Harnesses1 {
    pub(super) fn new(app: Arc<Harnesses>) -> Self {
        Harnesses1 { app }
    }
}

#[interface(name = "org.coucou.Harnesses1")]
impl Harnesses1 {
    /// The registry with each entry's install state: a JSON array of Harness.
    #[zbus(name = "List")]
    async fn list(&self) -> String {
        self.app.list()
    }

    /// The change installing Coucou's hooks would make (HookPlan JSON). Writes
    /// nothing.
    #[zbus(name = "PreviewInstall")]
    async fn preview_install(&self, harness: String) -> Result<String, BusError> {
        Ok(self.app.preview(&harness, true)?.to_string())
    }

    /// Applies exactly the plan previewed, if its fingerprint still matches.
    #[zbus(name = "ApplyInstall")]
    async fn apply_install(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        harness: String,
        fingerprint: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Harnesses1").await {
            return Err(BusError::Refused("only Coucou's own windows may install hooks".into()));
        }
        let value = self.app.apply(&harness, true, &fingerprint)?;
        announce(&emitter).await;
        Ok(value.to_string())
    }

    /// The change removing them would make (HookPlan JSON). Writes nothing.
    #[zbus(name = "PreviewRemove")]
    async fn preview_remove(&self, harness: String) -> Result<String, BusError> {
        Ok(self.app.preview(&harness, false)?.to_string())
    }

    /// Removes Coucou's entries and nothing else, if the fingerprint matches.
    #[zbus(name = "ApplyRemove")]
    async fn apply_remove(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        harness: String,
        fingerprint: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Harnesses1").await {
            return Err(BusError::Refused("only Coucou's own windows may remove hooks".into()));
        }
        let value = self.app.apply(&harness, false, &fingerprint)?;
        announce(&emitter).await;
        Ok(value.to_string())
    }

    /// Some entry's install state changed: take a new `List`.
    #[zbus(signal, name = "Changed")]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Every apply is followed by `Changed`, so a settings page can take a new
/// `List` without polling. A failed signal is not worth failing the call the
/// file was already written by.
async fn announce(emitter: &SignalEmitter<'_>) {
    if let Err(error) = Harnesses1::changed(emitter).await {
        eprintln!("harnesses: Changed not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harnesses::Harnesses;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth; this fails if a method or
        // signal is renamed, dropped or served without being declared.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Harnesses1.xml"),
        )
        .expect("the frozen contract");
        let app = Arc::new(Harnesses::in_home(std::path::Path::new("/nonexistent")));
        let iface = Harnesses1::new(app);
        let mut introspected = String::new();
        zbus::object_server::Interface::introspect_to_writer(&iface, &mut introspected, 0);

        let contract = contract_members(&xml);
        for (kind, name) in &contract {
            let needle = format!("<{kind} name=\"{name}\"");
            assert!(
                introspected.contains(&needle),
                "{kind} {name} is in the contract but not served:\n{introspected}"
            );
        }
        for line in introspected.lines().map(str::trim) {
            for kind in ["method", "signal"] {
                if let Some(rest) = line.strip_prefix(&format!("<{kind} name=\"")) {
                    let name = rest.split('"').next().unwrap_or_default();
                    assert!(
                        contract.iter().any(|(k, n)| *k == kind && *n == name),
                        "served but not in the contract: {kind} {name}"
                    );
                }
            }
        }
    }

    /// `(method|signal, name)` from the contract XML, without a parser dependency.
    fn contract_members(xml: &str) -> Vec<(&'static str, String)> {
        let mut members = Vec::new();
        for kind in ["method", "signal"] {
            let marker = format!("<{kind} name=\"");
            let mut rest = xml;
            while let Some(at) = rest.find(&marker) {
                rest = &rest[at + marker.len()..];
                if let Some(end) = rest.find('"') {
                    let static_kind = if kind == "method" { "method" } else { "signal" };
                    members.push((static_kind, rest[..end].to_string()));
                }
            }
        }
        members
    }
}
