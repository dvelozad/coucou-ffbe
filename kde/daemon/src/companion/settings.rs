//! The daemon's own settings: `~/.config/coucou/kde.json`.
//!
//! Not upstream's `settings.json`: this file belongs to `coucoud`, holds only the
//! keys the KDE build knows, and is the one file the settings window edits.
//! Unknown keys are refused rather than stored, so a typo in a UI cannot end up
//! in the file; a hand-edited file is read leniently, so one bad value does not
//! stop the daemon.
//!
//! Every write is atomic (a temporary file in the same directory, then a rename)
//! because a reader is a QML page that can arrive at any instant.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::units::valid_dir;

/// The key names a UI may set, exactly as they travel on the bus.
#[cfg(test)]
pub const KEYS: [&str; 5] = ["companion", "sounds", "missionControl", "asleepAfterMin", "cardTimeoutHint"];
/// A settings file is a few hundred bytes; anything larger is not ours.
const MAX_FILE: u64 = 64 * 1024;
/// More addresses than this is a mistake, or a file that will make every refresh
/// take minutes.
const MAX_BASES: usize = 8;
/// One base address, bounded: a URL a UI pastes is not a place to store a
/// kilobyte.
const MAX_BASE: usize = 200;

/// What a refused change or a failed write becomes on the bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// A key a UI may not set, or a value of the wrong type or range.
    Invalid(String),
    /// The file could not be written.
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `""` (Mog), `"leader"`, or a sprite directory.
    pub companion: String,
    pub sounds: bool,
    /// Base addresses, tried in order.
    pub mission_control: Vec<String>,
    /// Minutes with nothing to report before the character sleeps; 0 never.
    pub asleep_after_min: u64,
    /// Seconds a card may stay up, for a UI to fade it out; the daemon's own
    /// deadline (108 s) is what actually ends the request.
    pub card_timeout_hint: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            companion: String::new(),
            sounds: true,
            mission_control: vec!["http://127.0.0.1:8811".to_string()],
            asleep_after_min: 10,
            card_timeout_hint: 108,
        }
    }
}

impl Settings {
    pub fn to_json(&self) -> Value {
        json!({
            "companion": self.companion,
            "sounds": self.sounds,
            "missionControl": self.mission_control,
            "asleepAfterMin": self.asleep_after_min,
            "cardTimeoutHint": self.card_timeout_hint,
        })
    }

    /// A file as a user might have edited it: an unusable value falls back to the
    /// default for that key alone. The file is read, never written, here.
    pub fn from_json(value: &Value) -> Settings {
        let mut settings = Settings::default();
        let Some(object) = value.as_object() else { return settings };
        if let Some(dir) = object.get("companion").and_then(Value::as_str) {
            if dir.is_empty() || dir == "leader" || valid_dir(dir) {
                settings.companion = dir.to_string();
            }
        }
        if let Some(sounds) = object.get("sounds").and_then(Value::as_bool) {
            settings.sounds = sounds;
        }
        if let Some(list) = object.get("missionControl").and_then(Value::as_array) {
            // An empty list is a decision ("no Mission Control") and is kept.
            settings.mission_control = list
                .iter()
                .filter_map(Value::as_str)
                .filter_map(usable_base)
                .take(MAX_BASES)
                .collect();
        }
        if let Some(minutes) = object.get("asleepAfterMin").and_then(Value::as_u64) {
            if minutes <= 1_440 {
                settings.asleep_after_min = minutes;
            }
        }
        if let Some(seconds) = object.get("cardTimeoutHint").and_then(Value::as_u64) {
            if seconds <= 3_600 {
                settings.card_timeout_hint = seconds;
            }
        }
        settings
    }

    /// Applies the keys a UI sent, or refuses the whole object.
    ///
    /// Everything is validated into a copy first: a request that names a good key
    /// and then a bad one changes nothing, so a UI never has to undo half a
    /// setting.
    pub fn merge(&mut self, changes: &Value) -> Result<(), SettingsError> {
        let Some(object) = changes.as_object() else {
            return Err(SettingsError::Invalid("changes is not a JSON object".into()));
        };
        if object.is_empty() {
            return Err(SettingsError::Invalid("no settings were given".into()));
        }
        let mut next = self.clone();
        for (key, value) in object {
            match key.as_str() {
                "companion" => {
                    let dir = value
                        .as_str()
                        .ok_or_else(|| SettingsError::Invalid("companion is not a string".into()))?;
                    if !(dir.is_empty() || dir == "leader" || valid_dir(dir)) {
                        return Err(SettingsError::Invalid(format!(
                            "companion is not a sprite directory: {}",
                            short(dir)
                        )));
                    }
                    next.companion = dir.to_string();
                }
                "sounds" => {
                    next.sounds = value
                        .as_bool()
                        .ok_or_else(|| SettingsError::Invalid("sounds is not true or false".into()))?;
                }
                "missionControl" => {
                    let list = value
                        .as_array()
                        .ok_or_else(|| SettingsError::Invalid("missionControl is not a list".into()))?;
                    if list.len() > MAX_BASES {
                        return Err(SettingsError::Invalid(format!(
                            "missionControl has more than {MAX_BASES} addresses"
                        )));
                    }
                    let mut bases = Vec::with_capacity(list.len());
                    for entry in list {
                        let raw = entry.as_str().ok_or_else(|| {
                            SettingsError::Invalid("missionControl holds something that is not an address".into())
                        })?;
                        let base = usable_base(raw).ok_or_else(|| {
                            SettingsError::Invalid(format!(
                                "missionControl address is not an http address: {}",
                                short(raw)
                            ))
                        })?;
                        bases.push(base);
                    }
                    next.mission_control = bases;
                }
                "asleepAfterMin" => {
                    next.asleep_after_min = integer(value, 1_440, "asleepAfterMin")?;
                }
                "cardTimeoutHint" => {
                    next.card_timeout_hint = integer(value, 3_600, "cardTimeoutHint")?;
                }
                other => {
                    return Err(SettingsError::Invalid(format!("key not settable: {}", short(other))));
                }
            }
        }
        *self = next;
        Ok(())
    }
}

/// A whole number of 0 to `max`, as JSON writes it. A float, a string or a
/// negative is a UI bug, not something to round.
fn integer(value: &Value, max: u64, key: &str) -> Result<u64, SettingsError> {
    match value.as_u64() {
        Some(number) if number <= max => Ok(number),
        _ => Err(SettingsError::Invalid(format!("{key} is not a whole number from 0 to {max}"))),
    }
}

/// One base address, canonical (`http://127.0.0.1:8811`), or None.
///
/// `coucou_core::net::normalise_server_url` is the rule the chat providers use:
/// http or https only, no credentials in the address, a loopback name written as
/// 127.0.0.1, and the `/api` and `/v1` suffixes people paste removed.
fn usable_base(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_BASE {
        return None;
    }
    let url = coucou_core::net::normalise_server_url(trimmed).ok()?;
    Some(url.as_str().trim_end_matches('/').to_string())
}

/// At most 64 characters of something a UI sent, for a message: a key or an
/// address, never a value that could forge a line in a log.
fn short(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(64).collect();
    if text.chars().count() > 64 {
        out.push('…');
    }
    out
}

/// `$XDG_CONFIG_HOME/coucou/kde.json`, else `$HOME/.config/coucou/kde.json`, else
/// none (settings then live in memory only, which is what a test wants).
pub fn default_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("coucou").join("kde.json"))
}

/// The file's settings, and every write to them.
pub struct SettingsStore {
    path: Option<PathBuf>,
    inner: Mutex<Settings>,
}

impl SettingsStore {
    /// Reads `path`; a missing file is not an error, it is the defaults.
    pub fn load(path: Option<PathBuf>) -> Self {
        let settings = path.as_deref().and_then(read).unwrap_or_default();
        SettingsStore { path, inner: Mutex::new(settings) }
    }

    #[cfg(test)]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn get(&self) -> Settings {
        self.lock().clone()
    }

    pub fn json(&self) -> Value {
        self.lock().to_json()
    }

    /// Merges, writes, then keeps: a failed write leaves the daemon on the
    /// settings the file still holds.
    pub fn set(&self, changes: &Value) -> Result<Value, SettingsError> {
        let mut current = self.lock();
        let mut next = current.clone();
        next.merge(changes)?;
        if let Some(path) = &self.path {
            let text = serde_json::to_string_pretty(&next.to_json())
                .unwrap_or_else(|_| "{}".to_string());
            write_atomic(path, &text)
                .map_err(|err| SettingsError::Unavailable(format!("cannot write the settings file: {}", err.kind())))?;
        }
        *current = next.clone();
        Ok(next.to_json())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Settings> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn read(path: &Path) -> Option<Settings> {
    let file = std::fs::File::open(path).ok()?;
    use std::io::Read;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    Some(Settings::from_json(&value))
}

/// A new temporary file beside the target, then a rename: a reader sees the old
/// file or the new one, never half of either.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("kde.json");
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempdir::Temp, SettingsStore) {
        let temp = tempdir::Temp::new();
        let path = temp.path().join("coucou").join("kde.json");
        let store = SettingsStore::load(Some(path));
        (temp, store)
    }

    /// A throwaway directory, 0700, removed on drop (the daemon's own tests must
    /// not touch the user's configuration).
    mod tempdir {
        use std::path::{Path, PathBuf};
        use std::sync::atomic::{AtomicU64, Ordering};

        pub struct Temp {
            path: PathBuf,
        }

        impl Temp {
            pub fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(1);
                let path = std::env::temp_dir().join(format!(
                    "coucou-settings-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = std::fs::remove_dir_all(&path);
                std::fs::create_dir_all(&path).expect("test dir");
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
                Temp { path }
            }

            pub fn path(&self) -> &Path {
                &self.path
            }
        }

        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.path);
            }
        }
    }

    fn written(path: &Path) -> Value {
        let text = std::fs::read_to_string(path).expect("the settings file");
        serde_json::from_str(&text).expect("JSON")
    }

    #[test]
    fn a_missing_file_is_the_defaults_and_writing_creates_it() {
        let (temp, store) = store();
        assert_eq!(store.get(), Settings::default());
        let path = temp.path().join("coucou").join("kde.json");
        assert!(!path.exists(), "loading must not create the file");

        store.set(&json!({ "sounds": false })).expect("set");
        let file = written(&path);
        assert_eq!(file["sounds"], false);
        assert_eq!(file["companion"], "");
        assert_eq!(file["missionControl"], json!(["http://127.0.0.1:8811"]));
        assert_eq!(file["asleepAfterMin"], 10);
        assert_eq!(file["cardTimeoutHint"], 108);

        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the settings file is the user's alone");
    }

    #[test]
    fn a_second_store_reads_what_the_first_wrote() {
        let (temp, store) = store();
        store
            .set(&json!({
                "companion": "u100008806",
                "asleepAfterMin": 30,
                "missionControl": ["http://127.0.0.1:8811", "https://dashboard.example:8811"],
            }))
            .expect("set");
        let again = SettingsStore::load(Some(temp.path().join("coucou").join("kde.json")));
        assert_eq!(again.get().companion, "u100008806");
        assert_eq!(again.get().asleep_after_min, 30);
        assert_eq!(again.get().mission_control.len(), 2);
    }

    #[test]
    fn only_known_keys_with_the_right_types_are_accepted() {
        let (_temp, store) = store();
        let before = store.get();
        for bad in [
            json!({ "theme": "dark" }),
            json!({ "companion": 3 }),
            json!({ "companion": "../etc/passwd" }),
            json!({ "companion": "two words" }),
            json!({ "sounds": "yes" }),
            json!({ "missionControl": "http://127.0.0.1:8811" }),
            json!({ "missionControl": ["file:///etc/passwd"] }),
            json!({ "missionControl": ["not an address"] }),
            json!({ "missionControl": (0..9).map(|_| "http://127.0.0.1:8811").collect::<Vec<_>>() }),
            json!({ "asleepAfterMin": -1 }),
            json!({ "asleepAfterMin": 10.5 }),
            json!({ "asleepAfterMin": 1_441 }),
            json!({ "cardTimeoutHint": 3_601 }),
            json!({ "sounds": true, "nonsense": 1 }),
            json!({}),
            json!("not an object"),
            json!([1, 2]),
        ] {
            let result = store.set(&bad);
            assert!(result.is_err(), "{bad} must be refused");
            assert_eq!(store.get(), before, "{bad} must change nothing");
        }
    }

    #[test]
    fn a_refused_key_does_not_apply_the_keys_before_it() {
        let (_temp, store) = store();
        let result = store.set(&json!({ "sounds": false, "theme": "dark" }));
        assert!(result.is_err());
        assert!(store.get().sounds, "the good key did not stick either");
    }

    #[test]
    fn the_documented_values_are_accepted_and_canonicalised() {
        let (_temp, store) = store();
        store
            .set(&json!({
                "companion": "leader",
                "sounds": false,
                "missionControl": ["127.0.0.1:8811/", "http://127.0.0.1:8811/api"],
                "asleepAfterMin": 0,
                "cardTimeoutHint": 0,
            }))
            .expect("set");
        let settings = store.get();
        assert_eq!(settings.companion, "leader");
        assert!(!settings.sounds, "sounds is the user's, not ours");
        assert_eq!(
            settings.mission_control,
            ["http://127.0.0.1:8811", "http://127.0.0.1:8811"],
            "a bare host and a pasted /api suffix both canonicalise"
        );
        assert_eq!(settings.asleep_after_min, 0);
        assert_eq!(settings.card_timeout_hint, 0);
    }

    #[test]
    fn a_hand_edited_file_is_read_leniently() {
        let (temp, _store) = store();
        let path = temp.path().join("coucou").join("kde.json");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &path,
            r#"{ "companion": "../../etc", "sounds": false, "missionControl": ["http://127.0.0.1:8811", 7],
                 "asleepAfterMin": "soon", "cardTimeoutHint": 30, "unknown": 1 }"#,
        )
        .expect("write");
        let store = SettingsStore::load(Some(path));
        let settings = store.get();
        assert_eq!(settings.companion, Settings::default().companion, "a bad directory falls back");
        assert!(!settings.sounds, "a good value beside a bad one still applies");
        assert_eq!(settings.mission_control, ["http://127.0.0.1:8811"]);
        assert_eq!(settings.asleep_after_min, Settings::default().asleep_after_min);
        assert_eq!(settings.card_timeout_hint, 30);
    }

    #[test]
    fn a_corrupt_file_is_the_defaults() {
        let (temp, _store) = store();
        let path = temp.path().join("coucou").join("kde.json");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, "{ this is not JSON").expect("write");
        let store = SettingsStore::load(Some(path.clone()));
        assert_eq!(store.get(), Settings::default());
        store.set(&json!({ "sounds": false })).expect("a corrupt file is replaced, not appended");
        assert_eq!(written(&path)["sounds"], false);
    }

    #[test]
    fn no_path_means_memory_only() {
        let store = SettingsStore::load(None);
        assert_eq!(store.path(), None);
        store.set(&json!({ "asleepAfterMin": 5 })).expect("set");
        assert_eq!(store.get().asleep_after_min, 5);
    }

    #[test]
    fn the_keys_on_the_bus_are_the_documented_ones() {
        let json = Settings::default().to_json();
        for key in KEYS {
            assert!(json.get(key).is_some(), "{key} is missing from GetSettings");
        }
    }

    #[test]
    fn a_bad_address_in_the_file_is_dropped_and_the_rest_kept() {
        let value = json!({ "missionControl": ["http://127.0.0.1:8811", "", "ftp://x", "https://host:8811"] });
        assert_eq!(
            Settings::from_json(&value).mission_control,
            ["http://127.0.0.1:8811", "https://host:8811"]
        );
        assert_eq!(Settings::from_json(&json!({ "missionControl": [] })).mission_control, Vec::<String>::new());
    }
}
