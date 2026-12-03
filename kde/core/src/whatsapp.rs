//! `whatsapp`, reduced to the one function another module calls.
//!
//! `calcom.rs` (tier D) formats two query parameters with
//! `crate::whatsapp::gateway::iso_utc`. Upstream's `whatsapp/gateway.rs` is 793
//! lines over `whatsapp/model.rs`, and it also calls `crate::update::parse_digest`
//! — the dropped updater. Including it would drag in two more trees for one
//! pure date function, so the function is copied verbatim and nothing else of
//! the WhatsApp pill is built.

/// COPIED from `whatsapp/gateway.rs` lines 557-573, unchanged.
pub mod gateway {
    /// The ISO 8601 form GOWA's `start_time` takes (UTC, seconds).
    pub fn iso_utc(ms: i64) -> String {
        let secs = ms.div_euclid(1000);
        let days = secs.div_euclid(86_400);
        let tod = secs.rem_euclid(86_400);
        // civil_from_days (Howard Hinnant).
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", tod / 3600, tod % 3600 / 60, tod % 60)
    }
}
