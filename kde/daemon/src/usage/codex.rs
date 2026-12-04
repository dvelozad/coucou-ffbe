//! Codex's plan numbers, from the files Codex itself writes: every session keeps
//! `~/.codex/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`, and each
//! `token_count` event in it carries the `rate_limits` behind Codex's own
//! `/status` (`primary`/`secondary`, `used_percent`, `resets_at`,
//! `window_minutes`).
//!
//! Read-only and local: no process is started, no credential is opened, no
//! network call is made. (Upstream asks the same question through
//! `codex app-server`, `account/rateLimits/read`, see codex_plan.rs; that costs a
//! process for up to 15 s, and the session file already holds the answer Codex
//! wrote at its last turn. kde/work/usage.REPORT.md says which is used when.)
//!
//! A session that never ran a turn has no numbers, so the scan walks the newest
//! files until one does: a freshly started Codex must not blank the gauge for
//! the numbers of ten minutes ago, and their own `asOf` says how old they are.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

#[cfg(test)]
use serde_json::json;

use super::plan::{percent, reset_at, window_label, Plan, Source, Window};
use super::time;

/// How many of the newest sessions are examined for a `token_count`.
const MAX_FILES: usize = 8;
/// How much of one session is read from its end: the last `token_count` is the
/// last thing a turn writes, and a turn is far smaller than this.
const TAIL: u64 = 256 * 1024;
/// `sessions/<year>/<month>/<day>/file`: one more level is not Codex's layout.
const MAX_DEPTH: u8 = 4;

/// The newest session file under `root`, by mtime. A directory walk only: this
/// is what the poll compares to decide whether reading a file is worth it.
pub fn newest(root: &Path) -> Option<(PathBuf, SystemTime)> {
    all(root).into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
}

/// The plan from the newest session that reported limits, or `None` when no
/// session file holds a usable one.
pub fn read(root: &Path, now: SystemTime) -> Option<Plan> {
    let mut files = all(root);
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    files.truncate(MAX_FILES);
    for (path, modified) in files {
        let Some((limits, at)) = last_limits(&path) else { continue };
        let found = windows(&limits, now);
        if found.is_empty() {
            continue;
        }
        // The line's own timestamp; a session whose timestamp cannot be read is
        // as old as its file, which is honest enough and never older than it.
        let as_of = at.unwrap_or(modified);
        return Some(Plan { id: "codex", label: "Codex", source: Source::File, as_of, windows: found });
    }
    None
}

fn all(root: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut files = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < MAX_DEPTH => stack.push((path, depth + 1)),
                Ok(kind) if kind.is_file() => {
                    if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                        continue;
                    }
                    let modified = entry
                        .metadata()
                        .and_then(|meta| meta.modified())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    files.push((path, modified));
                }
                _ => {}
            }
        }
    }
    files
}

/// The last `rate_limits` object in one session file, and the time of the line
/// that carried it. Lines are read from the end: the newest answer is the one
/// that counts, and a long session is not read twice.
fn last_limits(path: &Path) -> Option<(Value, Option<SystemTime>)> {
    last_limits_in(&tail(path, TAIL)?)
}

fn last_limits_in(text: &str) -> Option<(Value, Option<SystemTime>)> {
    for line in text.lines().rev() {
        if !line.contains("\"rate_limits\"") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        let Some(limits) = entry.pointer("/payload/rate_limits").filter(|value| value.is_object()) else { continue };
        let at = entry.get("timestamp").and_then(Value::as_str).and_then(time::parse_rfc3339);
        return Some((limits.clone(), at));
    }
    None
}

/// The windows of a Codex `rate_limits` object. `primary` and `secondary` are
/// not tied to a window by name, so the duration decides ("a day or less" is the
/// short one, as upstream's parse does); without a duration, Codex's own
/// definition of the two fields applies: the 5-hour window, then the weekly one.
fn windows(limits: &Value, now: SystemTime) -> Vec<Window> {
    [("primary", 300.0), ("secondary", 10_080.0)]
        .iter()
        .filter_map(|(key, documented)| {
            let window = limits.get(*key)?;
            let minutes = window.get("window_minutes").and_then(Value::as_f64);
            let label = window_label(minutes).or_else(|| window_label(Some(*documented)))?;
            Some(Window {
                label,
                used_pct: percent(window.get("used_percent")?)?,
                resets_at: Some(reset_at(window.get("resets_at")?, now)?),
            })
        })
        .collect()
}

/// The last `want` bytes of a file, from the first complete line.
fn tail(path: &Path, want: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let from = size.saturating_sub(want);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if from > 0 {
        let cut = text.find('\n').map_or(text.len(), |at| at + 1);
        text.drain(..cut);
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn now(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn limits(five: f64, week: f64, reset_five: u64, reset_week: u64) -> Value {
        json!({
            "limit_id": "codex",
            "primary": { "used_percent": five, "window_minutes": 300, "resets_at": reset_five },
            "secondary": { "used_percent": week, "window_minutes": 10080, "resets_at": reset_week },
            "credits": { "has_credits": false, "unlimited": false, "balance": "0" },
            "plan_type": "plus",
        })
    }

    fn line(kind: &str, limits: Value, at: &str) -> String {
        json!({ "timestamp": at, "type": "event_msg", "payload": { "type": kind, "rate_limits": limits } }).to_string()
    }

    #[test]
    fn the_last_limits_of_a_session_are_the_ones_read() {
        let text = [
            line("token_count", limits(7.0, 1.0, 1_000_600, 1_500_000), "2026-11-27T18:25:45.123Z"),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[]}}"#.to_string(),
            line("token_count", limits(12.5, 2.0, 1_100_600, 1_600_000), "2026-11-27T19:00:00Z"),
        ]
        .join("\n");
        let (found, at) = last_limits_in(&text).unwrap();
        assert_eq!(found["primary"]["used_percent"], 12.5);
        assert_eq!(at, time::parse_rfc3339("2026-11-27T19:00:00Z"));
        assert!(last_limits_in(r#"{"type":"event_msg","payload":{"type":"token_count"}}"#).is_none());
        assert!(last_limits_in("not json").is_none());
    }

    #[test]
    fn both_windows_are_labelled_by_their_own_duration() {
        let found = windows(&limits(7.0, 1.0, 1_000_600, 1_500_000), now(1_000_000));
        let labels: Vec<&str> = found.iter().map(|window| window.label.as_str()).collect();
        assert_eq!(labels, ["5h", "7d"]);
        assert_eq!(found[0].used_pct, 7.0);
        // Without a duration, the fields' documented meaning decides.
        let found = windows(&json!({
            "primary": { "used_percent": 7.0, "resets_at": 1_100_000 },
            "secondary": { "used_percent": 1.0, "resets_at": 1_500_000 },
        }), now(1_000_000));
        assert_eq!(found[0].label, "5h");
        assert_eq!(found[1].label, "7d");
        // A window that does not parse is dropped, not the whole plan.
        let found = windows(&json!({
            "primary": { "used_percent": -3, "window_minutes": 300, "resets_at": 1_100_000 },
            "secondary": { "used_percent": 1.0, "window_minutes": 10080, "resets_at": 1_500_000 },
        }), now(1_000_000));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "7d");
    }
}
