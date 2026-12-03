//! The relay server and the approval queue (DESIGN.md 5.3; spike 4).
//! Owner: Phase 1 worker "approvals". Feeds the registry; serves Approvals1.

use std::sync::Arc;

use crate::registry::Registry;


/// Starts the relay socket and the queue, and serves org.coucou.Approvals1. Returns once the interface is registered.
pub async fn start(_registry: Arc<Registry>, _conn: &zbus::Connection) -> zbus::Result<()> {
    Ok(())
}
