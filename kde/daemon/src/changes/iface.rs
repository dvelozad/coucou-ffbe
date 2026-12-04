//! `org.coucou.Changes1` (kde/dbus/org.coucou.Changes1.xml): a thin adapter.
//!
//! `Diff` is a read and is not caller-checked. `OpenEditor` starts a program on
//! the user's desktop, so it is caller-checked exactly like the other methods
//! that act on the user's files (`kde/daemon/src/caller.rs`); a refused call is
//! `org.coucou.Error.Refused` and nothing is started.

use std::sync::Arc;

use zbus::interface;
use zbus::message::Header;

use super::{Changes, Failure};

pub struct Changes1 {
    app: Arc<Changes>,
}

impl Changes1 {
    pub(super) fn new(app: Arc<Changes>) -> Self {
        Changes1 { app }
    }
}

#[interface(name = "org.coucou.Changes1")]
impl Changes1 {
    /// The session's whole change set, as the contract's JSON object.
    #[zbus(name = "Diff")]
    async fn diff(&self, session: String) -> Result<String, Failure> {
        Ok(self.app.diff(&session).await?.to_string())
    }

    /// Opens the session's folder in the editor. Caller-checked.
    #[zbus(name = "OpenEditor")]
    async fn open_editor(
        &self,
        session: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<bool, Failure> {
        if !crate::caller::allowed(&header, "Changes1.OpenEditor").await {
            return Err(Failure::Refused("caller".into()));
        }
        self.app.open_editor(&session).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    fn iface() -> Changes1 {
        Changes1::new(Arc::new(Changes::new(Arc::new(Registry::default()))))
    }

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth: a method renamed, dropped or
        // served without being declared fails here, not in the widget.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Changes1.xml"),
        )
        .expect("the frozen contract");
        let iface = iface();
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
    async fn an_unknown_session_is_not_found() {
        match iface().diff("local/claude/nothing".into()).await {
            Err(Failure::NotFound(_)) => {}
            other => panic!("expected NotFound, got {other:?}"),
        }
    }
}
