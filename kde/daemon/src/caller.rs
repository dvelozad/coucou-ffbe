//! The caller check for methods that act on agents or other programs' files
//! (kde/dbus/CONTRACT.md, "Caller check"; spike 3 §6).
//!
//! The bus tells us the caller's pid; `/proc/<pid>/exe` tells us its program.
//! Only the UI programs are accepted, never an interpreter or a command-line
//! D-Bus tool. This keeps unrelated programs out; it cannot tell Coucou's
//! widget from other Plasma widgets (they all run in plasmashell), and a
//! program that can drive the desktop can still click. Every decision is
//! logged, so a wrong one is traceable.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use zbus::message::Header;

static CONN: OnceLock<zbus::Connection> = OnceLock::new();

/// Called once by main with the daemon's connection.
pub fn init(conn: &zbus::Connection) {
    let _ = CONN.set(conn.clone());
}

/// Programs that may never be allowed, whatever the configuration says:
/// anything that runs arbitrary code or sends arbitrary bus messages.
const NEVER: &[&str] = &[
    "qml", "qmlscene", "python", "python3", "perl", "ruby", "node", "bun", "deno", "sh", "bash", "zsh",
    "fish", "dash", "busctl", "gdbus", "dbus-send", "qdbus", "qdbus6", "dbus-monitor",
];

fn never(exe: &Path) -> bool {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // python3.14, ruby3.3 …
    let stem = name.split(|c: char| c.is_ascii_digit() || c == '.').next().unwrap_or(name);
    NEVER.contains(&name) || NEVER.contains(&stem)
}

/// The accepted programs: the Plasma shell, Coucou's own window, and with
/// COUCOUD_DEV_CALLERS=1 the widget viewer used in development. Extra exact
/// paths may be given in COUCOUD_ALLOW_EXE (colon-separated), never an
/// interpreter.
fn allow_list() -> Vec<PathBuf> {
    let mut list = vec![PathBuf::from("/usr/bin/plasmashell"), PathBuf::from("/usr/bin/coucou-window")];
    if let Some(home) = std::env::var_os("HOME") {
        list.push(PathBuf::from(home).join(".local/bin/coucou-window"));
    }
    if std::env::var("COUCOUD_DEV_CALLERS").as_deref() == Ok("1") {
        list.push(PathBuf::from("/usr/bin/plasmawindowed"));
    }
    if let Ok(extra) = std::env::var("COUCOUD_ALLOW_EXE") {
        list.extend(extra.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    }
    list.into_iter()
        .filter(|p| !never(p))
        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
        .collect()
}

/// Whether the program at `exe` may call a caller-checked method.
pub fn exe_allowed(exe: &Path, list: &[PathBuf]) -> bool {
    !never(exe) && list.iter().any(|allowed| allowed == exe)
}

/// The check, for a method call's header. Fails closed on any lookup error.
pub async fn allowed(header: &Header<'_>, method: &str) -> bool {
    let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
    let exe = match lookup(&sender).await {
        Ok(exe) => exe,
        Err(why) => {
            eprintln!("caller: refused {method} from {sender}: {why}");
            return false;
        }
    };
    let ok = exe_allowed(&exe, &allow_list());
    if !ok {
        eprintln!("caller: refused {method} from {sender} ({})", exe.display());
    }
    ok
}

async fn lookup(sender: &str) -> Result<PathBuf, String> {
    let conn = CONN.get().ok_or("no connection")?;
    if sender.is_empty() {
        return Err("no sender".into());
    }
    let dbus = zbus::fdo::DBusProxy::new(conn).await.map_err(|e| e.to_string())?;
    let name = zbus::names::BusName::try_from(sender.to_string()).map_err(|e| e.to_string())?;
    let pid = dbus.get_connection_unix_process_id(name).await.map_err(|e| e.to_string())?;
    std::fs::read_link(format!("/proc/{pid}/exe")).map_err(|e| format!("pid {pid}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreters_and_bus_tools_are_never_allowed() {
        for exe in ["/usr/bin/python3.14", "/usr/lib64/qt6/bin/qml", "/usr/bin/busctl", "/usr/bin/gdbus", "/bin/sh"] {
            let p = PathBuf::from(exe);
            assert!(!exe_allowed(&p, &[p.clone()]), "{exe} must never pass, even if listed");
        }
    }

    #[test]
    fn only_listed_programs_pass() {
        let list = vec![PathBuf::from("/usr/bin/plasmashell")];
        assert!(exe_allowed(Path::new("/usr/bin/plasmashell"), &list));
        assert!(!exe_allowed(Path::new("/usr/bin/plasmawindowed"), &list));
        assert!(!exe_allowed(Path::new("/tmp/plasmashell"), &list));
    }
}
