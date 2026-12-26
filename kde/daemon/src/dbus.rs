//! The bus surface (kde/dbus/*.xml). Each interface is a thin adapter over the
//! registry, the companion and the links; no logic lives here.
//!
//! `Daemon1` is the first interface registered, because every surface watches its
//! name: `Status` has to answer even while the companion is still starting, and
//! `Companion` says so plainly (`org.coucou.Error.Unavailable`) rather than
//! inventing a state. The companion, its settings and its reactions are in
//! `companion/`; this file only checks the caller, parses what arrived and names
//! the errors.

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{connection, interface};

use crate::companion::{self, settings::SettingsError};

/// At most this many paths in one OfferFiles call.
const MAX_OFFERED: usize = 64;
/// The last offer, for a Drop page that was not open when it was announced.
static OFFERED: Mutex<Option<Value>> = Mutex::new(None);

/// The screen side a Reveal came from, as the contract's word. Anything else is
/// "", which means no particular side.
fn edge_word(edge: &str) -> &'static str {
    match edge.trim() {
        "top" => "top",
        "bottom" => "bottom",
        "left" => "left",
        "right" => "right",
        "top-left" => "top-left",
        "top-right" => "top-right",
        "bottom-left" => "bottom-left",
        "bottom-right" => "bottom-right",
        _ => "",
    }
}

/// Only real, absolute paths, with the name and size the page shows. Never the
/// file's contents; nothing is read.
fn offer(paths: &[String]) -> Value {
    let files: Vec<Value> = paths
        .iter()
        .take(MAX_OFFERED)
        .filter_map(|path| {
            let path = path.trim();
            if path.is_empty() || path.len() > 4096 || !Path::new(path).is_absolute() {
                return None;
            }
            let meta = std::fs::metadata(path).ok()?;
            if !meta.is_file() && !meta.is_dir() {
                return None;
            }
            Some(json!({
                "path": path,
                "name": Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path),
                "size": meta.len(),
            }))
        })
        .collect();
    if files.is_empty() {
        json!({ "id": "", "files": [] })
    } else {
        let id = format!(
            "drop-{}",
            SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0)
        );
        json!({ "id": id, "files": files })
    }
}

struct Daemon1 {
    started: SystemTime,
}

/// Errors under the daemon's own name (kde/dbus/CONTRACT.md): a UI can tell "this
/// build does not know that key" from a bus failure, and nothing here borrows
/// `org.freedesktop.DBus.Error.*` for a decision the daemon made itself.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.coucou.Error")]
enum BusError {
    /// A bad argument: not JSON, an unknown key, a value out of range.
    Invalid(String),
    /// The caller is not a Coucou UI (CONTRACT.md, "Caller check").
    Refused(String),
    /// The daemon cannot answer now: the companion is not running, the settings
    /// file cannot be written.
    Unavailable(String),
}

impl From<SettingsError> for BusError {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::Invalid(reason) => BusError::Invalid(reason),
            SettingsError::Unavailable(reason) => BusError::Unavailable(reason),
        }
    }
}

#[interface(name = "org.coucou.Daemon1")]
impl Daemon1 {
    /// {version, contract, started, herdr:{connected, protocol, machines[]},
    ///  relay:{listening}, presenters, hex:{running}}
    #[zbus(name = "Status")]
    async fn status(&self) -> String {
        let started = self
            .started
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        let mut status = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "contract": crate::CONTRACT,
            "started": started,
        });
        let extra = match companion::current() {
            Some(companion) => companion.status_extra(),
            // Before the companion is up (or if it failed to start) the keys are
            // present and null: a UI reads a shape, not a missing key.
            None => json!({
                "herdr": { "connected": Value::Null, "protocol": Value::Null, "machines": [] },
                "relay": { "listening": Value::Null },
                "presenters": Value::Null,
                "hex": { "running": crate::voice::hex_running() },
            }),
        };
        if let (Some(map), Some(extra)) = (status.as_object_mut(), extra.as_object()) {
            map.extend(extra.clone());
        }
        status.to_string()
    }

    /// A formula typeset by LaTeX, as a cached transparent image (contract 1.3):
    /// {ok, path, width, height} in pixels, or {ok:false, error}. `color` is
    /// the text colour, "#rrggbb"; `scale` is pixels per TeX point (of a 10 pt
    /// document) in hundredths.
    #[zbus(name = "RenderMath")]
    async fn render_math(&self, tex: String, display: bool, color: String, scale: u32) -> String {
        crate::math::render(&tex, display, &color, scale).await.to_string()
    }

    /// Hold local files for the widget's Drop page (contract 1.9). Nothing is
    /// copied, moved or uploaded: the page still asks where.
    #[zbus(name = "OfferFiles")]
    async fn offer_files(
        &self,
        paths: Vec<String>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> String {
        let offer = offer(&paths);
        *OFFERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(offer.clone());
        if offer["id"].as_str().is_some_and(|id| !id.is_empty()) {
            if let Err(err) = Daemon1::files_offered(&emitter, &offer.to_string()).await {
                eprintln!("daemon: FilesOffered not emitted: {err}");
            }
        }
        offer.to_string()
    }

    /// Ask every UI to show itself (contract 1.11): the pointer reached a
    /// screen edge the user gave to Coucou. Not caller-checked: it opens what
    /// the user can already open with a click, and decides nothing.
    #[zbus(name = "Reveal")]
    async fn reveal(&self, edge: String, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        if let Err(err) = Daemon1::reveal_asked(&emitter, edge_word(&edge)).await {
            eprintln!("daemon: RevealAsked not emitted: {err}");
        }
    }

    /// The last offer, or an empty one.
    #[zbus(name = "OfferedFiles")]
    async fn offered_files(&self) -> String {
        OFFERED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .unwrap_or_else(|| json!({ "id": "", "files": [] }))
            .to_string()
    }

    /// The contract version this daemon serves; a UI refuses an unknown major.
    #[zbus(property, name = "ContractVersion")]
    async fn contract_version(&self) -> String {
        crate::CONTRACT.to_string()
    }

    /// Settings: the whole Settings JSON.
    #[zbus(name = "GetSettings")]
    async fn get_settings(&self) -> Result<String, BusError> {
        let companion = companion::current()
            .ok_or_else(|| BusError::Unavailable("the companion is not running".into()))?;
        Ok(companion.settings_json().to_string())
    }

    /// Settings: merges a JSON object of changed keys. Caller-checked, because
    /// this is the one Daemon1 method that changes what every surface shows.
    #[zbus(name = "SetSettings")]
    async fn set_settings(
        &self,
        changes: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Daemon1.SetSettings").await {
            return Err(BusError::Refused("caller".into()));
        }
        let changes: Value = serde_json::from_str(&changes)
            .map_err(|_| BusError::Invalid("changes is not JSON".into()))?;
        let companion = companion::current()
            .ok_or_else(|| BusError::Unavailable("the companion is not running".into()))?;
        let settings = companion.set_settings(&changes)?;
        // After the write, so a UI that reacts by reading the file sees what
        // this signal announced.
        let announced = settings.to_string();
        emit_settings_changed(&emitter, &announced).await;
        Ok(announced)
    }

    /// The overall state the character acts out, its unit, and each session's
    /// unit: {state, mood, asleep, companion:{dir,name}, units:{session: dir}}.
    #[zbus(name = "Companion")]
    async fn companion(&self) -> Result<String, BusError> {
        let companion = companion::current()
            .ok_or_else(|| BusError::Unavailable("the companion is not running".into()))?;
        Ok(companion.snapshot().to_string())
    }

    #[zbus(signal, name = "SettingsChanged")]
    async fn settings_changed(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

    /// greet | happy | alert | gulp | sleep | wake | dizzy | love | annoyed
    #[zbus(signal, name = "Reaction")]
    async fn reaction(emitter: &SignalEmitter<'_>, mood: &str) -> zbus::Result<()>;

    #[zbus(signal, name = "FilesOffered")]
    async fn files_offered(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

    /// top | bottom | left | right | top-left | top-right | bottom-left |
    /// bottom-right, or "" for no particular side.
    #[zbus(signal, name = "RevealAsked")]
    async fn reveal_asked(emitter: &SignalEmitter<'_>, edge: &str) -> zbus::Result<()>;
}

pub(crate) async fn emit_settings_changed(emitter: &SignalEmitter<'_>, json: &str) {
    if let Err(err) = Daemon1::settings_changed(emitter, json).await {
        eprintln!("daemon: SettingsChanged not emitted: {err}");
    }
}

/// The companion's own reactions go out on the same signal.
pub(crate) async fn emit_reaction(emitter: &SignalEmitter<'_>, mood: &str) {
    if let Err(err) = Daemon1::reaction(emitter, mood).await {
        eprintln!("daemon: Reaction not emitted: {err}");
    }
}

/// Connects to the session bus with Daemon1 served. The other interfaces are
/// added by their modules on the same object (`conn.object_server().at(…)`).
/// The name is claimed last, by `claim_name`, once every interface is in place.
pub async fn connect() -> zbus::Result<zbus::Connection> {
    connection::Builder::session()?
        .serve_at(crate::OBJECT_PATH, Daemon1 { started: SystemTime::now() })?
        .build()
        .await
}

pub async fn claim_name(conn: &zbus::Connection) -> zbus::Result<()> {
    let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| crate::BUS_NAME.to_string());
    conn.request_name(name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Daemon1 {
        Daemon1 { started: SystemTime::UNIX_EPOCH }
    }

    #[test]
    fn a_reveal_names_a_known_edge_or_none() {
        for edge in ["top", "bottom", "left", "right", "top-left", "top-right", "bottom-left", "bottom-right"] {
            assert_eq!(edge_word(edge), edge);
        }
        assert_eq!(edge_word(" right "), "right");
        assert_eq!(edge_word(""), "");
        assert_eq!(edge_word("centre"), "");
        assert_eq!(edge_word("right; rm -rf"), "");
    }

    /// The contract file is the source of truth: a method, signal or property
    /// renamed, dropped or invented here fails the build's tests, not the widget.
    #[test]
    fn the_interface_matches_the_frozen_xml() {
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Daemon1.xml"),
        )
        .expect("the frozen contract");
        let iface = daemon();
        let mut introspected = String::new();
        zbus::object_server::Interface::introspect_to_writer(&iface, &mut introspected, 0);

        let members = contract_members(&xml);
        for (kind, name) in &members {
            // zbus writes properties as `<property name="…"`; a read-only one is
            // still a member a UI can ask for.
            let needle = format!("<{kind} name=\"{name}\"");
            assert!(
                introspected.contains(&needle),
                "{kind} {name} is in the contract but not served:\n{introspected}"
            );
        }
        for line in introspected.lines().map(str::trim) {
            for kind in ["method", "signal", "property"] {
                if let Some(rest) = line.strip_prefix(&format!("<{kind} name=\"")) {
                    let name = rest.split('"').next().unwrap_or_default();
                    assert!(
                        members.iter().any(|(k, n)| *k == kind && n == name),
                        "served but not in the contract: {kind} {name}"
                    );
                }
            }
        }
    }

    /// `(method|signal|property, name)` from the contract XML, without a parser
    /// dependency (the same reading as `approvals::iface`'s test).
    fn contract_members(xml: &str) -> Vec<(&'static str, String)> {
        let mut members = Vec::new();
        for kind in ["method", "signal", "property"] {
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
        assert_eq!(BusError::Invalid("x".into()).name().as_str(), "org.coucou.Error.Invalid");
        assert_eq!(BusError::Refused("x".into()).name().as_str(), "org.coucou.Error.Refused");
        assert_eq!(BusError::Unavailable("x".into()).name().as_str(), "org.coucou.Error.Unavailable");
        assert_eq!(BusError::from(SettingsError::Invalid("x".into())).name().as_str(), "org.coucou.Error.Invalid");
    }

    #[tokio::test]
    async fn status_answers_without_a_companion() {
        let status: Value = serde_json::from_str(&daemon().status().await).expect("JSON");
        assert_eq!(status["contract"], crate::CONTRACT);
        assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(status["started"], 0);
        assert!(status["herdr"].is_object());
        assert!(status["relay"].is_object());
        assert!(status.get("presenters").is_some());
        assert_eq!(status["hex"]["running"], false);
    }

    #[tokio::test]
    async fn companion_and_settings_say_the_companion_is_not_running() {
        // No `start` in this test process: the bus surface must refuse rather
        // than answer an invented state.
        let companion = daemon().companion().await;
        let settings = daemon().get_settings().await;
        for result in [companion.map(|_| ()), settings.map(|_| ())] {
            match result {
                Err(BusError::Unavailable(_)) => {}
                other => panic!("expected Unavailable, got {other:?}"),
            }
        }
    }
}
