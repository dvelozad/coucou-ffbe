//! `org.coucou.Lab1` (kde/dbus/org.coucou.Lab1.xml): a thin adapter.
//!
//! `Snapshot` is a read of the last answer Mission Control gave; it cannot fail
//! and it never goes to the network itself — an unreachable dashboard is
//! `reachable: false` with the last good sections still in place, not an error.
//! A UI's call is also what tells the poller somebody is looking (see
//! [`super::Lab::snapshot`]).

use std::sync::Arc;

use zbus::object_server::SignalEmitter;
use zbus::interface;

use super::Lab;

pub struct Lab1 {
    app: Arc<Lab>,
}

impl Lab1 {
    pub(super) fn new(app: Arc<Lab>) -> Self {
        Lab1 { app }
    }
}

#[interface(name = "org.coucou.Lab1")]
impl Lab1 {
    /// Mail, calendar, cluster jobs, goals and deadlines as the dashboard last
    /// served them (JSON). Reading it keeps the dashboard polled for the next
    /// five minutes.
    #[zbus(name = "Snapshot")]
    async fn snapshot(&self) -> String {
        self.app.snapshot()
    }

    /// The whole snapshot, when it changed (at most once a minute).
    #[zbus(signal, name = "Changed")]
    async fn changed(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
}

pub(super) async fn emit_changed(emitter: &SignalEmitter<'_>, json: &str) {
    if let Err(error) = Lab1::changed(emitter, json).await {
        eprintln!("lab: Changed not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::tests::test_lab;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth: a method or signal renamed,
        // dropped or served without being declared fails here, not in the widget.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Lab1.xml"),
        )
        .expect("the frozen contract");
        let iface = Lab1::new(test_lab());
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
    async fn a_snapshot_before_any_answer_is_unreachable_and_empty() {
        let snapshot: serde_json::Value =
            serde_json::from_str(&Lab1::new(test_lab()).snapshot().await).expect("JSON");
        assert_eq!(snapshot, serde_json::json!({ "reachable": false, "asOf": null }));
    }
}
