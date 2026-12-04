//! RFC 3339 UTC, the timestamp shape the contract uses ("2026-12-04T17:10:00Z").
//!
//! The daemon has no date crate, so this is Howard Hinnant's civil-from-days.
//! It is the fourth copy in the tree (`approvals/timefmt.rs`, `storage/time.rs`,
//! `usage/time.rs`, now this one) and each header says the same: hoisting one
//! into the crate root is a one-line change for whoever merges
//! (kde/work/lab.REPORT.md).

use std::time::{SystemTime, UNIX_EPOCH};

/// `2026-12-03T19:30:00Z`. A time before the epoch (a clock set wrong) reads as
/// the epoch rather than a negative year.
pub fn rfc3339(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, (rest % 3600) / 60, rest % 60)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(secs: u64) -> String {
        rfc3339(UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn known_instants() {
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        // A leap day in a century that is a leap year.
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(at(1_796_326_200), "2026-12-03T19:30:00Z");
    }

    #[test]
    fn the_clock_set_before_1970_does_not_panic() {
        assert_eq!(rfc3339(UNIX_EPOCH - Duration::from_secs(60)), "1970-01-01T00:00:00Z");
    }
}
