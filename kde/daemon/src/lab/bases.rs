//! Where Mission Control is: the `missionControl` list in the daemon's own
//! settings (`~/.config/coucou/kde.json`).
//!
//! The companion owns that file, validates its addresses and applies a change
//! at once (`SetSettings`), so the lab reads the current value from it instead
//! of keeping a second copy of the settings code. A build with no companion
//! (a unit test) gets the same default the settings' own `Default` names.
//!
//! An **empty** list is a decision — "no Mission Control" — and means no request
//! at all, not the default address.

use serde_json::Value;

/// The default the settings module names, repeated here only for the case where
/// there is no companion to ask. Both must agree (see the report).
pub const DEFAULT: &str = "http://127.0.0.1:8811";
/// The settings refuse more than eight; a hand-edited file that slipped through
/// is cut here too.
const MAX_BASES: usize = 8;

/// The addresses in use now, in the order the user gave them. Empty means "do
/// not ask anything".
pub fn configured() -> Vec<String> {
    match crate::companion::current() {
        Some(companion) => from_settings(&companion.settings_json()),
        None => vec![DEFAULT.to_string()],
    }
}

/// The addresses in a settings object. Missing, not a list or unusable entries
/// fall back to the default; an empty list stays empty.
pub fn from_settings(settings: &Value) -> Vec<String> {
    let Some(list) = settings.get("missionControl").and_then(Value::as_array) else {
        return vec![DEFAULT.to_string()];
    };
    list.iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .take(MAX_BASES)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_list_is_read_in_order_and_bounded() {
        let list: Vec<String> = (0..12).map(|i| format!("http://127.0.0.1:90{i:02}")).collect();
        let settings = json!({ "missionControl": list });
        let bases = from_settings(&settings);
        assert_eq!(bases.len(), MAX_BASES);
        assert_eq!(bases[0], "http://127.0.0.1:9000");
        assert!(from_settings(&json!({ "missionControl": ["", "  ", "http://x:1"] })) == vec!["http://x:1".to_string()]);
    }

    #[test]
    fn an_empty_list_means_no_dashboard_and_a_missing_key_means_the_default() {
        assert!(from_settings(&json!({ "missionControl": [] })).is_empty());
        assert_eq!(from_settings(&json!({})), vec![DEFAULT.to_string()]);
        assert_eq!(from_settings(&json!({ "missionControl": "not a list" })), vec![DEFAULT.to_string()]);
    }

    #[test]
    fn every_address_in_use_is_non_empty() {
        // `configured()` reads the companion, which other tests in this binary do
        // start; only the invariant every caller depends on is asserted.
        for base in configured() {
            assert!(!base.trim().is_empty());
        }
    }
}
