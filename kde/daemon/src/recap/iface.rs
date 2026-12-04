//! `org.coucou.Recap1` (kde/dbus/org.coucou.Recap1.xml): a thin adapter.
//!
//! Read-only: the numbers are already in memory, and an unknown range is the
//! only way to fail. Nothing here writes the history or starts a process.

use std::sync::Arc;

use super::{clock::Range, Recap};

/// A bad `range` or `offset`. Under the daemon's own name, as CONTRACT.md says.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.coucou.Error")]
enum RecapError {
    Invalid(String),
    Unavailable(String),
}

pub struct Recap1 {
    app: Arc<Recap>,
}

impl Recap1 {
    pub(super) fn new(app: Arc<Recap>) -> Self {
        Self { app }
    }
}

#[zbus::interface(name = "org.coucou.Recap1")]
impl Recap1 {
    /// A Stats object (JSON) for "today", "week", "month" or "all".
    #[zbus(name = "Stats")]
    async fn stats(&self, range: String) -> Result<String, RecapError> {
        let range = Range::parse(&range)
            .ok_or_else(|| RecapError::Invalid("range must be today, week, month or all".into()))?;
        self.app
            .stats(range)
            .ok_or_else(|| RecapError::Unavailable("local time is unavailable".into()))
    }

    /// The recap of the week `offset` weeks ago (0 = this one), as JSON.
    #[zbus(name = "Week")]
    async fn week(&self, offset: i32) -> Result<String, RecapError> {
        let offset = u32::try_from(offset)
            .ok()
            .filter(|offset| *offset <= 520)
            .ok_or_else(|| RecapError::Invalid("offset must be between 0 and 520 weeks".into()))?;
        self.app
            .week(offset)
            .ok_or_else(|| RecapError::Unavailable("local time is unavailable".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "coucou-recap-iface-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temp dir");
        dir.join("kde-history.jsonl")
    }

    fn recap(name: &str) -> Arc<Recap> {
        Arc::new(Recap::at(temp(name), Arc::new(Registry::default())))
    }

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth: a method renamed, dropped
        // or served without being declared fails here, not in a UI.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Recap1.xml"),
        )
        .expect("the frozen contract");
        let iface = Recap1::new(recap("xml"));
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
    async fn a_bad_range_or_offset_is_an_invalid_error() {
        let iface = Recap1::new(recap("errors"));
        assert!(iface.stats("year".to_string()).await.is_err());
        assert!(iface.stats("".to_string()).await.is_err());
        assert!(iface.stats("all".to_string()).await.is_ok());
        assert!(iface.week(-1).await.is_err());
        assert!(iface.week(521).await.is_err());
        assert!(iface.week(0).await.is_ok());
    }
}
