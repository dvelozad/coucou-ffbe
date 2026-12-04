//! coucoud: Coucou's headless daemon for KDE. It owns the session registry,
//! the approval queue, the links to herdr and the agents' relay, and serves
//! them on the session bus (kde/dbus/CONTRACT.md).

mod approvals;
mod caller;
mod changes;
mod chat;
mod codex;
mod companion;
mod dbus;
mod harnesses;
mod herdr;
mod integrations;
mod lab;
mod math;
mod recap;
mod registry;
mod remote;
mod screen;
mod storage;
mod transcript;
mod usage;
mod voice;

use std::sync::Arc;

pub const CONTRACT: &str = "1.10";
/// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
pub const BUS_NAME: &str = "org.coucou.Daemon";
pub const OBJECT_PATH: &str = "/org/coucou/Daemon";

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `coucoud hooks preview|install|remove <harness> [fingerprint]`: the same
    // plan and safe writer as Harnesses1, for a person at a terminal (there is
    // no UI page for it yet). install/remove need the fingerprint the preview
    // printed, so nothing is written that was not shown first.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("hooks") {
        return hooks_cli(&args[2..]);
    }
    let registry = Arc::new(registry::Registry::default());
    let conn = dbus::connect().await?;
    caller::init(&conn);
    herdr::start(registry.clone(), &conn).await?;
    // Before approvals: it listens to Approvals1's own signals and to the
    // registry changes of the feeds already started.
    recap::start(registry.clone(), &conn).await?;
    approvals::start(registry.clone(), &conn).await?;
    harnesses::start(&conn).await?;
    chat::start(&conn).await?;
    storage::start(&conn).await?;
    usage::start(&conn).await?;
    changes::start(registry.clone(), &conn).await?;
    // After approvals (it listens to Approvals1), before the name is claimed.
    companion::start(registry.clone(), &conn).await?;
    lab::start(&conn).await?;
    integrations::start(&conn).await?;
    voice::start(registry.clone(), &conn).await?;
    dbus::claim_name(&conn).await?;
    let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| BUS_NAME.to_string());
    eprintln!("coucoud {} (contract {CONTRACT}) on {name}", env!("CARGO_PKG_VERSION"));
    tokio::signal::ctrl_c().await?;
    Ok(())
}

fn hooks_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: coucoud hooks preview|install|remove <harness> [fingerprint]";
    let (verb, harness) = match (args.first(), args.get(1)) {
        (Some(v), Some(h)) => (v.as_str(), h.as_str()),
        _ => return Err(usage.into()),
    };
    let harnesses = harnesses::Harnesses::new();
    let out = match verb {
        "preview" => harnesses.preview(harness, true),
        "preview-remove" => harnesses.preview(harness, false),
        "install" | "remove" => {
            let fingerprint = args.get(2).ok_or(usage)?;
            harnesses.apply(harness, verb == "install", fingerprint)
        }
        _ => return Err(usage.into()),
    };
    match out {
        Ok(value) => {
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        }
        Err(err) => Err(format!("{err}").into()),
    }
}
