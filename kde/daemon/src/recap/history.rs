//! The history file: one JSON object per event, appended as it happens.
//!
//! `~/.local/share/coucou/kde-history.jsonl`, 0600, at most ~5 MB before it is
//! rotated to `<name>.1` (one old file kept, replaced on the next rotation).
//! A line holds only counts and names: the harness, the machine, the project's
//! name, an outcome, a duration. Never a prompt, a command, a path or any text
//! an agent wrote.
//!
//! A line that cannot be parsed is skipped when the file is read (a crash can
//! leave half a line); an unknown `kind` is skipped too, so a newer writer's
//! events do not poison an older reader.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Rotated before the file passes this. 5 MB is months of events.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// A duration longer than this is a clock jump, not a session.
const MAX_DURATION: i64 = 365 * 86_400;
/// More events than this in the current file is not a history we wrote.
const MAX_EVENTS: usize = 500_000;
/// A current file larger than this is not ours (rotation keeps it near 5 MB):
/// refuse to read it rather than load gigabytes.
const MAX_READ: u64 = 20 * 1024 * 1024;

/// The four things a history remembers. `kind` stays a string so a newer
/// daemon can add one without this reader refusing the line.
pub const KINDS: [&str; 4] = ["finish", "error", "decision", "question"];

/// The outcomes a decision can have (CONTRACT.md, `Resolved`), and the one a
/// question records.
pub const OUTCOMES: [&str; 7] = ["allow", "deny", "rule", "terminal", "expired", "gone", "answered"];

/// One line of the history. Fields a kind does not use are absent, not null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub kind: String,
    /// Epoch seconds, UTC.
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// How long the session worked: finish and error only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<i64>,
    /// decision and question only: the `Resolved` outcome.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

impl Event {
    pub fn finish(at: i64, harness: &str, machine: &str, project: &str, seconds: i64) -> Event {
        Event {
            kind: "finish".into(),
            at,
            harness: name(harness),
            machine: name(machine),
            project: name(project),
            duration_secs: Some(seconds.clamp(0, MAX_DURATION)),
            outcome: None,
        }
    }

    pub fn error(at: i64, harness: &str, machine: &str, project: &str, seconds: i64) -> Event {
        Event { kind: "error".into(), ..Event::finish(at, harness, machine, project, seconds) }
    }

    pub fn decision(at: i64, outcome: &str, harness: &str, machine: &str, project: &str) -> Event {
        Event {
            kind: "decision".into(),
            at,
            harness: name(harness),
            machine: name(machine),
            project: name(project),
            duration_secs: None,
            outcome: name(outcome),
        }
    }

    pub fn question(at: i64, harness: &str, machine: &str, project: &str) -> Event {
        Event {
            kind: "question".into(),
            at,
            harness: name(harness),
            machine: name(machine),
            project: name(project),
            duration_secs: None,
            outcome: Some("answered".into()),
        }
    }
}

/// A name as it may be kept: no control characters, never empty.
fn name(raw: &str) -> Option<String> {
    let clean: String = raw.chars().filter(|c| !c.is_control()).take(64).collect();
    (!clean.trim().is_empty()).then(|| clean.trim().to_string())
}

/// Whether an event read from disk makes sense. Lenient on purpose: one bad
/// line is skipped, never the file.
fn usable(event: &Event) -> bool {
    KINDS.contains(&event.kind.as_str())
        && event.at > 0
        && match event.kind.as_str() {
            "finish" | "error" => event.duration_secs.is_some_and(|secs| (0..=MAX_DURATION).contains(&secs)),
            "decision" | "question" => event
                .outcome
                .as_deref()
                .is_some_and(|outcome| OUTCOMES.contains(&outcome)),
            _ => false,
        }
}

/// The file, and the one rotation rule.
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// A store over `path`; the directory is created 0700 and an existing file
    /// is closed to everyone else before the first append.
    pub fn open(path: PathBuf) -> Store {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        if let Ok(meta) = fs::metadata(&path) {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o777 != 0o600 {
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
        Store { path }
    }

    /// Every usable event in the current file, oldest first.
    pub fn load(&self) -> Vec<Event> {
        if fs::metadata(&self.path).is_ok_and(|meta| meta.len() > MAX_READ) {
            eprintln!("recap: the history file is not one of ours; it is not read");
            return Vec::new();
        }
        let Ok(bytes) = fs::read(&self.path) else { return Vec::new() };
        let mut events = Vec::new();
        for line in bytes.split(|byte| *byte == b'\n').take(MAX_EVENTS) {
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let Ok(event) = serde_json::from_slice::<Event>(line) else { continue };
            if usable(&event) {
                events.push(event);
            }
        }
        events
    }

    /// Appends one event, rotating first when the line would pass [`MAX_BYTES`].
    /// A rotated file is kept as `<name>.1`, replacing the previous one.
    pub fn append(&self, event: &Event) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(event)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        line.push(b'\n');
        let size = fs::metadata(&self.path).map(|meta| meta.len()).unwrap_or(0);
        if size > 0 && size + line.len() as u64 > MAX_BYTES {
            self.rotate()?;
        }
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&self.path)?;
        file.write_all(&line)?;
        file.sync_data()
    }

    fn rotate(&self) -> std::io::Result<()> {
        let old = rotation_path(&self.path);
        // rename(2) replaces the old .1 file, which is the "one old file" rule.
        fs::rename(&self.path, &old)
    }
}

fn rotation_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "coucou-history-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a temp dir");
        dir.join("coucou").join("kde-history.jsonl")
    }

    fn at(secs: i64) -> i64 {
        secs
    }

    #[test]
    fn an_event_round_trips_and_names_are_never_empty() {
        let event = Event::finish(at(1_796_326_200), "claude", "local", "coucou", 3_600);
        assert_eq!(event.duration_secs, Some(3_600));
        let json = serde_json::to_value(&event).expect("JSON");
        assert_eq!(json["kind"], "finish");
        assert_eq!(json["durationSecs"], 3_600);
        assert_eq!(json["harness"], "claude");
        assert!(json.get("outcome").is_none(), "a finish has no outcome");
        assert_eq!(Event::finish(1, "", " ", "\n", -5).duration_secs, Some(0));
        assert!(Event::finish(1, "", " ", "", 0).harness.is_none());
    }

    #[test]
    fn the_file_is_appended_0600_and_read_back() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp("roundtrip");
        let store = Store::open(path.clone());
        let events = [
            Event::finish(at(1_796_300_000), "claude", "local", "coucou", 600),
            Event::decision(at(1_796_300_100), "allow", "claude", "local", "coucou"),
            Event::question(at(1_796_300_200), "codex", "local", ""),
        ];
        for event in &events {
            store.append(event).expect("append");
        }
        let mode = fs::metadata(&path).expect("the file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let text = String::from_utf8(fs::read(&path).expect("read")).expect("UTF-8");
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), 3);
        for line in &lines {
            let value: serde_json::Value = serde_json::from_str(line).expect("one JSON object");
            assert!(value["kind"].is_string());
            assert!(value["at"].is_i64());
        }
        assert_eq!(Store::open(path).load(), events);
    }

    #[test]
    fn bad_lines_are_skipped_and_the_good_ones_kept() {
        let path = temp("bad");
        let store = Store::open(path.clone());
        fs::write(
            &path,
            format!(
                "{{\"kind\":\"finish\",\"at\":{},\"durationSecs\":5}}\n\
                 not json\n\
                 {{\"kind\":\"unknown\",\"at\":{}}}\n\
                 {{\"kind\":\"decision\",\"at\":{},\"outcome\":\"maybe\"}}\n\
                 {{\"kind\":\"decision\",\"at\":{},\"outcome\":\"deny\",\"harness\":\"claude\"}}\n",
                at(1_796_300_000),
                at(1_796_300_001),
                at(1_796_300_002),
                at(1_796_300_003),
            ),
        )
        .expect("write");
        let events = store.load();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "finish");
        assert_eq!(events[1].outcome.as_deref(), Some("deny"));
    }

    #[test]
    fn the_file_rotates_once_it_would_pass_five_megabytes() {
        let path = temp("rotate");
        let store = Store::open(path.clone());
        // A file at the limit, without writing 5 MB of lines.
        fs::write(&path, b"").expect("create");
        let file = fs::OpenOptions::new().write(true).open(&path).expect("open");
        file.set_len(MAX_BYTES).expect("grow to the limit");
        drop(file);
        store.append(&Event::finish(at(1_796_300_000), "claude", "local", "coucou", 1)).expect("append");
        let old = rotation_path(&path);
        assert_eq!(fs::metadata(&old).expect("the old file").len(), MAX_BYTES);
        assert!(fs::metadata(&path).expect("the new file").len() < 1024);
        assert_eq!(store.load().len(), 1);
        // The next rotation replaces the old file rather than failing on it.
        let file = fs::OpenOptions::new().write(true).open(&path).expect("open");
        file.set_len(MAX_BYTES).expect("grow");
        drop(file);
        store.append(&Event::error(at(1_796_300_001), "codex", "local", "", 2)).expect("append");
        assert_eq!(store.load().len(), 1);
    }
}
