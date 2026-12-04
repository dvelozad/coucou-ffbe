//! `org.coucou.Usage1` (kde/dbus/org.coucou.Usage1.xml): a thin adapter.
//!
//! Reads only, and nothing here can fail: the daemon answers with the plan
//! numbers it has, and an absent plan is an absent plan — never an error and
//! never a zero. A UI that gets a snapshot it does not understand can only be
//! looking at a newer contract, which is what `ContractVersion` is for.

use std::sync::Arc;

use zbus::object_server::SignalEmitter;
use zbus::interface;

use super::Usage;

pub struct Usage1 {
    app: Arc<Usage>,
}

impl Usage1 {
    pub(super) fn new(app: Arc<Usage>) -> Self {
        Usage1 { app }
    }
}

#[interface(name = "org.coucou.Usage1")]
impl Usage1 {
    /// The plans the user has, with their usage windows: a UsageSnapshot (JSON).
    #[zbus(name = "Snapshot")]
    async fn snapshot(&self) -> String {
        self.app.snapshot()
    }

    /// The whole snapshot, when a number in it changed (at most once a minute).
    #[zbus(signal, name = "Changed")]
    async fn changed(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
}

pub(super) async fn emit_changed(emitter: &SignalEmitter<'_>, json: &str) {
    if let Err(error) = Usage1::changed(emitter, json).await {
        eprintln!("usage: Changed not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth: a method or signal renamed,
        // dropped or served without being declared fails here, not in the widget.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Usage1.xml"),
        )
        .expect("the frozen contract");
        let app = Arc::new(Usage::in_home(std::path::Path::new("/nonexistent")));
        let iface = Usage1::new(app);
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
                    members.push((kind, rest[..end].to_string()));
                }
            }
        }
        members
    }

    #[tokio::test]
    async fn a_snapshot_without_a_source_names_no_plan() {
        let app = Arc::new(Usage::in_home(std::path::Path::new("/nonexistent")));
        let snapshot: serde_json::Value = serde_json::from_str(&Usage1::new(app).snapshot().await).expect("JSON");
        assert_eq!(snapshot, serde_json::json!({ "plans": [] }));
    }
}
