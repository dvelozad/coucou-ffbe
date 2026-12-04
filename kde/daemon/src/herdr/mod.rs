//! The herdr link (DESIGN.md 5.5; kde/spikes/2-herdr-events/REPORT.md §8).
//! Owner: Phase 1 worker "herdr". Feeds the registry; serves pane actions.
//!
//! `client` speaks herdr's socket protocol, `model` holds the snapshot shapes,
//! `variant` refines herdr's agent label, `link` runs the local two-connection
//! watcher and the remote snapshot loops, and `iface` is `org.coucou.Sessions1`.

mod cli;
mod client;
mod iface;
mod link;
mod model;
mod variant;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::registry::Registry;

/// Starts the link in the background, and serves org.coucou.Sessions1 (its
/// methods and its Changed/Removed/TopologyChanged signals from the registry).
/// Returns once the interface is registered.
pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
    let client = client::Client::local();
    let cli = cli::Cli::discover();
    conn.object_server()
        .at(
            crate::OBJECT_PATH,
            iface::Sessions::new(registry.clone(), client.clone(), cli.clone()),
        )
        .await?;
    iface::forward_signals(registry.clone(), conn.clone());
    tokio::spawn(iface::sweep(registry.clone(), client.clone(), cli.clone()));
    link::spawn(registry, client, cli);
    Ok(())
}

/// The contract's timestamps are RFC 3339 in UTC, seconds precision. A date
/// library is not worth a dependency for the five fields the daemon writes.
pub fn now_iso() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    iso_from_secs(seconds)
}

/// Minute precision, for values whose seconds are not worth a signal: a
/// remote machine's `lastSeen` changes on every poll, and every change would
/// otherwise make UIs take a new snapshot.
pub fn now_iso_minute() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    iso_from_secs(seconds - seconds % 60)
}

pub fn iso_from_secs(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest / 60) % 60,
        rest % 60
    )
}

/// Howard Hinnant's days-from-civil, inverted: days since 1970-01-01 to a
/// proleptic Gregorian date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_part + 2) / 5 + 1) as u32;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_rfc3339_utc() {
        assert_eq!(iso_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_secs(1_767_225_600), "2026-01-01T00:00:00Z");
        let now = now_iso();
        assert_eq!(now.len(), 20);
        assert!(now.ends_with('Z'));
        assert_eq!(&now[4..5], "-");
        assert!(now_iso_minute().ends_with("00Z"), "minute precision");
    }
}
