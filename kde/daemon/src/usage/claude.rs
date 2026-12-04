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

use super::plan::{percent, percent_number, reset_at, Plan, Source, Window};

/// Claude Code's windows, in the order the card shows them. Anything else it
/// may add later (`seven_day_opus` today) is not the account's plan.
const WINDOWS: [(&str, &str); 2] = [("five_hour", "5h"), ("seven_day", "7d")];

/// The plan from one relayed status line call. `as_of` is when the daemon
/// received it: the payload carries no timestamp of its own.
pub fn from_event(payload: &Value, as_of: SystemTime, now: SystemTime) -> Option<Plan> {
    let limits = payload.get("rate_limits").filter(|value| value.is_object())?;
    from_rate_limits(limits, as_of, now)
}

/// The three fields of a parsed screen's `status` that matter here, when all
/// three are present: `screen::read_status` writes `provider`, `quotaLabel` and
/// `quotaPct` for a status line that has them.
pub fn screen_reading(status: &Value) -> Option<(&str, &str, f64)> {
    Some((
        status.get("provider")?.as_str()?,
        status.get("quotaLabel")?.as_str()?,
        status.get("quotaPct")?.as_f64()?,
    ))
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
                resets_at: Some(reset_at(window.get("resets_at")?, now)?),
            })
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(Plan { id: "claude", label: "Claude", source: Source::Statusline, as_of, windows })
}

/// The provider the user's own status line names when it is Anthropic's: the
/// plan's numbers. A gateway ("FCC …", a proxy, an employer's relay) has a quota
/// of its own, which is not this plan's, so its reading is not used.
pub const ANTHROPIC: &str = "Anthropic";

/// Claude's plan from one of the user's status lines, as the screen shows it:
/// only a percentage and which window it belongs to, never a reset time.
///
/// `as_of` is when the screen was read, because a status line carries no
/// timestamp of its own. The window is kept as long as the reading is (the
/// contract's `stale` says how old it is); without a reset time nothing expires
/// it behind the user's back.
pub fn from_screen(provider: &str, label: &str, used_pct: f64, as_of: SystemTime) -> Option<Plan> {
    if !provider.trim().eq_ignore_ascii_case(ANTHROPIC) {
        return None;
    }
    // A pill-sized label and nothing else: "5h", "7d", "90m". An arbitrary
    // status line must not be able to write into the gauge.
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 8 || !label.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(Plan {
        id: "claude",
        label: "Claude",
        source: Source::Screen,
        as_of,
        windows: vec![Window {
            label: label.to_string(),
            used_pct: percent_number(used_pct)?,
            resets_at: None,
        }],
    })
}

/// What the cache file keeps for Claude: the numbers, where they came from, and
/// when. Epoch seconds, so the file does not depend on the daemon's formatting.
pub fn to_cache(plan: &Plan) -> Value {
    let windows: Vec<Value> = plan
        .windows
        .iter()
        .filter_map(|window| {
            let mut object = serde_json::Map::new();
            object.insert("label".into(), json!(window.label));
            object.insert("usedPct".into(), json!(window.used_pct));
            if let Some(reset) = window.resets_at {
                object.insert("resetsAt".into(), json!(super::time::epoch_secs(reset)?));
            }
            Some(Value::Object(object))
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
                resets_at: Some(reset_at(window.get("resetsAt")?, now)?),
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
        assert_eq!(plan.windows[1].resets_at, Some(now(1_500_000)));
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

    #[test]
    fn a_status_line_for_anthropics_own_plan_is_a_screen_reading() {
        let plan = from_screen("Anthropic", "7d", 44.0, now(1_000)).expect("a reading");
        assert_eq!(plan.id, "claude");
        assert_eq!(plan.label, "Claude");
        assert_eq!(plan.source, Source::Screen);
        assert_eq!(plan.as_of, now(1_000));
        assert_eq!(plan.windows.len(), 1);
        assert_eq!(plan.windows[0].label, "7d");
        assert_eq!(plan.windows[0].used_pct, 44.0);
        assert_eq!(plan.windows[0].resets_at, None, "the screen has no reset time");
        // Case and surrounding space are the user's business, not the numbers'.
        assert!(from_screen(" anthropic ", "5h", 41.0, now(1_000)).is_some());
        assert_eq!(from_screen("Anthropic", "5h", 150.0, now(1_000)).unwrap().windows[0].used_pct, 100.0);

        // The JSON leaves `resetsAt` out rather than inventing one.
        let value = plan.to_json(now(10_000)).expect("shown");
        assert_eq!(value["source"], "screen");
        assert!(value["windows"][0].get("resetsAt").is_none(), "{}", value["windows"][0]);
    }

    #[test]
    fn a_gateway_or_a_bad_line_is_not_the_plan() {
        // A gateway's quota is not Anthropic's: "FCC" (and any other proxy) is
        // not the user's Claude plan.
        for provider in ["FCC", "FCC LAB", "", "Anthropic Labs", "OpenRouter"] {
            assert!(from_screen(provider, "7d", 44.0, now(1_000)).is_none(), "{provider:?}");
        }
        for label in ["", " ", "5 h", "seven day", "123456789"] {
            assert!(from_screen("Anthropic", label, 44.0, now(1_000)).is_none(), "{label:?}");
        }
        for pct in [-0.5, 201.0, f64::NAN, f64::INFINITY] {
            assert!(from_screen("Anthropic", "7d", pct, now(1_000)).is_none(), "{pct}");
        }
    }

    #[test]
    fn the_three_screen_fields_are_read_only_when_all_are_there() {
        let status = json!({ "provider": "Anthropic", "quotaLabel": "7d", "quotaPct": 44.0,
                             "model": "claude-sonnet-4-5", "contextPct": 12 });
        assert_eq!(screen_reading(&status), Some(("Anthropic", "7d", 44.0)));
        // A gateway's line, or one with no quota, is not a reading.
        let gateway = json!({ "provider": "FCC LAB", "quotaLabel": "7d", "quotaPct": 44.0 });
        assert_eq!(screen_reading(&gateway).map(|(p, _, _)| p), Some("FCC LAB"));
        for missing in ["provider", "quotaLabel", "quotaPct"] {
            let mut partial = status.clone();
            partial.as_object_mut().unwrap().remove(missing);
            assert!(screen_reading(&partial).is_none(), "{missing}");
        }
        assert!(screen_reading(&json!("x")).is_none());
        assert!(screen_reading(&json!({ "provider": 7, "quotaLabel": "7d", "quotaPct": 44 })).is_none());
    }
}
