//! The lab's project register.
//!
//! herdr knows which workspaces and panes exist, but not what a project *is*:
//! the folder on disk it belongs to, or the one line that says what it is for.
//! That is what this file stores, next to the app's other configuration, so the
//! island can label a session with its project's name and the hub can edit it.
//!
//! One small JSON file, read at most once per page, written atomically.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One project. `id` is stable and derived from the label the first time it is
/// seen (herdr's workspace label), so renaming the display label later does not
/// lose the notes attached to it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Registry {
    #[serde(default)]
    pub projects: Vec<Project>,
}

const MAX_PROJECTS: usize = 200;

fn config_dir() -> PathBuf {
    std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .ok()
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home).join(".config")
        })
        .join("coucou")
}

pub fn path() -> PathBuf {
    config_dir().join("lab-projects.json")
}

pub fn read_from(file: &Path) -> Registry {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<Registry>(&s).ok())
        .map(|mut r| {
            r.projects.truncate(MAX_PROJECTS);
            r
        })
        .unwrap_or_default()
}

/// Writes through a temporary file, so a crash cannot leave a half-written
/// registry that the next read would silently treat as empty.
pub fn write_to(file: &Path, registry: &Registry) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut clean = registry.clone();
    clean.projects.truncate(MAX_PROJECTS);
    for p in &mut clean.projects {
        p.label = p.label.trim().to_string();
        p.folder = p.folder.trim().to_string();
        p.note = p.note.trim().to_string();
    }
    let body = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, file).map_err(|e| format!("{}: {e}", file.display()))
}

#[tauri::command]
pub fn lab_projects() -> Registry {
    read_from(&path())
}

#[tauri::command]
pub fn lab_projects_set(registry: Registry) -> Result<Registry, String> {
    write_to(&path(), &registry)?;
    Ok(read_from(&path()))
}

/// The id a new project gets: its label, lowercased, anything that is not a
/// letter, digit or dash folded to a dash. Empty labels get "project".
pub fn id_for(label: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "project".to_string() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("coucou-lab-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn a_missing_file_is_an_empty_register() {
        let r = read_from(&tmp("absent.json"));
        assert_eq!(r.projects.len(), 0);
    }

    #[test]
    fn a_register_round_trips() {
        let file = tmp("round.json");
        let reg = Registry {
            projects: vec![
                Project { id: "phd".into(), label: "PhD".into(), folder: "/home/deo/Documents/PhD".into(), note: "thesis".into() },
                Project { id: "ffbe-coucou".into(), label: "FFBE-COUCOU".into(), folder: String::new(), note: String::new() },
            ],
        };
        write_to(&file, &reg).unwrap();
        assert_eq!(read_from(&file), reg);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn whitespace_is_trimmed_and_a_corrupt_file_reads_as_empty() {
        let file = tmp("trim.json");
        let reg = Registry { projects: vec![Project { id: "a".into(), label: "  A  ".into(), folder: " /x ".into(), note: " n ".into() }] };
        write_to(&file, &reg).unwrap();
        let back = read_from(&file);
        assert_eq!(back.projects[0].label, "A");
        assert_eq!(back.projects[0].folder, "/x");
        assert_eq!(back.projects[0].note, "n");

        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(read_from(&file).projects.len(), 0, "corrupt is empty, not a crash");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn ids_are_stable_slugs() {
        assert_eq!(id_for("FFBE-COUCOU"), "ffbe-coucou");
        assert_eq!(id_for("PhD"), "phd");
        assert_eq!(id_for("  "), "project");
        assert_eq!(id_for("Lab / Notes"), "lab-notes");
        assert_eq!(id_for("--x--"), "x");
    }
}
