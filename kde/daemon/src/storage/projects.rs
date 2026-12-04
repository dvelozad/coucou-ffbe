//! The project register: `~/.config/coucou/projects.json` (CONTRACT.md 1.1,
//! DESIGN.md 6.5).
//!
//! A project is what tells a session, a cloud folder and a herdr workspace that
//! they are the same thing. `SetProject` validates strictly and writes the whole
//! file atomically (0600); a hand-edited file is read leniently, one bad project
//! dropped rather than the whole register. The older
//! `~/.config/coucou/lab-projects.json` is read-only: when `projects.json` does
//! not exist its entries are the answer, and the daemon seeds the new file from
//! them once at start.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::Failure;

pub const MAX_PROJECTS: usize = 200;
const MAX_FOLDERS: usize = 20;
const MAX_CLOUD: usize = 20;
const MAX_LABELS: usize = 20;
const MAX_LABEL: usize = 80;
/// A register of a few projects is a few kilobytes; anything larger is not ours.
const MAX_FILE: u64 = 256 * 1024;
/// How long `project_for` may reuse a read of the register. The registry asks
/// once per session change, not per keystroke.
const CACHE_TTL: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cloud {
    pub provider: String,
    pub path: String,
}

/// The contract's Project. `deny_unknown_fields` is for `SetProject`: a UI typo
/// is refused rather than silently stored; the reader parses fields itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub workspace_labels: Vec<String>,
    #[serde(default)]
    pub cloud: Vec<Cloud>,
}

impl Project {
    /// The first cloud entry: a project's default destination (CONTRACT.md).
    pub fn default_destination(&self) -> Option<&Cloud> {
        self.cloud.first()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "label": self.label,
            "folders": self.folders,
            "workspaceLabels": self.workspace_labels,
            "cloud": self.cloud,
        })
    }
}

/// `^[a-z0-9-]{1,40}$`, exactly as the brief states it.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A cloud path: relative to the provider's root, never absolute and never able
/// to climb out of it.
pub fn valid_cloud_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.starts_with('/')
        && !path.starts_with('~')
        && !path.chars().any(|c| c.is_control())
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// A workspace label: a herdr display name, bounded and on one line.
fn valid_label(label: &str) -> bool {
    !label.trim().is_empty()
        && label.len() <= MAX_LABEL
        && !label.chars().any(|c| c.is_control())
        && label.trim() == label
}

/// The strict validation `SetProject` applies, after the shape was parsed. A
/// folder must exist now: a project pointing at a typo would be remembered for
/// ever and never match a session.
pub fn validate(project: &mut Project, known_provider: &dyn Fn(&str) -> bool) -> Result<(), Failure> {
    if !valid_id(&project.id) {
        return Err(Failure::Invalid("id must match [a-z0-9-]{1,40}".into()));
    }
    if !valid_label(&project.label) {
        return Err(Failure::Invalid(format!("{}.label is not a usable name", project.id)));
    }
    if project.folders.len() > MAX_FOLDERS {
        return Err(Failure::Invalid(format!("{}.folders has more than {MAX_FOLDERS} entries", project.id)));
    }
    for folder in &mut project.folders {
        let trimmed = folder.trim_end_matches('/').to_string();
        if !trimmed.starts_with('/') {
            return Err(Failure::Invalid(format!("{}.folders must be absolute paths", project.id)));
        }
        if !Path::new(&trimmed).is_dir() {
            return Err(Failure::Invalid(format!("{}.folders has a path that is not a directory", project.id)));
        }
        *folder = trimmed;
    }
    if project.workspace_labels.len() > MAX_LABELS {
        return Err(Failure::Invalid(format!("{}.workspaceLabels has more than {MAX_LABELS} entries", project.id)));
    }
    for label in &project.workspace_labels {
        if !valid_label(label) {
            return Err(Failure::Invalid(format!("{}.workspaceLabels has an unusable name", project.id)));
        }
    }
    if project.cloud.len() > MAX_CLOUD {
        return Err(Failure::Invalid(format!("{}.cloud has more than {MAX_CLOUD} entries", project.id)));
    }
    for cloud in &mut project.cloud {
        if !known_provider(&cloud.provider) {
            return Err(Failure::Invalid(format!("{}.cloud names a provider that is not here", project.id)));
        }
        // Trim a trailing slash, but never a leading one: `/abs` must stay
        // absolute and be refused, not quietly become a relative path.
        if !valid_cloud_path(cloud.path.trim_end_matches('/')) {
            return Err(Failure::Invalid(format!("{}.cloud must be a relative path", project.id)));
        }
        cloud.path = cloud.path.trim_end_matches('/').to_string();
    }
    Ok(())
}

/// The file as this daemon writes it, and the older register's shape.
#[derive(Deserialize)]
struct File {
    #[serde(default)]
    projects: Vec<Value>,
}

/// Reads either `{"projects":[…]}` or a bare array: a hand-edit or an older
/// tool should not lose the register.
fn read_file(path: &Path) -> Option<Vec<Value>> {
    let file = std::fs::File::open(path).ok()?;
    use std::io::Read;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    match value {
        Value::Array(items) => Some(items),
        other => {
            let file: File = serde_json::from_value(other).ok()?;
            Some(file.projects)
        }
    }
}

/// One entry, leniently: an entry whose id or label is unusable is dropped, and
/// the rest of the register still loads. Folders are only required to look
/// absolute here; a folder on an unmounted disk must not erase its project.
fn parse_lenient(value: &Value) -> Option<Project> {
    let object = value.as_object()?;
    let id = object.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let label = object.get("label").and_then(Value::as_str).unwrap_or("").to_string();
    if !valid_id(&id) || !valid_label(&label) {
        return None;
    }
    let strings = |key: &str| -> Vec<String> {
        object
            .get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    };
    let folders: Vec<String> = strings("folders")
        .into_iter()
        .filter(|folder| folder.starts_with('/'))
        .take(MAX_FOLDERS)
        .collect();
    let workspace_labels: Vec<String> =
        strings("workspaceLabels").into_iter().filter(|l| valid_label(l)).take(MAX_LABELS).collect();
    let cloud: Vec<Cloud> = object
        .get("cloud")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let provider = item.get("provider").and_then(Value::as_str)?;
                    let path = item.get("path").and_then(Value::as_str)?;
                    Some(Cloud { provider: provider.to_string(), path: path.to_string() })
                })
                .filter(|c| valid_cloud_path(&c.path))
                .take(MAX_CLOUD)
                .collect()
        })
        .unwrap_or_default();
    Some(Project { id, label, folders, workspace_labels, cloud })
}

/// The older `lab-projects.json`: `{"projects":[{id,label,folder,note}]}`, one
/// folder and no cloud target. Seeded, never written back.
fn from_legacy(value: &Value) -> Option<Project> {
    let object = value.as_object()?;
    let label = object.get("label").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .map(str::to_string)
        .unwrap_or_else(|| id_for(&label));
    let folder = object.get("folder").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let mut project = Project {
        id,
        label,
        folders: Vec::new(),
        workspace_labels: Vec::new(),
        cloud: Vec::new(),
    };
    if project.id.is_empty() || !valid_label(&project.label) {
        return None;
    }
    if folder.starts_with('/') {
        project.folders.push(folder.trim_end_matches('/').to_string());
    }
    // The old register's id came from herdr's workspace label, so the label is
    // the best guess at that workspace and is used for matching; a wrong guess
    // only means a session is not labelled, never a wrong label.
    project.workspace_labels.push(project.label.clone());
    Some(project)
}

/// The id a label suggests when the old register has none (its own rule).
fn id_for(label: &str) -> String {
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
    if out.is_empty() {
        "project".to_string()
    } else {
        out
    }
}

/// The register, and every write to it.
pub struct Store {
    path: PathBuf,
    legacy: PathBuf,
    inner: Mutex<Option<Vec<Project>>>,
}

impl Store {
    pub fn new(home: &Path) -> Self {
        let config = home.join(".config").join("coucou");
        Store {
            path: config.join("projects.json"),
            legacy: config.join("lab-projects.json"),
            inner: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Vec<Project>>> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The register: `projects.json` if it exists, else what the old register
    /// holds (in memory — `seed` is what writes it).
    pub fn load(&self) -> Vec<Project> {
        let mut inner = self.lock();
        if let Some(list) = inner.as_ref() {
            return list.clone();
        }
        let list: Vec<Project> = read_file(&self.path)
            .map(|items| items.iter().filter_map(parse_lenient).take(MAX_PROJECTS).collect())
            .or_else(|| {
                read_file(&self.legacy).map(|items| items.iter().filter_map(from_legacy).take(MAX_PROJECTS).collect())
            })
            .unwrap_or_default();
        *inner = Some(list.clone());
        list
    }

    pub fn find(&self, id: &str) -> Option<Project> {
        self.load().into_iter().find(|project| project.id == id)
    }

    /// Creates `projects.json` from the old register, once. Returns whether it
    /// wrote anything; a read-only or missing config directory is not fatal.
    pub fn seed(&self) -> bool {
        if self.path.exists() {
            return false;
        }
        let legacy = self
            .legacy
            .exists()
            .then(|| read_file(&self.legacy))
            .flatten()
            .map(|items| items.iter().filter_map(from_legacy).take(MAX_PROJECTS).collect::<Vec<_>>())
            .unwrap_or_default();
        if legacy.is_empty() {
            return false;
        }
        match self.write(&legacy) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("storage: the project register was not seeded: {}", error);
                false
            }
        }
    }

    /// `SetProject`: validates into a copy first, then replaces by id and
    /// writes. A refused project changes nothing.
    pub fn set(&self, value: &Value, known_provider: &dyn Fn(&str) -> bool) -> Result<Project, Failure> {
        let project: Project = serde_json::from_value(value.clone())
            .map_err(|err| Failure::Invalid(format!("not a Project: {}", brief(&err.to_string()))))?;
        let mut project = project;
        validate(&mut project, known_provider)?;

        let mut list = self.load();
        match list.iter_mut().find(|existing| existing.id == project.id) {
            Some(existing) => *existing = project.clone(),
            None => {
                if list.len() >= MAX_PROJECTS {
                    return Err(Failure::Invalid(format!("the register already holds {MAX_PROJECTS} projects")));
                }
                list.push(project.clone());
            }
        }
        self.write(&list)?;
        forget_cache();
        Ok(project)
    }

    fn write(&self, list: &[Project]) -> Result<(), Failure> {
        let body = json!({ "projects": list.iter().map(Project::to_json).collect::<Vec<_>>() });
        let text = serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{\"projects\":[]}".into());
        write_atomic(&self.path, &text)
            .map_err(|err| Failure::Unavailable(format!("cannot write the project register: {}", err.kind())))?;
        *self.lock() = Some(list.to_vec());
        Ok(())
    }
}

/// At most 80 characters of a parse error, for the bus: never a whole file.
fn brief(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(80).collect();
    if text.chars().count() > 80 {
        out.push('…');
    }
    out
}

/// A new file beside the target, then a rename, 0600: a reader sees the old or
/// the new register, never half of one, and only the user can read it.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("projects.json");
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

// ── Mapping a session to a project ──────────────────────────────────────────

/// The register the free functions below read: the daemon's own home.
fn default_store() -> Option<Store> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(Store::new(&home))
}

/// One read of the register, shared for a few seconds because the registry asks
/// `project_for` on every session change.
static CACHE: OnceLock<Mutex<Option<(PathBuf, Instant, Vec<Project>)>>> = OnceLock::new();

fn cache_cell() -> &'static Mutex<Option<(PathBuf, Instant, Vec<Project>)>> {
    CACHE.get_or_init(|| Mutex::new(None))
}

fn cached(store: &Store) -> Vec<Project> {
    let path = store.path();
    let mut guard = cache_cell().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((cached_path, at, list)) = guard.as_ref() {
        if cached_path == path && at.elapsed() < CACHE_TTL {
            return list.clone();
        }
    }
    let list = store.load();
    *guard = Some((path.to_path_buf(), Instant::now(), list.clone()));
    list
}

/// Drops the cache after a write, so this daemon sees its own change at once.
fn forget_cache() {
    *cache_cell().lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// Which project a session belongs to: its working folder first (the longest
/// folder that contains it wins, because a project may sit inside another), and
/// otherwise a herdr workspace label, matched without case. `None` when neither
/// names a project, which is not an error.
///
/// This is the entry point the session registry uses to label a session; until
/// it is wired there it has no caller inside the daemon, hence the allow.
#[allow(dead_code)]
pub fn project_for(cwd: &str, workspace_label: &str) -> Option<String> {
    let store = default_store()?;
    project_in(&cached(&store), cwd, workspace_label)
}

/// The matching rule, over a list a caller already has.
pub fn project_in(projects: &[Project], cwd: &str, workspace_label: &str) -> Option<String> {
    let cwd = cwd.trim_end_matches('/');
    let mut best: Option<(&Project, usize)> = None;
    if !cwd.is_empty() {
        for project in projects {
            for folder in &project.folders {
                let folder = folder.trim_end_matches('/');
                if folder.is_empty() {
                    continue;
                }
                if cwd == folder || cwd.starts_with(&format!("{folder}/")) {
                    if best.is_none_or(|(_, length)| folder.len() > length) {
                        best = Some((project, folder.len()));
                    }
                }
            }
        }
    }
    if let Some((project, _)) = best {
        return Some(project.id.clone());
    }
    if workspace_label.is_empty() {
        return None;
    }
    projects
        .iter()
        .find(|project| {
            project.workspace_labels.iter().any(|label| label.eq_ignore_ascii_case(workspace_label))
        })
        .map(|project| project.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        Project {
            id: "hadress".into(),
            label: "H-AdResS".into(),
            folders: vec!["/home/u/runs/hadress".into()],
            workspace_labels: vec!["HADRESS".into()],
            cloud: vec![Cloud { provider: "dropbox".into(), path: "Research/01_HAdResS".into() }],
        }
    }

    #[test]
    fn ids_and_cloud_paths_follow_the_rules() {
        let longest = "x".repeat(40);
        for good in ["coucou", "h-adress", "a1", longest.as_str()] {
            assert!(valid_id(good), "{good}");
        }
        let too_long = "-".repeat(41);
        for bad in ["", "Coucou", "a b", "a_b", too_long.as_str(), "é"] {
            assert!(!valid_id(bad), "{bad}");
        }
        for good in ["Research/01_HAdResS", "a", "a/b/c", "x y"] {
            assert!(valid_cloud_path(good), "{good}");
        }
        for bad in ["", "/abs", "~/x", "a/../b", "a//b", "./a", "a/", "bad\nname"] {
            assert!(!valid_cloud_path(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_folder_match_beats_a_label_and_the_longest_folder_wins() {
        let mut outer = project();
        let mut inner = Project { id: "inner".into(), label: "Inner".into(), folders: vec![], workspace_labels: vec![], cloud: vec![] };
        inner.folders = vec!["/home/u/runs/hadress/sub".into()];
        let list = [outer.clone(), inner.clone()];
        assert_eq!(project_in(&list, "/home/u/runs/hadress/sub/x", ""), Some("inner".into()));
        assert_eq!(project_in(&list, "/home/u/runs/hadress/x", ""), Some("hadress".into()));
        assert_eq!(project_in(&list, "/home/u/other", "hadress"), Some("hadress".into()));
        assert_eq!(project_in(&list, "/home/u/other", ""), None);
        // A prefix that is not a path boundary is not a match.
        assert_eq!(project_in(&list, "/home/u/runs/hadress2/x", ""), None);
        outer.folders.clear();
        assert_eq!(project_in(&[outer], "/home/u/runs/hadress", ""), None);
    }

    #[test]
    fn an_empty_register_matches_nothing() {
        assert_eq!(project_in(&[], "/x", "W"), None);
    }

    #[test]
    fn the_old_registers_label_is_also_its_workspace() {
        let legacy = json!({ "projects": [
            { "id": "hadress", "label": "H-AdResS", "folder": "/home/u/runs/hadress", "note": "x" },
            { "id": "Bad Id", "label": "My Project", "folder": "/home/u/p" },
            { "label": "", "folder": "/x" }
        ]});
        let items = read_file_value(&legacy);
        let list: Vec<Project> = items.iter().filter_map(from_legacy).collect();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].folders, ["/home/u/runs/hadress"]);
        assert_eq!(list[0].workspace_labels, ["H-AdResS"]);
        assert_eq!(list[1].id, "my-project", "an unusable id is derived from the label");
        assert_eq!(list[1].cloud, Vec::new());
    }

    fn read_file_value(value: &Value) -> Vec<Value> {
        let file: File = serde_json::from_value(value.clone()).expect("a register");
        file.projects
    }

    #[test]
    fn a_hand_edited_entry_that_is_unusable_is_dropped_alone() {
        for value in [
            json!({ "id": "ok", "label": "Ok", "folders": ["/abs"] }),
            json!({ "id": "BAD", "label": "x", "folders": ["/abs"] }),
            json!({ "id": "nofolders", "label": "x", "folders": ["relative"] }),
        ] {
            let parsed = parse_lenient(&value);
            match value["id"].as_str() {
                Some("ok") => {
                    let project = parsed.expect("kept");
                    assert_eq!(project.folders, ["/abs"]);
                }
                Some("BAD") => assert!(parsed.is_none()),
                _ => assert!(parsed.expect("kept").folders.is_empty(), "a relative folder is dropped"),
            }
        }
    }

    #[test]
    fn set_refuses_a_project_whose_shape_or_folder_is_wrong() {
        let temp = Temp::new();
        let store = Store::new(temp.path());
        std::fs::create_dir_all(temp.path().join("runs")).expect("dir");
        let good = json!({
            "id": "hadress", "label": "H-AdResS",
            "folders": [temp.path().join("runs").to_string_lossy()],
            "workspaceLabels": ["HADRESS"],
            "cloud": [{ "provider": "dropbox", "path": "Research/01/HAdResS" }]
        });
        let known = |id: &str| id == "dropbox";
        let saved = store.set(&good, &known).expect("a good project");
        assert_eq!(saved.id, "hadress");
        assert_eq!(store.load().len(), 1);

        for bad in [
            json!({ "id": "Bad", "label": "x", "folders": [], "cloud": [] }),
            json!({ "id": "x", "label": "", "folders": [], "cloud": [] }),
            json!({ "id": "x", "label": "x", "folders": ["relative"], "cloud": [] }),
            json!({ "id": "x", "label": "x", "folders": [temp.path().join("nope").to_string_lossy()], "cloud": [] }),
            json!({ "id": "x", "label": "x", "folders": [], "cloud": [{ "provider": "dropbox", "path": "/abs" }] }),
            json!({ "id": "x", "label": "x", "folders": [], "cloud": [{ "provider": "nope", "path": "a" }] }),
            json!({ "id": "x", "label": "x", "folders": [], "cloud": [], "extra": 1 }),
            json!({ "id": 1, "label": "x", "folders": [], "cloud": [] }),
            json!("not an object"),
        ] {
            assert!(store.set(&bad, &known).is_err(), "{bad} must be refused");
        }
        assert_eq!(store.load().len(), 1, "a refused project changed nothing");
    }

    #[test]
    fn a_project_is_replaced_by_id_not_appended() {
        let temp = Temp::new();
        let store = Store::new(temp.path());
        let folder = temp.path().join("runs");
        std::fs::create_dir_all(&folder).expect("dir");
        let mut value = json!({
            "id": "p", "label": "One", "folders": [folder.to_string_lossy()], "cloud": []
        });
        store.set(&value, &|_| true).expect("first");
        value["label"] = json!("Two");
        store.set(&value, &|_| true).expect("second");
        let list = store.load();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].label, "Two");
    }

    #[test]
    fn the_file_is_private_and_round_trips() {
        use std::os::unix::fs::PermissionsExt;
        let temp = Temp::new();
        let store = Store::new(temp.path());
        store
            .set(
                &json!({ "id": "p", "label": "P", "folders": [], "workspaceLabels": ["W"],
                          "cloud": [{ "provider": "dropbox", "path": "a/b/" }] }),
                &|_| true,
            )
            .expect("set");
        let mode = std::fs::metadata(store.path()).expect("file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let again = Store::new(temp.path());
        let list = again.load();
        assert_eq!(list[0].cloud[0].path, "a/b", "trailing slashes are trimmed");
        assert_eq!(again.find("p").expect("found").workspace_labels, ["W"]);
        let text = std::fs::read_to_string(store.path()).expect("body");
        assert!(text.contains("\"projects\""));
    }

    #[test]
    fn seeding_writes_the_old_register_once_and_only_when_there_is_one() {
        let temp = Temp::new();
        let store = Store::new(temp.path());
        assert!(!store.seed(), "nothing to seed");

        let config = temp.path().join(".config").join("coucou");
        std::fs::create_dir_all(&config).expect("dir");
        std::fs::write(
            config.join("lab-projects.json"),
            r#"{"projects":[{"id":"hadress","label":"H-AdResS","folder":"/home/u/runs","note":"n"}]}"#,
        )
        .expect("legacy");
        let store = Store::new(temp.path());
        assert_eq!(store.load()[0].id, "hadress", "read in memory before seeding");
        assert!(store.seed(), "seeded");
        assert!(store.path().exists());
        assert!(!store.seed(), "once");
        // The seeded file is a projects.json, not the old register again.
        let text = std::fs::read_to_string(store.path()).expect("body");
        assert!(text.contains("workspaceLabels"));
        assert!(!text.contains("\"note\""));
    }

    /// A throwaway directory, 0700, removed on drop.
    pub(super) struct Temp {
        path: PathBuf,
    }

    impl Temp {
        pub(super) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let path = std::env::temp_dir().join(format!(
                "coucou-projects-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("test dir");
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
            Temp { path }
        }

        pub(super) fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
