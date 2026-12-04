//! coucoud: Coucou's headless daemon for KDE. It owns the session registry,
//! the approval queue, the links to herdr and the agents' relay, and serves
//! them on the session bus (kde/dbus/CONTRACT.md).

mod approvals;
mod caller;
mod chat;
mod companion;
mod dbus;
mod harnesses;
mod herdr;
mod registry;
mod storage;
mod voice;

use std::sync::Arc;

pub const CONTRACT: &str = "1.1";
/// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
pub const BUS_NAME: &str = "org.coucou.Daemon";
pub const OBJECT_PATH: &str = "/org/coucou/Daemon";

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let registry = Arc::new(registry::Registry::default());
    let conn = dbus::connect().await?;
    caller::init(&conn);
    herdr::start(registry.clone(), &conn).await?;
    approvals::start(registry.clone(), &conn).await?;
    harnesses::start(&conn).await?;
    chat::start(&conn).await?;
    storage::start(&conn).await?;
    // After approvals (it listens to Approvals1), before the name is claimed.
    companion::start(registry.clone(), &conn).await?;
    voice::start(registry.clone(), &conn).await?;
    dbus::claim_name(&conn).await?;
    let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| BUS_NAME.to_string());
    eprintln!("coucoud {} (contract {CONTRACT}) on {name}", env!("CARGO_PKG_VERSION"));
    tokio::signal::ctrl_c().await?;
    Ok(())
}
