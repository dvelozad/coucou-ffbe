//! The phone half of `org.coucou.Integrations1`: which KDE Connect devices this
//! desktop knows, whether each is paired and reachable, its battery, and the one
//! write this package makes — a ping, so the user can find a pending approval on
//! the phone.
//!
//! The device list comes from `kdeconnect-cli -l --id-name-only`, whose output
//! is not translated (the human list is). Pairing, reachability and battery come
//! from KDE Connect's own D-Bus service (`org.kde.kdeconnect`,
//! `/modules/kdeconnect/devices/<id>[/battery]`), because the CLI's status words
//! are translated and would be guessed at in the wrong locale. That service is
//! behind [`Bus`], so every test runs on canned answers and none of them needs a
//! phone.
//!
//! Device names are somebody's own text: they are cleaned and capped before a
//! UI ever sees them.

use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use super::cmd::{Error, Programs};
use super::text;

/// A desktop has a handful of devices; more is not this page.
pub const MAX_DEVICES: usize = 30;

/// A property read that KDE Connect does not answer in this long is not
/// answered: the page must not hang behind a stopped phone daemon.
const PROPERTY_LIMIT: Duration = Duration::from_secs(2);

/// KDE Connect ids are 32 hex characters; the lower bound keeps the CLI's own
/// "0 devices found" line from reading as a device.
const MIN_ID: usize = 8;
const MAX_ID: usize = 64;

/// What the phone shows when the ping arrives.
const PING_MESSAGE: &str = "Coucou: an approval is waiting";

/// What KDE Connect knows about one device. `None` is "that service did not
/// answer", which a page shows as "not known", never as "no".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub paired: Option<bool>,
    pub reachable: Option<bool>,
    pub battery: Option<u8>,
}

pub type Looking<'a> = Pin<Box<dyn Future<Output = Look> + Send + 'a>>;

/// KDE Connect's device properties, behind a trait so no test needs a phone.
pub trait Bus: Send + Sync {
    fn look<'a>(&'a self, id: &'a str) -> Looking<'a>;
}

/// The real service, on the daemon's session bus.
pub struct KdeBus {
    conn: zbus::Connection,
    service: String,
}

impl KdeBus {
    pub fn new(conn: zbus::Connection, service: &str) -> Self {
        KdeBus { conn, service: service.to_string() }
    }
}

impl Bus for KdeBus {
    fn look<'a>(&'a self, id: &'a str) -> Looking<'a> {
        Box::pin(async move {
            let (paired, reachable) = device_flags(&self.conn, &self.service, id).await;
            let battery = battery(&self.conn, &self.service, id).await;
            Look { paired, reachable, battery }
        })
    }
}

/// One round of reads: the device list, then what the bus knows about each
/// device. Always returns the contract's `phone` section.
pub async fn read(programs: &Programs, bus: Option<&dyn Bus>, now: SystemTime) -> Value {
    let as_of = text::rfc3339(now);
    let answer = programs.run("kdeconnect-cli", &["-l", "--id-name-only"]).await;
    let output = match answer {
        Ok(output) if output.ok() => output,
        Ok(_) => return unavailable("KDE Connect did not answer", &as_of),
        Err(error) => return unavailable(&error_why(&error), &as_of),
    };
    let mut devices = Vec::new();
    for (id, name) in parse_devices(&output.stdout, MAX_DEVICES) {
        let look = match bus {
            Some(bus) => bus.look(&id).await,
            None => Look::default(),
        };
        devices.push(json!({
            "id": id,
            "name": name,
            "reachable": look.reachable,
            "paired": look.paired,
            "battery": look.battery,
        }));
    }
    json!({
        "available": true,
        "why": "",
        "devices": devices,
        "asOf": as_of,
    })
}

/// `{available: false, why, devices: [], asOf}`: the tool is missing or KDE
/// Connect is not running. An empty list with a reason is honest; an old list
/// kept beside a failure is not.
fn unavailable(why: &str, as_of: &str) -> Value {
    json!({
        "available": false,
        "why": text::clean(why, text::MAX_WHY),
        "devices": [],
        "asOf": as_of,
    })
}

fn error_why(error: &Error) -> String {
    match error {
        Error::Missing => "kdeconnect-cli is not installed".into(),
        Error::Timeout => "kdeconnect-cli did not answer in time".into(),
        Error::Spawn(_) => "kdeconnect-cli could not be started".into(),
    }
}

/// `--id-name-only` prints one device per line as `<id> <name>` (some versions
/// put a colon between them); the count line ("2 devices found") is not a
/// device. A line whose first word is not a device id is skipped, never
/// guessed at.
pub fn parse_devices(text: &str, limit: usize) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            // "id: Name", "id Name" and "id:Name" all start with the id; a
            // colon in the name itself stays part of the name.
            let (token, rest) = match line.split_once(char::is_whitespace) {
                Some((token, rest)) => (token, rest.trim()),
                None => (line, ""),
            };
            let (id, glued) = match token.split_once(':') {
                Some((id, tail)) => (id, tail),
                None => (token, ""),
            };
            if !valid_id(id) {
                return None;
            }
            let name = if glued.is_empty() {
                rest.to_string()
            } else if rest.is_empty() {
                glued.to_string()
            } else {
                format!("{glued} {rest}")
            };
            Some((id.to_string(), text::clean(&name, text::MAX_DEVICE)))
        })
        .take(limit)
        .collect()
}

/// A device id this package will name on the bus or hand to the CLI: no
/// argument can be an option (a leading `-`) and no path can leave the device
/// namespace.
pub fn valid_id(id: &str) -> bool {
    (MIN_ID..=MAX_ID).contains(&id.len())
        && !id.starts_with('-')
        && !id.starts_with('_')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Whether the phone is paired and reachable: `isPaired` on the device object,
/// or `isTrusted` where that build names it so.
async fn device_flags(conn: &zbus::Connection, service: &str, id: &str) -> (Option<bool>, Option<bool>) {
    let path = format!("/modules/kdeconnect/devices/{id}");
    let Some(proxy) = proxy(conn, service, &path, "org.kde.kdeconnect.Device").await else {
        return (None, None);
    };
    let paired = get_bool(&proxy, "isPaired").await.or(get_bool(&proxy, "isTrusted").await);
    let reachable = get_bool(&proxy, "isReachable").await;
    (paired, reachable)
}

/// The battery plugin's `charge`, -1 when the phone has not reported one.
async fn battery(conn: &zbus::Connection, service: &str, id: &str) -> Option<u8> {
    let path = format!("/modules/kdeconnect/devices/{id}/battery");
    let proxy = proxy(conn, service, &path, "org.kde.kdeconnect.device.battery").await?;
    let charge = tokio::time::timeout(PROPERTY_LIMIT, proxy.get_property::<i32>("charge"))
        .await
        .ok()?
        .ok()?;
    charge_value(charge)
}

async fn proxy(
    conn: &zbus::Connection,
    service: &str,
    path: &str,
    iface: &str,
) -> Option<zbus::Proxy<'static>> {
    // Owned names, so the proxy outlives the strings this function built.
    let call = zbus::Proxy::new_owned(
        conn.clone(),
        service.to_string(),
        path.to_string(),
        iface.to_string(),
    );
    tokio::time::timeout(PROPERTY_LIMIT, call).await.ok()?.ok()
}

async fn get_bool(proxy: &zbus::Proxy<'_>, name: &str) -> Option<bool> {
    tokio::time::timeout(PROPERTY_LIMIT, proxy.get_property::<bool>(name))
        .await
        .ok()?
        .ok()
}

/// A battery reading, or nothing: KDE Connect reports -1 until the phone has
/// one, and a percentage outside 0–100 is not a battery.
pub fn charge_value(charge: i32) -> Option<u8> {
    u8::try_from(charge).ok().filter(|charge| *charge <= 100)
}

/// `Ping`: the one write. The id must be one of the devices the last read saw
/// and it must be paired, so this cannot be used to probe the network with
/// arbitrary text.
pub async fn ping(programs: &Programs, id: &str) -> Result<bool, Error> {
    let output = programs
        .run("kdeconnect-cli", &["--ping", "--ping-msg", PING_MESSAGE, "-d", id])
        .await?;
    Ok(output.ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_name_list_reads_with_or_without_a_colon() {
        let text = "abcdef0123456789 Pixel 7\nabcdef0123456789: Pixel 7\n\
                    0123456789abcdef: Pixel\n0 devices found\nNo devices found\n";
        let devices = parse_devices(text, MAX_DEVICES);
        assert_eq!(
            devices,
            vec![
                ("abcdef0123456789".to_string(), "Pixel 7".to_string()),
                ("abcdef0123456789".to_string(), "Pixel 7".to_string()),
                ("0123456789abcdef".to_string(), "Pixel".to_string()),
            ]
        );
    }

    #[test]
    fn the_count_line_is_not_a_device() {
        for line in ["0 devices found", "1 device found", "No devices found", "", "id"] {
            assert!(parse_devices(line, MAX_DEVICES).is_empty(), "{line:?}");
        }
    }

    #[test]
    fn a_phone_name_is_cleaned_and_capped() {
        let name = format!("{}\u{1b}[31m\n{}", "A".repeat(300), "B".repeat(300));
        let text = format!("abcdef0123456789 {name}\n");
        let devices = parse_devices(&text, MAX_DEVICES);
        assert_eq!(devices.len(), 1);
        let name = &devices[0].1;
        assert_eq!(name.chars().count(), text::MAX_DEVICE);
        assert!(!name.chars().any(char::is_control));
    }

    #[test]
    fn a_device_id_cannot_be_an_option_or_a_path() {
        assert!(valid_id("abcdef0123456789"));
        assert!(!valid_id("--ping"));
        assert!(!valid_id("-abcdef0123456789"));
        assert!(!valid_id("../../devices/x"));
        assert!(!valid_id("short"));
        assert!(!valid_id(""));
        assert!(!valid_id(&"a".repeat(65)));
    }

    #[test]
    fn a_battery_is_a_percentage_or_nothing() {
        assert_eq!(charge_value(80), Some(80));
        assert_eq!(charge_value(0), Some(0));
        assert_eq!(charge_value(100), Some(100));
        assert_eq!(charge_value(-1), None);
        assert_eq!(charge_value(101), None);
        assert_eq!(charge_value(1_000), None);
    }

    #[test]
    fn an_unavailable_section_has_every_key_and_an_empty_list() {
        let section = unavailable("kdeconnect-cli is not installed", "2026-12-04T09:00:00Z");
        let keys: Vec<&str> = section.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["available", "why", "devices", "asOf"]);
        assert_eq!(section["available"], false);
        assert_eq!(section["devices"], json!([]));
    }
}
