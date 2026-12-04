//! `org.coucou.Integrations1` (kde/dbus/org.coucou.Integrations1.xml): a thin
//! adapter. `Snapshot` reads the last answer and never goes to a tool itself;
//! `OpenUrl` and `Ping` are caller-checked because they start a program and make
//! a phone buzz. The other half of the contract's "caller check" — an
//! interpreter is never allowed — is `crate::caller`'s.

use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{interface, DBusError};

use super::{Failure, Integrations};

/// The contract's errors (CONTRACT.md). A message here names a URL or an id,
/// never anything GitHub wrote.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum BusError {
    Refused(String),
    Invalid(String),
    Unavailable(String),
}

impl From<Failure> for BusError {
    fn from(error: Failure) -> Self {
        match error {
            Failure::Invalid(message) => BusError::Invalid(message),
            Failure::Unavailable(message) => BusError::Unavailable(message),
        }
    }
}

pub struct Integrations1 {
    app: Arc<Integrations>,
}

impl Integrations1 {
    pub(super) fn new(app: Arc<Integrations>) -> Self {
        Integrations1 { app }
    }
}

#[interface(name = "org.coucou.Integrations1")]
impl Integrations1 {
    /// GitHub and the phone as the last round found them (JSON). A section that
    /// has not been read yet is absent; one whose tool is missing or not logged
    /// in is `available: false` with a `why`. Reading it keeps both sources
    /// awake for the next ten minutes and starts a round at once.
    #[zbus(name = "Snapshot")]
    async fn snapshot(&self) -> String {
        self.app.snapshot()
    }

    /// Opens a `https://github.com/…` link with `xdg-open`. Caller-checked: it
    /// starts a program on the user's desktop. Anything else is `Invalid`.
    #[zbus(name = "OpenUrl")]
    async fn open_url(
        &self,
        url: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Integrations1.OpenUrl").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        if !super::text::is_github_url(&url) {
            return Err(BusError::Invalid("only https://github.com/ links are opened".into()));
        }
        Ok(self.app.open_url(&url).await)
    }

    /// Pings a paired device from the last snapshot, so the user can find a
    /// pending approval on the phone. Caller-checked: it makes a phone buzz.
    /// False when that is not a device we know or the ping did not go.
    #[zbus(name = "Ping")]
    async fn ping(&self, device: String, #[zbus(header)] header: Header<'_>) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Integrations1.Ping").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.app.ping(&device).await.map_err(Into::into)
    }

    /// The whole snapshot, when it changed (at most once a minute).
    #[zbus(signal, name = "Changed")]
    async fn changed(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
}

pub(super) async fn emit_changed(emitter: &SignalEmitter<'_>, json: &str) {
    if let Err(error) = Integrations1::changed(emitter, json).await {
        eprintln!("integrations: Changed not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contract file is the source of truth: a method or signal renamed,
    /// dropped or invented here fails this test, not the widget.
    #[test]
    fn the_interface_matches_the_frozen_xml() {
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../dbus/org.coucou.Integrations1.xml"),
        )
        .expect("the frozen contract");
        let iface = Integrations1::new(Arc::new(Integrations::default()));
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
            for kind in ["method", "signal", "property"] {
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

    /// `(method|signal, name)` from the contract XML, without a parser
    /// dependency (the same reading as `lab::iface`'s test).
    fn contract_members(xml: &str) -> Vec<(&'static str, String)> {
        let mut members = Vec::new();
        for kind in ["method", "signal"] {
            let marker = format!("<{kind} name=\"");
            let mut rest = xml;
            while let Some(at) = rest.find(&marker) {
                rest = &rest[at + marker.len()..];
                if let Some(end) = rest.find('"') {
                    members.push((kind, rest[..end].to_string()));
                }
            }
        }
        members
    }

    #[tokio::test]
    async fn a_snapshot_before_any_round_is_empty() {
        let snapshot: serde_json::Value =
            serde_json::from_str(&Integrations1::new(Arc::new(Integrations::default())).snapshot().await)
                .expect("JSON");
        assert_eq!(snapshot, serde_json::json!({}));
    }

    #[test]
    fn the_errors_are_under_the_daemons_name() {
        use zbus::DBusError;
        assert_eq!(BusError::Refused("x".into()).name().as_str(), "org.coucou.Error.Refused");
        assert_eq!(BusError::Invalid("x".into()).name().as_str(), "org.coucou.Error.Invalid");
        assert_eq!(BusError::Unavailable("x".into()).name().as_str(), "org.coucou.Error.Unavailable");
        assert_eq!(
            BusError::from(Failure::Invalid("x".into())).name().as_str(),
            "org.coucou.Error.Invalid"
        );
    }
}
