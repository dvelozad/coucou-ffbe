//! The bus surface (kde/dbus/*.xml). Each interface is a thin adapter over the
//! registry and the links; no logic lives here.

use zbus::{connection, interface};

struct Daemon1 {
    started: std::time::SystemTime,
}

#[interface(name = "org.coucou.Daemon1")]
impl Daemon1 {
    async fn status(&self) -> String {
        let started = self.started.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "contract": crate::CONTRACT,
            "started": started,
        })
        .to_string()
    }

    #[zbus(property)]
    async fn contract_version(&self) -> String {
        crate::CONTRACT.to_string()
    }
}

/// Connects to the session bus with Daemon1 served. The other interfaces are
/// added by their modules on the same object (`conn.object_server().at(…)`).
/// The name is claimed last, by `claim_name`, once every interface is in place.
pub async fn connect() -> zbus::Result<zbus::Connection> {
    connection::Builder::session()?
        .serve_at(crate::OBJECT_PATH, Daemon1 { started: std::time::SystemTime::now() })?
        .build()
        .await
}

pub async fn claim_name(conn: &zbus::Connection) -> zbus::Result<()> {
    let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| crate::BUS_NAME.to_string());
    conn.request_name(name).await
}
