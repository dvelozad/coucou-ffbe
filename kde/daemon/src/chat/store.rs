//! Where the chat keeps what must survive a daemon restart:
//!
//! * `chat.json` in the daemon's config dir (`~/.config/coucou/chat.json`), the
//!   model choice and the persona. The companion's settings store owns
//!   `kde.json` and refuses keys it does not know, so the chat gets its own
//!   small file rather than widening that one.
//! * `kde-chat/<conversation>.json` under the daemon's data dir
//!   (`~/.local/share/coucou/kde-chat/`), the conversation text, 0600.
//!
//! Conversation text is never logged. A file that cannot be parsed is ignored
//! as a whole, so one corrupt turn does not take the chat down; a file that
//! cannot be read is reported to the caller.

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A conversation file with a few hundred long answers; larger than this is not
/// one of ours.
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// The model choice is one short string.
const MAX_SETTINGS: u64 = 64 * 1024;

/// One ChatHistory turn. `attachments` is set on user turns, `model` and `done`
/// on assistant turns; absent fields are omitted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: String,
    pub role: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

impl Turn {
    pub fn user(id: String, text: String, attachments: Vec<String>) -> Turn {
        Turn { id, role: "user".into(), text, model: None, attachments, done: None }
    }

    pub fn assistant(id: String, model: String) -> Turn {
        Turn { id, role: "assistant".into(), text: String::new(), model: Some(model), attachments: Vec::new(), done: Some(false) }
    }
}

/// An id a UI may use as a conversation: `""` (the main one) or a short name
/// made of letters, digits, `-`, `_` and `.` — never a path.
pub fn valid_conversation(id: &str) -> bool {
    id.is_empty()
        || (id.len() <= 64
            && !id.starts_with('.')
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
}

fn file_name(conversation: &str) -> String {
    if conversation.is_empty() {
        "main.json".to_string()
    } else {
        format!("{conversation}.json")
    }
}

/// `chat.json`: everything the chat keeps between runs that is not a
/// conversation. Both keys are optional, so an older file that only held a
/// model keeps working and a hand-edited one never fails as a whole.
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
struct Prefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    persona: String,
}

/// The two directories, or none when there is nowhere to write (a test, or a
/// process without HOME: then the chat lives in memory only).
#[derive(Clone, Debug, Default)]
pub struct Store {
    settings: Option<PathBuf>,
    data: Option<PathBuf>,
    /// One writer at a time: the model and the persona share a file and both
    /// saves are read-modify-write.
    settings_lock: Arc<Mutex<()>>,
}

impl Store {
    pub fn from_env() -> Store {
        let config = base("XDG_CONFIG_HOME", ".config");
        let data = base("XDG_DATA_HOME", ".local/share");
        Store {
            settings: config.map(|dir| dir.join("coucou").join("chat.json")),
            data: data.map(|dir| dir.join("coucou").join("kde-chat")),
            settings_lock: Arc::new(Mutex::new(())),
        }
    }

    /// The same layout under a throwaway home, which is what every test uses.
    #[cfg(test)]
    pub fn in_home(home: &Path) -> Store {
        Store {
            settings: Some(home.join(".config").join("coucou").join("chat.json")),
            data: Some(home.join(".local").join("share").join("coucou").join("kde-chat")),
            settings_lock: Arc::new(Mutex::new(())),
        }
    }

    #[cfg(test)]
    pub fn memory() -> Store {
        Store::default()
    }

    /// The model the user last chose, if a file holds one.
    pub fn load_model(&self) -> Option<String> {
        self.prefs().model
    }

    /// The persona every provider is given, empty when the user set none.
    pub fn load_persona(&self) -> String {
        self.prefs().persona
    }

    /// Remembers the model choice; a failure is reported so a UI can say so.
    pub fn save_model(&self, model: &str) -> std::io::Result<()> {
        let _guard = self.settings_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut prefs = self.prefs();
        prefs.model = Some(model.to_string());
        self.save_prefs(&prefs)
    }

    /// Remembers the persona, leaving the model choice alone.
    pub fn save_persona(&self, persona: &str) -> std::io::Result<()> {
        let _guard = self.settings_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut prefs = self.prefs();
        prefs.persona = persona.to_string();
        self.save_prefs(&prefs)
    }

    fn prefs(&self) -> Prefs {
        let Some(path) = self.settings.as_deref() else { return Prefs::default() };
        let Ok(text) = read_text(path, MAX_SETTINGS) else { return Prefs::default() };
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn save_prefs(&self, prefs: &Prefs) -> std::io::Result<()> {
        let Some(path) = self.settings.as_deref() else { return Ok(()) };
        let text = serde_json::to_string(prefs).unwrap_or_else(|_| "{}".to_string());
        write_atomic(path, &text)
    }

    /// Every saved conversation, the most recently written first:
    /// `{ id, title, turns, updatedAt }` (`title` is how it began; `updatedAt`
    /// seconds since 1970). The main conversation's id is `""`.
    pub fn list(&self) -> Vec<Value> {
        let Some(dir) = self.data.as_deref() else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut found: Vec<(u64, Value)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".json") else { continue };
            let id = if stem == "main" { "" } else { stem };
            if !valid_conversation(id) {
                continue;
            }
            let Ok(Some(turns)) = self.load_turns(id) else { continue };
            if turns.is_empty() {
                continue;
            }
            let title: String = turns
                .iter()
                .find(|turn| turn.role == "user")
                .map(|turn| turn.text.split_whitespace().collect::<Vec<_>>().join(" "))
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect();
            let updated = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs());
            found.push((updated, json!({ "id": id, "title": title, "turns": turns.len(), "updatedAt": updated })));
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.into_iter().map(|(_, value)| value).collect()
    }

    /// The saved turns of one conversation, `None` when there is no file.
    pub fn load_turns(&self, conversation: &str) -> std::io::Result<Option<Vec<Turn>>> {
        let Some(dir) = self.data.as_deref() else { return Ok(None) };
        let path = dir.join(file_name(conversation));
        let text = match read_text(&path, MAX_FILE) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => {
                eprintln!("chat: a saved conversation was ignored (not JSON)");
                return Ok(None);
            }
        };
        let turns = match serde_json::from_value::<Vec<Turn>>(
            value.get("turns").cloned().unwrap_or_else(|| Value::Array(Vec::new())),
        ) {
            Ok(turns) => turns,
            Err(_) => {
                eprintln!("chat: a saved conversation was ignored (bad turns)");
                return Ok(None);
            }
        };
        Ok(Some(turns))
    }

    /// Writes the whole conversation beside the old one; the reader sees the
    /// old file or the new one, never half of either.
    pub fn save_turns(&self, conversation: &str, turns: &[Turn]) -> std::io::Result<()> {
        let Some(dir) = self.data.as_deref() else { return Ok(()) };
        make_private_dir(dir)?;
        let value = json!({ "conversation": conversation, "turns": turns });
        let text = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string());
        write_atomic(&dir.join(file_name(conversation)), &text)
    }

    /// `Reset`: the conversation starts over, so its file goes.
    pub fn remove_turns(&self, conversation: &str) -> std::io::Result<()> {
        let Some(dir) = self.data.as_deref() else { return Ok(()) };
        match std::fs::remove_file(dir.join(file_name(conversation))) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// An empty folder for a harness print-mode run: no CLAUDE.md, no project
    /// the model could mistake for the user's.
    pub fn runs_dir(&self) -> PathBuf {
        match self.data.as_deref() {
            Some(dir) => dir.join("runs"),
            None => std::env::temp_dir().join(format!("coucou-kde-chat-{}", std::process::id())),
        }
    }
}

fn base(variable: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(fallback)))
}

fn read_text(path: &Path, limit: u64) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut text = String::new();
    file.take(limit).read_to_string(&mut text)?;
    Ok(text)
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    // The chat is the user's alone, like the settings file. A failure to chmod
    // (an unusual filesystem) is not a reason to refuse the write.
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    Ok(())
}

/// A new temporary file beside the target, 0600, then a rename.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&dir)?;
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("chat.json");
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
