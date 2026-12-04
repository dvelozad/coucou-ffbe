//! Claude's plan numbers: the `rate_limits` Claude Code hands its status line
//! command, which the relay (`coucou-hook --statusline`, windows/hook/src/
//! statusline.rs) forwards to the daemon as a `StatusLine` hook event
//! (CONTRACT.md 1.6; docs/kde/FEATURES.md 3.7.2).
//!
//! Pro and Max plans only: an API-key account gets no `rate_limits`, and then
//! there is no entry at all — the relay sends nothing rather than zeros. Upstream
//! parses the same two windows and keeps them in the webview's localStorage; the
//! daemon keeps the last numbers it was given in its own 0600 file instead, so a
//! restart does not blank the gauge.

use std::time::SystemTime;

use serde_json::{json, Value};

use super::plan::{percent, reset_at, Plan, Source, Window};

/// Claude Code's windows, in the order the card shows them. Anything else it
/// may add later (`seven_day_opus` today) is not the account's plan.
const WINDOWS: [(&str, &str); 2] = [("five_hour", "5h"), ("seven_day", "7d")];

/// The plan from one relayed status line call. `as_of` is when the daemon
/// received it: the payload carries no timestamp of its own.
pub fn from_event(payload: &Value, as_of: SystemTime, now: SystemTime) -> Option<Plan> {
    let limits = payload.get("rate_limits").filter(|value| value.is_object())?;
    from_rate_limits(limits, as_of, now)
}

/// The plan from a `rate_limits` object. `None` when it holds neither window.
pub fn from_rate_limits(limits: &Value, as_of: SystemTime, now: SystemTime) -> Option<Plan> {
    let windows: Vec<Window> = WINDOWS
        .iter()
        .filter_map(|(key, label)| {
            let window = limits.get(*key)?;
            Some(Window {
                label: (*label).to_string(),
                used_pct: percent(window.get("used_percentage")?)?,
                resets_at: reset_at(window.get("resets_at")?, now)?,
            })
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(Plan { id: "claude", label: "Claude", source: Source::Statusline, as_of, windows })
}

/// What the cache file keeps for Claude: the numbers, where they came from, and
/// when. Epoch seconds, so the file does not depend on the daemon's formatting.
pub fn to_cache(plan: &Plan) -> Value {
    let windows: Vec<Value> = plan
        .windows
        .iter()
        .filter_map(|window| {
            Some(json!({
                "label": window.label,
                "usedPct": window.used_pct,
                "resetsAt": super::time::epoch_secs(window.resets_at)?,
            }))
        })
        .collect();
    json!({
        "source": plan.source.as_str(),
        "asOf": super::time::epoch_secs(plan.as_of),
        "windows": windows,
    })
}

/// The plan the cache file holds, read as leniently as the rest of the daemon's
/// own files: one entry that does not make sense is dropped, never the file.
/// The source in the file is ignored: this build's Claude numbers only ever come
/// from the status line.
pub fn from_cache(value: &Value, now: SystemTime) -> Option<Plan> {
    let as_of = super::time::from_epoch_secs(value.get("asOf")?.as_i64()?)?;
    let windows: Vec<Window> = value
        .get("windows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|window| {
            let label = window.get("label")?.as_str()?;
            if label.is_empty() || label.chars().count() > 8 {
                return None;
            }
            Some(Window {
                label: label.to_string(),
                used_pct: percent(window.get("usedPct")?)?,
                resets_at: reset_at(window.get("resetsAt")?, now)?,
            })
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(Plan { id: "claude", label: "Claude", source: Source::Statusline, as_of, windows })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn now(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn event(five_hour: Value, seven_day: Value) -> Value {
        json!({
            "hook_event_name": "StatusLine",
            "session_id": "s1",
            // Never read: the relay strips everything else before it gets here.
            "cwd": "/somewhere",
            "rate_limits": { "five_hour": five_hour, "seven_day": seven_day },
        })
    }

    #[test]
    fn both_windows_of_a_status_line_call_become_the_plan() {
        let payload = event(
            json!({ "used_percentage": 41, "resets_at": 1_000_600 }),
            json!({ "used_percentage": 44, "resets_at": 1_500_000 }),
        );
        let plan = from_event(&payload, now(1_000), now(1_000)).unwrap();
        assert_eq!(plan.id, "claude");
        assert_eq!(plan.label, "Claude");
        assert_eq!(plan.source, Source::Statusline);
        let labels: Vec<&str> = plan.windows.iter().map(|window| window.label.as_str()).collect();
        assert_eq!(labels, ["5h", "7d"]);
        assert_eq!(plan.windows[0].used_pct, 41.0);
        assert_eq!(plan.windows[1].resets_at, now(1_500_000));
    }

    #[test]
    fn one_window_is_enough_and_none_means_no_plan() {
        let only_week = event(json!({}), json!({ "used_percentage": 44, "resets_at": 1_500_000 }));
        let plan = from_event(&only_week, now(1_000), now(1_000)).unwrap();
        assert_eq!(plan.windows.len(), 1);
        assert_eq!(plan.windows[0].label, "7d");
        // An API-key account: the relay sends no rate_limits, or an empty object.
        assert!(from_event(&json!({ "hook_event_name": "StatusLine" }), now(1_000), now(1_000)).is_none());
        assert!(from_event(&event(json!({}), json!({})), now(1_000), now(1_000)).is_none());
        assert!(from_event(&json!({ "rate_limits": "x" }), now(1_000), now(1_000)).is_none());
    }

    #[test]
    fn a_bad_percentage_or_reset_time_drops_only_its_window() {
        let payload = event(
            json!({ "used_percentage": -4, "resets_at": 1_000_600 }),
            json!({ "used_percentage": 44, "resets_at": 1_500_000 }),
        );
        assert_eq!(from_event(&payload, now(1_000), now(1_000)).unwrap().windows.len(), 1);
        // resets_at in milliseconds is not a reset time.
        let payload = event(
            json!({ "used_percentage": 41, "resets_at": 1_000_600_000_000_i64 }),
            json!({ "used_percentage": 44, "resets_at": 1_500_000 }),
        );
        assert_eq!(from_event(&payload, now(1_000), now(1_000)).unwrap().windows.len(), 1);
    }

    #[test]
    fn the_cache_round_trips_and_refuses_garbage() {
        let payload = event(
            json!({ "used_percentage": 41.5, "resets_at": 1_000_600 }),
            json!({ "used_percentage": 44, "resets_at": 1_500_000 }),
        );
        let plan = from_event(&payload, now(1_000), now(1_000)).unwrap();
        let cache = to_cache(&plan);
        assert_eq!(cache["asOf"], 1_000);
        assert_eq!(cache["source"], "statusline");
        assert_eq!(from_cache(&cache, now(1_000)).unwrap(), plan);
        // Lenient: one unusable window is dropped, an empty file is no plan.
        let mut partly = cache.clone();
        partly["windows"][0]["resetsAt"] = json!("later");
        assert_eq!(from_cache(&partly, now(1_000)).unwrap().windows.len(), 1);
        assert!(from_cache(&json!({ "windows": [] }), now(1_000)).is_none());
        assert!(from_cache(&json!({ "asOf": 1_000 }), now(1_000)).is_none());
        assert!(from_cache(&json!({}), now(1_000)).is_none());
    }
}
