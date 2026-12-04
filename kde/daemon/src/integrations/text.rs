//! Untrusted text, made safe for a UI, and the one timestamp shape the
//! contract uses.
//!
//! Everything this package reads comes from GitHub or from a device name that
//! somebody typed on a phone. So every string has its control characters and
//! whitespace runs removed and is capped, no string ever carries markup, and a
//! URL is kept only when it is one shape: `https://github.com/…`.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// A pull request's title: a line, not a document.
pub const MAX_TITLE: usize = 200;
/// "owner/repo": GitHub's own limit on both halves is 100, this is a row.
pub const MAX_REPO: usize = 100;
/// A login, cleaned.
pub const MAX_AUTHOR: usize = 80;
/// A link a UI may open.
pub const MAX_URL: usize = 2048;
/// A device's name, as the phone wrote it.
pub const MAX_DEVICE: usize = 100;
/// The reason a section is not available.
pub const MAX_WHY: usize = 200;
/// A timestamp as GitHub writes it.
pub const MAX_STAMP: usize = 40;

/// A JSON scalar as text, cleaned and capped. Objects and arrays are not text
/// at all and become "".
pub fn text(value: &Value, max: usize) -> String {
    match value {
        Value::String(text) => clean(text, max),
        Value::Number(number) => clean(&number.to_string(), max),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

/// Control characters out, whitespace runs collapsed, at most `max`
/// characters. A cut string ends with an ellipsis that is part of the cap, so a
/// title can never lay out a second line or scroll a row.
pub fn clean(raw: &str, max: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max * 4));
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_control() || c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(c);
    }
    clip(&out, max)
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Whether `url` is a link this package may hand to `xdg-open`: HTTPS on
/// github.com, with a path, and nothing that could make a program parse it as
/// something else (a control character, a space, a scheme of its own).
pub fn is_github_url(url: &str) -> bool {
    const PREFIX: &str = "https://github.com/";
    let url = url.trim();
    url.starts_with(PREFIX)
        && url.len() > PREFIX.len()
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// A URL from a GitHub answer, or "" when it is not one we would open. The row
/// stays; only its link goes, so a UI cannot be talked into opening anything
/// else.
pub fn github_link(value: &Value) -> String {
    let url = text(value, MAX_URL);
    if is_github_url(&url) {
        url
    } else {
        String::new()
    }
}

/// `2026-12-04T14:02:10Z`: the timestamp shape the contract uses. The daemon has
/// no date crate, so this is Howard Hinnant's civil-from-days, the fifth copy in
/// the tree (the others: approvals, storage, usage, lab). Hoisting one into the
/// crate root is a one-line change for whoever merges
/// (kde/work/integrations.REPORT.md).
pub fn rfc3339(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, (rest % 3600) / 60, rest % 60)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn control_characters_go_and_a_long_string_is_cut_inside_its_cap() {
        assert_eq!(clean("Fix\u{7} the\n\ttitle ", MAX_TITLE), "Fix the title");
        assert_eq!(clean("  a\u{1b}[31mred  ", 12), "a [31mred");
        let long = "x".repeat(4000);
        let cut = clean(&long, MAX_TITLE);
        assert_eq!(cut.chars().count(), MAX_TITLE);
        assert!(cut.ends_with('…'));
        assert!(!cut.chars().any(char::is_control));
    }

    #[test]
    fn only_https_github_links_with_a_path_survive() {
        assert!(is_github_url("https://github.com/owner/repo/pull/12"));
        assert!(!is_github_url("https://github.com/"));
        assert!(!is_github_url("http://github.com/owner/repo"));
        assert!(!is_github_url("https://github.com.evil.example/x"));
        assert!(!is_github_url("https://example.com/owner/repo"));
        assert!(!is_github_url("javascript:alert(1)"));
        assert!(!is_github_url("https://github.com/a b"));
        assert!(!is_github_url("https://github.com/a\nb"));
        assert!(!is_github_url("-https://github.com/a"));
        let long = format!("https://github.com/{}", "a".repeat(MAX_URL));
        assert!(!is_github_url(&long));
        assert_eq!(github_link(&json!("https://github.com/o/r/pull/1")), "https://github.com/o/r/pull/1");
        assert_eq!(github_link(&json!("http://example.com/x")), "");
        assert_eq!(github_link(&json!(null)), "");
    }

    #[test]
    fn known_instants() {
        let at = |secs: u64| rfc3339(UNIX_EPOCH + Duration::from_secs(secs));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_796_326_200), "2026-12-03T19:30:00Z");
        assert_eq!(rfc3339(UNIX_EPOCH - Duration::from_secs(60)), "1970-01-01T00:00:00Z");
    }
}
