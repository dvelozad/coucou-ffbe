//! RFC 3339 UTC, the timestamp shape the contract uses ("2026-12-04T14:02:10Z"),
//! and the reader for the timestamps Codex writes in its session files.
//!
//! The daemon has no date crate, so this is Howard Hinnant's civil-date
//! arithmetic in both directions. It is copied from `approvals/timefmt.rs`
//! rather than imported because that module is private to another work package
//! and this one may not edit it; whoever merges can hoist one copy (noted in
//! kde/work/usage.REPORT.md), exactly as `storage/time.rs` records.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `2026-12-03T19:30:00Z`. A time before the epoch (a clock set wrong) reads as
/// the epoch rather than a negative year.
pub fn rfc3339(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, (rest % 3600) / 60, rest % 60)
}

/// Epoch seconds, or `None` before 1970 (nothing this daemon reads is older).
pub fn epoch_secs(t: SystemTime) -> Option<i64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

/// An instant from epoch seconds. A value at or before the epoch is not a time
/// this daemon writes.
pub fn from_epoch_secs(secs: i64) -> Option<SystemTime> {
    (secs > 0).then(|| UNIX_EPOCH + Duration::from_secs(secs as u64))
}

/// A timestamp from one of Codex's session lines: `2026-11-27T18:25:45.123Z`.
/// Strict about the shape it writes and nothing else: no offsets, no `T`
/// separator variants. Anything else is `None`, and the caller falls back to the
/// file's own mtime.
pub fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    let hour: u64 = text.get(11..13)?.parse().ok()?;
    let minute: u64 = text.get(14..16)?.parse().ok()?;
    let second: u64 = text.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // ".123" or "Z"; a fraction is truncated: plan numbers do not move in a second.
    let rest = text.get(19..)?;
    let rest = match rest.strip_prefix('.') {
        Some(fraction) => {
            let digits = fraction.len() - fraction.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits == 0 {
                return None;
            }
            &fraction[digits..]
        }
        None => rest,
    };
    if rest != "Z" {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // A day that does not exist ("2026-02-31") must not roll into March.
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    let secs = days as u64 * 86_400 + hour * 3600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_secs(secs))
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Hinnant).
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

/// The date of `civil_from_days`, reversed.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if month > 2 { month - 3 } else { month + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> String {
        rfc3339(UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn known_instants_read_the_same_in_both_directions() {
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(at(1_796_326_200), "2026-12-03T19:30:00Z");
        assert_eq!(parse_rfc3339("2026-11-27T18:25:45.123Z"), Some(UNIX_EPOCH + Duration::from_secs(1_795_803_945)));
        assert_eq!(parse_rfc3339("2000-02-29T00:00:00Z"), Some(UNIX_EPOCH + Duration::from_secs(951_782_400)));
        assert_eq!(parse_rfc3339(&at(1_796_326_200)), Some(UNIX_EPOCH + Duration::from_secs(1_796_326_200)));
    }

    #[test]
    fn a_shape_codex_does_not_write_is_no_time() {
        for bad in [
            "",
            "2026-11-27",
            "2026-11-27 18:25:45Z",
            "2026-13-01T00:00:00Z",
            "2026-11-32T00:00:00Z",
            "2026-02-31T00:00:00Z",
            "2026-11-27T24:00:00Z",
            "2026-11-27T18:25:45+01:00",
            "2026-11-27T18:25:45",
            "x026-11-27T18:25:45Z",
        ] {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_clock_before_1970_does_not_panic() {
        assert_eq!(rfc3339(UNIX_EPOCH - Duration::from_secs(60)), "1970-01-01T00:00:00Z");
        assert_eq!(epoch_secs(UNIX_EPOCH - Duration::from_secs(60)), None);
    }
}
