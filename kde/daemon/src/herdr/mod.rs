//! The herdr link (DESIGN.md 5.5; kde/spikes/2-herdr-events/REPORT.md §8).
//! Owner: Phase 1 worker "herdr". Feeds the registry; serves pane actions.

use std::sync::Arc;

use crate::registry::Registry;


/// Starts the link in the background, and serves org.coucou.Sessions1 (its
/// methods and its Changed/Removed/TopologyChanged signals from the registry). Returns once the interface is registered.
pub async fn start(_registry: Arc<Registry>, _conn: &zbus::Connection) -> zbus::Result<()> {
    Ok(())
}
