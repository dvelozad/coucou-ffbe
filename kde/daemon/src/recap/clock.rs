//! Local dates and weeks, without a date crate.
//!
//! The contract's history is grouped by the user's own day and week, and the
//! daemon has no timezone database (nor wants one): `libc::localtime_r` and
//! `mktime` are the two calls every unix has, and the rest is date arithmetic.
//!
//! Weeks start on Monday in local time, as the recap always has. A midnight
//! that does not exist (a DST jump at 00:00 in some zone) is resolved by
//! `mktime` to the first instant of that day; the range is off by that hour in
//! such a zone, never by a day.

use std::time::{SystemTime, UNIX_EPOCH};

/// One local calendar date. `wday` is `tm_wday`: 0 is Sunday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub wday: u32,
}

/// Seconds since the epoch, the unit every history event uses.
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// The local date and weekday of an instant, or None when libc cannot answer
/// (a broken `TZ` is the only realistic cause).
pub fn local(secs: i64) -> Option<LocalDate> {
    let stamp = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::localtime_r(&stamp, &mut tm) };
    if result.is_null() {
        return None;
    }
    Some(LocalDate {
        year: tm.tm_year + 1900,
        month: (tm.tm_mon + 1).clamp(1, 12) as u32,
        day: tm.tm_mday.clamp(1, 31) as u32,
        wday: tm.tm_wday.clamp(0, 6) as u32,
    })
}

/// The local hour (0–23) of an instant.
pub fn local_hour(secs: i64) -> Option<u32> {
    let stamp = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::localtime_r(&stamp, &mut tm) };
    (!result.is_null()).then(|| tm.tm_hour.clamp(0, 23) as u32)
}

/// Local midnight of a date: the epoch second the day starts at.
pub fn midnight(date: LocalDate) -> Option<i64> {
    at_hour(date, 0)
}

/// A date `days` later (negative goes back), across months, years and DST.
/// Noon is the anchor so a missing midnight never decides the date.
pub fn add_days(date: LocalDate, days: i64) -> Option<LocalDate> {
    let day = i64::from(date.day) + days;
    let day = i32::try_from(day).ok()?;
    let secs = mktime(date.year, date.month, day, 12)?;
    local(secs)
}

/// Monday of the week holding `date` (local midnight is the caller's).
pub fn monday_of(date: LocalDate) -> Option<LocalDate> {
    let since_monday = (date.wday + 6) % 7; // Sunday is 0, so Sunday is 6 days after Monday.
    add_days(date, -i64::from(since_monday))
}

/// `YYYY-MM-DD`, the date shape the contract uses for days and weeks.
pub fn date_key(date: LocalDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn at_hour(date: LocalDate, hour: i32) -> Option<i64> {
    mktime(date.year, date.month, i32::try_from(date.day).ok()?, hour)
}

/// `mktime` normalises an out-of-range day (and applies the zone's offset and
/// DST), which is exactly the date arithmetic needed here.
fn mktime(year: i32, month: u32, day: i32, hour: i32) -> Option<i64> {
    stamp(year, month, day, hour, 0)
}

fn stamp(year: i32, month: u32, day: i32, hour: i32, minute: i32) -> Option<i64> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year - 1900;
    tm.tm_mon = i32::try_from(month).ok()? - 1;
    tm.tm_mday = day;
    tm.tm_hour = hour;
    tm.tm_min = minute;
    tm.tm_sec = 0;
    tm.tm_isdst = -1;
    let secs = unsafe { libc::mktime(&mut tm) };
    // -1 is mktime's error, and also a valid instant only before 1970: our
    // history never reaches back there, so treating it as an error is safe.
    (secs != -1).then_some(secs as i64)
}

/// A local instant built from its fields; tests pin weeks and days with it.
#[cfg(test)]
pub fn local_epoch(year: i32, month: u32, day: u32, hour: i32, minute: i32) -> Option<i64> {
    stamp(year, month, i32::try_from(day).ok()?, hour, minute)
}

/// The half-open interval `[from, to)` of a range: seconds, and the local dates
/// a chart draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub from: i64,
    pub to: i64,
    pub from_date: LocalDate,
    pub to_date: LocalDate,
}

/// The current day, Monday–Sunday week or calendar month up to `now`.
pub fn window(kind: Range, now: i64) -> Option<Window> {
    let today = local(now)?;
    match kind {
        Range::Today => Some(Window {
            from: midnight(today)?,
            to: midnight(add_days(today, 1)?)?,
            from_date: today,
            to_date: today,
        }),
        Range::Week => {
            let monday = monday_of(today)?;
            Some(Window {
                from: midnight(monday)?,
                to: midnight(add_days(monday, 7)?)?,
                // The week so far: the chart ends at today, not in the future.
                from_date: monday,
                to_date: today,
            })
        }
        Range::Month => {
            let first = LocalDate { day: 1, ..today };
            let next = next_month(first)?;
            Some(Window {
                from: midnight(first)?,
                to: midnight(next)?,
                from_date: first,
                to_date: today,
            })
        }
        Range::All => Some(Window {
            from: i64::MIN,
            to: i64::MAX,
            from_date: today,
            to_date: today,
        }),
    }
}

/// The whole week `offset` weeks before the one holding `now` (0 = this one):
/// Monday 00:00 local to the next Monday 00:00, Sunday included.
pub fn week_window(offset: u32, now: i64) -> Option<Window> {
    let today = local(now)?;
    let monday = monday_of(today)?;
    let start = add_days(monday, -7 * i64::from(offset))?;
    let end = add_days(start, 7)?;
    Some(Window {
        from: midnight(start)?,
        to: midnight(end)?,
        from_date: start,
        to_date: add_days(start, 6)?,
    })
}

fn next_month(date: LocalDate) -> Option<LocalDate> {
    if date.month == 12 {
        Some(LocalDate { year: date.year + 1, month: 1, day: 1, wday: date.wday })
    } else {
        Some(LocalDate { day: 1, month: date.month + 1, ..date })
    }
}

/// What `Stats` and `Week` ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Today,
    Week,
    Month,
    All,
}

impl Range {
    pub fn parse(word: &str) -> Option<Range> {
        Some(match word.trim() {
            "today" => Range::Today,
            "week" => Range::Week,
            "month" => Range::Month,
            "all" => Range::All,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Range::Today => "today",
            Range::Week => "week",
            Range::Month => "month",
            Range::All => "all",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A date built through mktime, with libc's own weekday.
    fn local_date(year: i32, month: u32, day: u32) -> LocalDate {
        let secs = mktime(year, month, day as i32, 12).expect("a local noon");
        local(secs).expect("a local date")
    }

    #[test]
    fn known_dates_round_trip_through_libc() {
        for (year, month, day) in [(2026, 12, 4), (2026, 1, 1), (2024, 2, 29), (2026, 12, 31)] {
            let d = local_date(year, month, day);
            assert_eq!((d.year, d.month, d.day), (year, month, day));
            let at_midnight = midnight(d).and_then(local).expect("local midnight");
            assert_eq!((at_midnight.year, at_midnight.month, at_midnight.day), (year, month, day));
            assert_eq!(date_key(d), format!("{year:04}-{month:02}-{day:02}"));
        }
    }

    #[test]
    fn weeks_start_on_monday() {
        // 2026-12-04 is a Friday; 2026-11-30 the Monday of that week.
        let friday = local_date(2026, 12, 4);
        let monday = monday_of(friday).expect("a Monday");
        assert_eq!(date_key(monday), "2026-11-30");
        assert_eq!(monday.wday, 1);
        // Sunday belongs to the week that began six days earlier.
        let sunday = local_date(2026, 12, 6);
        assert_eq!(date_key(monday_of(sunday).expect("a Monday")), "2026-11-30");
        // And a Monday is its own week's first day.
        let next = local_date(2026, 12, 7);
        assert_eq!(date_key(monday_of(next).expect("a Monday")), "2026-12-07");
        assert_eq!(add_days(monday, 7).map(date_key), Some("2026-12-07".into()));
    }

    #[test]
    fn a_week_window_is_monday_to_the_next_monday() {
        let now = mktime(2026, 12, 4, 15).expect("a local afternoon");
        let window = week_window(0, now).expect("this week");
        assert_eq!(date_key(window.from_date), "2026-11-30");
        assert_eq!(date_key(window.to_date), "2026-12-06");
        let start = local(window.from).expect("start");
        assert_eq!((start.day, start.month), (30, 11));
        assert_eq!(local_hour(window.from), Some(0));
        let end = local(window.to - 1).expect("the last second");
        assert_eq!(date_key(end), "2026-12-06");
        // A week earlier is exactly 7 local days before.
        let last = week_window(1, now).expect("last week");
        assert_eq!(date_key(last.from_date), "2026-11-23");
        assert_eq!(date_key(last.to_date), "2026-11-29");
        assert!(last.to <= window.from);
    }

    #[test]
    fn a_month_runs_from_the_first_to_the_next_first() {
        let now = mktime(2026, 12, 4, 9).expect("a local morning");
        let window = window(Range::Month, now).expect("this month");
        assert_eq!(date_key(window.from_date), "2026-12-01");
        assert_eq!(date_key(window.to_date), "2026-12-04");
        let start = local(window.from).expect("start");
        assert_eq!((start.month, start.day), (12, 1));
        assert_eq!(local_hour(window.from), Some(0));
        let last = local(window.to - 1).expect("the last second");
        assert_eq!((last.month, last.day), (12, 31));
    }

    #[test]
    fn today_is_one_day() {
        let now = mktime(2026, 12, 4, 23).expect("a local night");
        let window = window(Range::Today, now).expect("today");
        assert_eq!(window.from_date, window.to_date);
        assert!(window.from <= now && now < window.to);
    }
}
