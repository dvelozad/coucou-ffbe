//! `coucou-krunner`: the KRunner D-Bus service (see `coucou_ctl::krunner`).
//!
//! KRunner starts it on demand through the service file the installer writes.
//! It exits on `Teardown` (KRunner no longer needs it) and on Ctrl-C; the next
//! query starts it again.

use coucou_ctl::krunner::{self, RUNNER_NAME, RUNNER_PATH};

#[tokio::main]
async fn main() {
    let conn = match zbus::Connection::session().await {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("coucou-krunner: no session bus: {err}");
            std::process::exit(1);
        }
    };
    let (done, mut closed) = tokio::sync::mpsc::unbounded_channel();
    if let Err(err) = krunner::serve(&conn, RUNNER_PATH, Some(done)).await {
        eprintln!("coucou-krunner: cannot serve {RUNNER_PATH}: {err}");
        std::process::exit(1);
    }
    if let Err(err) = conn.request_name(RUNNER_NAME).await {
        // A second instance is not an error worth a crash: the first answers.
        eprintln!("coucou-krunner: {RUNNER_NAME} is already owned: {err}");
        std::process::exit(1);
    }
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = closed.recv() => {}
    }
}
