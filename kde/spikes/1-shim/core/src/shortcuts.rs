// COPIED (type-only) from windows/src-tauri/src/shortcuts.rs, lines 100-117.
//
// Upstream's file registers global shortcuts through tauri-plugin-global-shortcut
// and a `Runtime`-generic AppHandle, which is out of bounds for this spike
// (no tauri-* crates). `settings.rs` names exactly one item from it,
// `shortcuts::Bindings`, in a serialized field, so the two types are copied and
// the rest is left behind. Behaviour is identical for settings.json
// (de)serialisation; nothing else here is used.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What the user chose for one action. An action missing from settings.json
/// uses its default; `keys` empty means no key at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Binding {
    pub keys: String,
    pub enabled: bool,
}

impl Default for Binding {
    fn default() -> Self {
        Self { keys: String::new(), enabled: true }
    }
}

/// `settings.shortcuts`: only the actions the user changed.
pub type Bindings = BTreeMap<String, Binding>;
