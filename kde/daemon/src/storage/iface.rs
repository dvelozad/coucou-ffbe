//! `org.coucou.Storage1` (kde/dbus/org.coucou.Storage1.xml): a thin adapter.
//!
//! Reads need no caller check. The four that can put a file on someone else's
//! machine or make it reachable — `SetProject`, `FileTo`, `Upload`, `ShareLink`
//! — do (CONTRACT.md, "Caller check", behaviour 7), and every failure becomes
//! one of `org.coucou.Error.*`.

use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{interface, DBusError};

use super::{Failure as Inner, Storage};

/// The contract's errors. The message is for the caller; the daemon's log says
/// what was refused, never a path from the account.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum BusError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
    Stale(String),
}

impl From<Inner> for BusError {
    fn from(error: Inner) -> Self {
        match error {
            Inner::NotFound(message) => BusError::NotFound(message),
            Inner::Refused(message) => BusError::Refused(message),
            Inner::Invalid(message) => BusError::Invalid(message),
            Inner::Unavailable(message) => BusError::Unavailable(message),
            Inner::Stale(message) => BusError::Stale(message),
        }
    }
}

pub struct Storage1 {
    app: Arc<Storage>,
}

impl Storage1 {
    pub(super) fn new(app: Arc<Storage>) -> Self {
        Storage1 { app }
    }
}

#[interface(name = "org.coucou.Storage1")]
impl Storage1 {
    /// Each provider's state: a StorageStatus (JSON).
    #[zbus(name = "Status")]
    async fn status(&self) -> String {
        self.app.status_json().await
    }

    /// The project register: a JSON array of Project.
    #[zbus(name = "Projects")]
    async fn projects(&self) -> String {
        self.app.projects_json()
    }

    /// Create or replace one Project (JSON). Caller-checked.
    ///
    /// `Changed` is emitted by the storage object itself once the file is
    /// written, so this adapter does not send a second one.
    #[zbus(name = "SetProject")]
    async fn set_project(&self, #[zbus(header)] header: Header<'_>, json: String) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Storage1.SetProject").await {
            return Err(BusError::Refused("only Coucou's own windows may change a project".into()));
        }
        let saved = self.app.set_project(&json).await?;
        Ok(saved.to_json().to_string())
    }

    /// The newest files in a project's cloud folders. `""` means every project.
    #[zbus(name = "Recent")]
    async fn recent(&self, project: String, limit: u32) -> Result<String, BusError> {
        Ok(self.app.recent_json(&project, limit).await?)
    }

    /// Copy files into a project's cloud folder. Caller-checked.
    #[zbus(name = "FileTo")]
    async fn file_to(
        &self,
        #[zbus(header)] header: Header<'_>,
        paths: Vec<String>,
        project: String,
        subdir: String,
        options: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Storage1.FileTo").await {
            return Err(BusError::Refused("only Coucou's own windows may send a file".into()));
        }
        Ok(self.app.file_to(&paths, &project, &subdir, &options).await?)
    }

    /// Copy files to a provider path such as `gdrive:Shared/results`.
    /// Caller-checked.
    #[zbus(name = "Upload")]
    async fn upload(
        &self,
        #[zbus(header)] header: Header<'_>,
        paths: Vec<String>,
        target: String,
        options: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Storage1.Upload").await {
            return Err(BusError::Refused("only Coucou's own windows may send a file".into()));
        }
        Ok(self.app.upload(&paths, &target, &options).await?)
    }

    /// A share link for a file already in Dropbox or on an rclone remote.
    /// Caller-checked: a link can make a file reachable by others.
    #[zbus(name = "ShareLink")]
    async fn share_link(&self, #[zbus(header)] header: Header<'_>, path: String) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Storage1.ShareLink").await {
            return Err(BusError::Refused("only Coucou's own windows may make a link".into()));
        }
        Ok(self.app.share_link(&path).await?)
    }

    /// Show a local file in the file manager.
    #[zbus(name = "Reveal")]
    async fn reveal(&self, path: String) -> Result<(), BusError> {
        Ok(self.app.reveal(&path).await?)
    }

    /// json: {job, done, total, bytes, totalBytes, file}
    #[zbus(signal, name = "JobProgress")]
    async fn job_progress(emitter: &SignalEmitter<'_>, job: &str, json: &str) -> zbus::Result<()>;

    /// json: {job, ok, files:[{from, to}], error?}
    #[zbus(signal, name = "JobDone")]
    async fn job_done(emitter: &SignalEmitter<'_>, job: &str, json: &str) -> zbus::Result<()>;

    /// Status or projects changed: read them again.
    #[zbus(signal, name = "Changed")]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

pub(super) async fn emit_progress(emitter: &SignalEmitter<'_>, job: &str, json: &str) {
    if let Err(error) = Storage1::job_progress(emitter, job, json).await {
        eprintln!("storage: JobProgress not emitted: {error}");
    }
}

pub(super) async fn emit_done(emitter: &SignalEmitter<'_>, job: &str, json: &str) {
    if let Err(error) = Storage1::job_done(emitter, job, json).await {
        eprintln!("storage: JobDone not emitted: {error}");
    }
}

pub(super) async fn emit_changed(emitter: &SignalEmitter<'_>) {
    if let Err(error) = Storage1::changed(emitter).await {
        eprintln!("storage: Changed not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth; this fails if a method or
        // signal is renamed, dropped or served without being declared.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Storage1.xml"),
        )
        .expect("the frozen contract");
        let app = Arc::new(Storage::in_home(
            std::path::Path::new("/nonexistent"),
            Arc::new(crate::storage::cli::fake::Fake::new()),
        ));
        let iface = Storage1::new(app);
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

    #[test]
    fn the_errors_are_under_the_daemons_name() {
        use zbus::DBusError;
        for (error, name) in [
            (BusError::Invalid("x".into()), "org.coucou.Error.Invalid"),
            (BusError::Refused("x".into()), "org.coucou.Error.Refused"),
            (BusError::NotFound("x".into()), "org.coucou.Error.NotFound"),
            (BusError::Unavailable("x".into()), "org.coucou.Error.Unavailable"),
        ] {
            assert_eq!(error.name().as_str(), name);
        }
    }
}
