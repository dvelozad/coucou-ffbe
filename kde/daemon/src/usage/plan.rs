//! What a plan is in this daemon, and the few numeric rules both sources need.
//!
//! The contract's shape (kde/dbus/CONTRACT.md, "Added in 1.6"): one entry per
//! plan the user really has, one object per usage window. Nothing here invents a
//! number: a source that cannot answer returns `None`, and a window whose reset
//! time has passed is left out rather than shown as "0 %" (the daemon does not
//! know what happened after the provider reset it).

use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use super::time;

/// Numbers older than this are marked `stale`: both providers refresh while the
/// agent works (Claude Code every few seconds, Codex on every turn), so an old
/// figure is the last known one, not a reading of now.
pub const STALE_AFTER: Duration = Duration::from_secs(15 * 60);

/// A reset time further away than this is milliseconds in disguise, or garbage.
const MAX_RESET: Duration = Duration::from_secs(400 * 86_400);

/// Where a number came from. The contract also names `api`; this build has no
/// network source, so nothing produces it (kde/work/usage.REPORT.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Claude Code's own status line, relayed by `coucou-hook --statusline`.
    Statusline,
    /// A file the provider writes: Codex's session files under `~/.codex`.
    File,
    /// The user's own status line, read from the session's screen: Claude's
    /// plan when the relay is not installed (CONTRACT.md, source `screen`).
    Screen,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Statusline => "statusline",
            Source::File => "file",
            Source::Screen => "screen",
        }
    }
}

/// One window of a plan, as the provider reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Short enough for a pill: "5h", "7d".
    pub label: String,
    /// 0–100, already clamped.
    pub used_pct: f64,
    /// When this window starts again, when the source knows. A status line on a
    /// screen shows a percentage but not the reset time, and the contract says
    /// to leave the field out then rather than invent one.
    pub resets_at: Option<SystemTime>,
}

/// One plan the user has, with the windows its source reported.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Contract id: "claude" or "codex".
    pub id: &'static str,
    pub label: &'static str,
    pub source: Source,
    /// When the numbers were produced (not when they were read back).
    pub as_of: SystemTime,
    pub windows: Vec<Window>,
}

impl Plan {
    /// The contract's plan object, or `None` when every window is over: a plan
    /// with nothing true left to say is absent, as if it had no source.
    pub fn to_json(&self, now: SystemTime) -> Option<Value> {
        let windows: Vec<Value> = self
            .windows
            .iter()
            .filter(|window| window.resets_at.map_or(true, |reset| reset > now))
            .map(|window| {
                let mut object = serde_json::Map::new();
                object.insert("label".into(), Value::String(window.label.clone()));
                object.insert("usedPct".into(), json!(window.used_pct.clamp(0.0, 100.0)));
                // A source that does not know the reset time leaves the field
                // out; the contract does not allow a made-up one.
                if let Some(reset) = window.resets_at {
                    object.insert("resetsAt".into(), Value::String(time::rfc3339(reset)));
                }
                Value::Object(object)
            })
            .collect();
        if windows.is_empty() {
            return None;
        }
        Some(json!({
            "id": self.id,
            "label": self.label,
            "windows": windows,
            "source": self.source.as_str(),
            "asOf": time::rfc3339(self.as_of),
            "stale": is_stale(now, self.as_of),
        }))
    }
}

/// True when the numbers are older than [`STALE_AFTER`]. A timestamp from the
/// future (another machine's clock, a file copied in) is not stale.
pub fn is_stale(now: SystemTime, as_of: SystemTime) -> bool {
    now.duration_since(as_of).map(|age| age > STALE_AFTER).unwrap_or(false)
}

/// A used percentage as both providers write it: a number; below 0 or above 200
/// is not a percentage (100–200 is a plan over its limit, shown full).
pub fn percent(raw: &Value) -> Option<f64> {
    percent_number(raw.as_f64()?)
}

/// The same rule for a number already parsed out of a screen.
pub fn percent_number(pct: f64) -> Option<f64> {
    (pct.is_finite() && (0.0..=200.0).contains(&pct)).then(|| pct.min(100.0))
}

/// A reset time: epoch seconds, positive, no more than 400 days out.
pub fn reset_at(raw: &Value, now: SystemTime) -> Option<SystemTime> {
    let secs = raw.as_f64()?;
    if !secs.is_finite() || secs <= 0.0 || secs.fract() != 0.0 {
        return None;
    }
    let at = time::from_epoch_secs(secs as i64)?;
    (at <= now + MAX_RESET).then_some(at)
}

/// The label of a window of `minutes`: the two windows the providers name, then
/// a plain short form for any other length.
pub fn window_label(minutes: Option<f64>) -> Option<String> {
    let minutes = minutes.filter(|m| m.is_finite() && *m > 0.0)?.round() as u64;
    Some(match minutes {
        300 => "5h".to_string(),
        10_080 => "7d".to_string(),
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn now(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn window(label: &str, pct: f64, resets_at: SystemTime) -> Window {
        Window { label: label.into(), used_pct: pct, resets_at: Some(resets_at) }
    }

    fn open_window(label: &str, pct: f64) -> Window {
        Window { label: label.into(), used_pct: pct, resets_at: None }
    }

    fn plan(windows: Vec<Window>) -> Plan {
        Plan { id: "codex", label: "Codex", source: Source::File, as_of: now(1_000), windows }
    }

    #[test]
    fn the_shape_is_the_contracts() {
        let value = plan(vec![window("5h", 41.0, now(2_000))]).to_json(now(1_500)).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "label", "windows", "source", "asOf", "stale"]);
        assert_eq!(value["id"], "codex");
        assert_eq!(value["label"], "Codex");
        assert_eq!(value["source"], "file");
        assert_eq!(value["asOf"], time::rfc3339(now(1_000)));
        assert_eq!(value["stale"], false);
        let window = &value["windows"][0];
        let keys: Vec<&str> = window.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["label", "usedPct", "resetsAt"]);
        assert_eq!(window["label"], "5h");
        assert_eq!(window["usedPct"].as_f64(), Some(41.0));
        assert_eq!(window["resetsAt"], time::rfc3339(now(2_000)));
    }

    #[test]
    fn a_window_whose_reset_has_passed_is_not_a_number() {
        let mixed = plan(vec![window("5h", 41.0, now(900)), window("7d", 44.0, now(2_000))]);
        let value = mixed.to_json(now(1_000)).unwrap();
        assert_eq!(value["windows"].as_array().unwrap().len(), 1);
        assert_eq!(value["windows"][0]["label"], "7d");
        // Every window over: the plan is absent.
        let expired = plan(vec![window("5h", 41.0, now(900))]);
        assert!(expired.to_json(now(1_000)).is_none());
        assert!(plan(Vec::new()).to_json(now(1_000)).is_none());
    }

    #[test]
    fn a_window_without_a_reset_time_is_still_a_reading() {
        // The screen source knows the percentage but not when the window starts
        // again: `resetsAt` is absent, not invented, and the window never
        // expires on a reset time nobody gave.
        let screen = Plan {
            id: "claude",
            label: "Claude",
            source: Source::Screen,
            as_of: now(1_000),
            windows: vec![open_window("7d", 44.0)],
        };
        let value = screen.to_json(now(10_000)).unwrap();
        let window = &value["windows"][0];
        assert!(window.get("resetsAt").is_none(), "{window}");
        assert_eq!(window["usedPct"].as_f64(), Some(44.0));
        assert_eq!(value["source"], "screen");
    }

    #[test]
    fn percentages_and_reset_times_outside_their_range_are_refused() {
        assert_eq!(percent(&json!(0)), Some(0.0));
        assert_eq!(percent(&json!(150)), Some(100.0));
        assert_eq!(percent(&json!(-1)), None);
        assert_eq!(percent(&json!(201)), None);
        assert_eq!(percent(&json!("41")), None);
        assert_eq!(percent(&Value::Null), None);
        assert_eq!(percent_number(41.5), Some(41.5));
        assert_eq!(percent_number(f64::NAN), None);
        assert_eq!(percent_number(f64::INFINITY), None);
        assert_eq!(percent_number(150.0), Some(100.0));
        assert_eq!(percent_number(-0.1), None);

        let present = now(1_000_000);
        assert_eq!(reset_at(&json!(1_000_100), present), Some(now(1_000_100)));
        assert_eq!(reset_at(&json!(0), present), None);
        assert_eq!(reset_at(&json!(-5), present), None);
        assert_eq!(reset_at(&json!(1.5), present), None);
        // Milliseconds in disguise.
        assert_eq!(reset_at(&json!(1_000_100_000), present), None);
        assert_eq!(reset_at(&json!("1000"), present), None);
    }

    #[test]
    fn windows_are_labelled_in_the_short_form_a_pill_shows() {
        assert_eq!(window_label(Some(300.0)).as_deref(), Some("5h"));
        assert_eq!(window_label(Some(10_080.0)).as_deref(), Some("7d"));
        assert_eq!(window_label(Some(1440.0)).as_deref(), Some("1d"));
        assert_eq!(window_label(Some(90.0)).as_deref(), Some("90m"));
        assert_eq!(window_label(Some(0.0)), None);
        assert_eq!(window_label(None), None);
    }

    #[test]
    fn numbers_older_than_fifteen_minutes_are_stale_and_a_future_one_is_not() {
        let old = plan(vec![window("7d", 10.0, now(1_000_000))]);
        assert_eq!(old.to_json(now(1_000 + 15 * 60)).unwrap()["stale"], false);
        assert_eq!(old.to_json(now(1_000 + 15 * 60 + 1)).unwrap()["stale"], true);
        let mut future = old.clone();
        future.as_of = now(2_000);
        assert_eq!(future.to_json(now(1_000)).unwrap()["stale"], false);
    }
}
