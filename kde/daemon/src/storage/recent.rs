//! `Recent`: the newest files under a project's cloud folders (CONTRACT.md 1.1,
//! DESIGN.md 6.5).
//!
//! A synced Dropbox folder is walked two levels deep with a hard bound on how
//! many entries are looked at, so a card never waits on a huge tree; an rclone
//! remote is read through its mount when it is mounted, and otherwise with
//! `lsjson --max-depth 2`. Both answers are cached for a minute: `Recent` sits
//! on Home and the same files are asked for again and again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::Value;

use super::cli::{self, Cli};
use super::projects::Project;
use super::providers::{Kind, Provider};
use super::time::rfc3339;

/// How far below a project folder a result can be.
pub const MAX_DEPTH: usize = 2;
/// How many entries one folder may scan before it gives up. A card shows a
/// dozen; a folder with more than this has no useful "newest".
const MAX_SCAN: usize = 2_000;
/// The list is cached this long, per folder.
pub const CACHE: Duration = Duration::from_secs(60);
/// `Recent` with limit 0 means "the card's usual".
pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 200;
/// The upper bound on `dropbox filestatus` arguments in one call.
const MAX_SYNCED: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RecentFile {
    pub path: String,
    pub provider: String,
    pub project: String,
    pub modified: String,
    pub size: u64,
    pub synced: bool,
}

/// One file found, before its project and sync state are known.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    path: String,
    modified: String,
    size: u64,
}

/// The per-folder cache.
#[derive(Default)]
pub struct Recent {
    cache: Mutex<HashMap<String, (Instant, Vec<Entry>)>>,
}

impl Recent {
    pub fn new() -> Self {
        Recent::default()
    }

    fn cached(&self, key: &str) -> Option<Vec<Entry>> {
        let cache = self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        cache
            .get(key)
            .filter(|(at, _)| at.elapsed() < CACHE)
            .map(|(_, entries)| entries.clone())
    }

    fn store(&self, key: String, entries: Vec<Entry>) {
        let mut cache = self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // A daemon that has run for weeks must not hold every folder it saw.
        if cache.len() > 64 {
            cache.retain(|_, (at, _)| at.elapsed() < CACHE);
        }
        cache.insert(key, (Instant::now(), entries));
    }

    /// The newest files in one project's cloud folders, newest first.
    pub async fn for_project(
        &self,
        cli: &dyn Cli,
        providers: &[Provider],
        project: &Project,
        limit: usize,
    ) -> Vec<RecentFile> {
        let mut found: Vec<RecentFile> = Vec::new();
        for cloud in &project.cloud {
            let Some(provider) = providers.iter().find(|provider| provider.id == cloud.provider) else {
                continue;
            };
            match provider.kind {
                Kind::Dropbox => {
                    let Some(root) = provider.local_root.as_deref() else { continue };
                    for entry in self.dropbox_entries(cli, provider, root, cloud, limit).await {
                        found.push(RecentFile {
                            path: entry.path,
                            provider: provider.id.clone(),
                            project: project.id.clone(),
                            modified: entry.modified,
                            size: entry.size,
                            synced: entry.synced,
                        });
                    }
                }
                Kind::Rclone => {
                    for entry in self.rclone_entries(cli, provider, &cloud.path, limit).await {
                        found.push(RecentFile {
                            path: entry.path,
                            provider: provider.id.clone(),
                            project: project.id.clone(),
                            modified: entry.modified,
                            size: entry.size,
                            synced: true,
                        });
                    }
                }
            }
        }
        newest(found, limit)
    }
}

/// A local entry with its Dropbox sync state.
struct SyncEntry {
    path: String,
    modified: String,
    size: u64,
    synced: bool,
}

impl Recent {
    async fn dropbox_entries(
        &self,
        cli: &dyn Cli,
        provider: &Provider,
        root: &Path,
        cloud: &super::projects::Cloud,
        limit: usize,
    ) -> Vec<SyncEntry> {
        let folder = root.join(&cloud.path);
        let key = format!("{}|{}", provider.id, folder.to_string_lossy());
        let mut entries = match self.cached(&key) {
            Some(entries) => entries,
            None => {
                let folder = folder.clone();
                let scanned = match tokio::task::spawn_blocking(move || walk(&folder, MAX_DEPTH, MAX_SCAN)).await {
                    Ok(entries) => entries,
                    Err(_) => Vec::new(),
                };
                self.store(key, scanned.clone());
                scanned
            }
        };
        entries.truncate(limit);
        let paths: Vec<PathBuf> = entries.iter().map(|entry| PathBuf::from(&entry.path)).collect();
        let states = synced(cli, &paths).await;
        entries
            .into_iter()
            .enumerate()
            .map(|(index, entry)| SyncEntry {
                path: entry.path,
                modified: entry.modified,
                size: entry.size,
                synced: states.get(index).copied().unwrap_or(false),
            })
            .collect()
    }

    async fn rclone_entries(&self, cli: &dyn Cli, provider: &Provider, path: &str, limit: usize) -> Vec<Entry> {
        let key = format!("{}|{}", provider.id, path);
        if let Some(entries) = self.cached(&key) {
            let mut entries = entries;
            entries.truncate(limit);
            return entries;
        }
        let mounted = provider.local_mount.as_deref().filter(|mount| mount.is_dir());
        let entries = match mounted {
            Some(mount) => {
                let folder = mount.join(path);
                match tokio::task::spawn_blocking(move || walk(&folder, MAX_DEPTH, MAX_SCAN)).await {
                    Ok(entries) => entries,
                    Err(_) => Vec::new(),
                }
            }
            None => match provider.remote.as_deref() {
                Some(remote) => remote_entries(cli, remote, path, limit).await,
                None => Vec::new(),
            },
        };
        let mut sorted = entries;
        sort_entries(&mut sorted);
        self.store(key, sorted.clone());
        sorted.truncate(limit);
        sorted
    }
}

fn newest(mut files: Vec<RecentFile>, limit: usize) -> Vec<RecentFile> {
    files.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    files.truncate(limit);
    files
}

fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
}

/// Walks `root` at most `depth` levels below it, at most `max` entries, without
/// following symlinks (a link back up the tree would loop) and without hidden
/// directories (the synced folder's own bookkeeping).
fn walk(root: &Path, depth: usize, max: usize) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, level)) = stack.pop() {
        let Ok(listing) = std::fs::read_dir(&dir) else { continue };
        for item in listing.flatten() {
            if entries.len() >= max {
                return entries;
            }
            let path = item.path();
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let hidden = item.file_name().to_string_lossy().starts_with('.');
                if !hidden && level + 1 < depth {
                    stack.push((path, level + 1));
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let Ok(meta) = item.metadata() else { continue };
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push(Entry {
                path: path.to_string_lossy().into_owned(),
                modified: rfc3339(modified),
                size: meta.len(),
            });
        }
    }
    entries.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    entries.truncate(max);
    entries
}

/// `dropbox filestatus` for many files at once, one output line per input, in
/// order. Anything but "up to date" is not synced yet (or not known to be).
///
/// Absolute paths: the client resolves a relative one against its working
/// directory, which is the daemon's, not the Dropbox folder.
async fn synced(cli: &dyn Cli, paths: &[PathBuf]) -> Vec<bool> {
    if paths.is_empty() {
        return Vec::new();
    }
    let paths: Vec<&PathBuf> = paths.iter().take(MAX_SYNCED).collect();
    let mut args = vec!["filestatus".to_string()];
    for path in &paths {
        args.push(path.to_string_lossy().into_owned());
    }
    let mut states = vec![false; paths.len()];
    let Ok(output) = cli.run("dropbox", &args, Duration::from_secs(20)).await else {
        return states;
    };
    for (index, line) in output.text().lines().enumerate().take(paths.len()) {
        if let Some((_, state)) = line.rsplit_once(':') {
            states[index] = state.trim().eq_ignore_ascii_case("up to date");
        }
    }
    states
}

/// `rclone lsjson <remote>:<path> --max-depth 2` when the remote is not mounted.
async fn remote_entries(cli: &dyn Cli, remote: &str, path: &str, limit: usize) -> Vec<Entry> {
    let spec = format!("{remote}{}", path.trim_matches('/'));
    let args = cli::args(&["lsjson", &spec, "--max-depth", "2", "--recursive"]);
    let output = match cli.run("rclone", &args, Duration::from_secs(60)).await {
        Ok(output) if output.ok() => output,
        Ok(_) => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(output.text().trim()) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = items
        .iter()
        .filter(|item| item.get("IsDir").and_then(Value::as_bool) == Some(false))
        .filter_map(|item| {
            let relative = item.get("Path").and_then(Value::as_str)?;
            let size = item.get("Size").and_then(Value::as_u64).unwrap_or(0);
            let modified = item.get("ModTime").and_then(Value::as_str).unwrap_or("").to_string();
            Some(Entry {
                path: format!("{spec}/{relative}"),
                modified,
                size,
            })
        })
        .collect();
    sort_entries(&mut entries);
    entries.truncate(limit);
    entries
}

/// `limit`, bounded: 0 is the card's default, more than 200 is a mistake.
pub fn bounded(limit: u32) -> usize {
    match limit as usize {
        0 => DEFAULT_LIMIT,
        other => other.min(MAX_LIMIT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as StdDuration;

    #[test]
    fn the_limit_is_bounded() {
        assert_eq!(bounded(0), DEFAULT_LIMIT);
        assert_eq!(bounded(3), 3);
        assert_eq!(bounded(10_000), MAX_LIMIT);
    }

    #[test]
    fn walking_stops_at_the_depth_and_hidden_directories() {
        let root = std::env::temp_dir().join(format!("coucou-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("one").join("two").join("three")).expect("dirs");
        std::fs::create_dir_all(root.join(".cache")).expect("hidden");
        for file in [
            root.join("a.png"),
            root.join("one").join("b.png"),
            root.join("one").join("two").join("c.png"),
            root.join("one").join("two").join("three").join("d.png"),
            root.join(".cache").join("e.png"),
        ] {
            std::fs::write(&file, b"x").expect("write");
        }
        let found = walk(&root, 2, 100);
        let names: Vec<String> = found.iter().map(|e| cli::name_of(Path::new(&e.path))).collect();
        assert!(names.contains(&"a.png".to_string()));
        assert!(names.contains(&"b.png".to_string()), "one directory down");
        assert!(!names.contains(&"c.png".to_string()), "two directories down is too deep");
        assert!(!names.contains(&"d.png".to_string()));
        assert!(!names.contains(&"e.png".to_string()), "hidden directory");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn walking_honours_its_count_bound() {
        let root = std::env::temp_dir().join(format!("coucou-walkmax-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("dir");
        for index in 0..20 {
            std::fs::write(root.join(format!("f{index}.txt")), b"x").expect("write");
        }
        assert_eq!(walk(&root, 2, 5).len(), 5);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_newest_come_first_and_ties_break_on_the_path() {
        let mut files = vec![
            RecentFile {
                path: "/b".into(),
                provider: "dropbox".into(),
                project: "p".into(),
                modified: "2026-12-01T00:00:00Z".into(),
                size: 1,
                synced: true,
            },
            RecentFile {
                path: "/a".into(),
                provider: "dropbox".into(),
                project: "p".into(),
                modified: "2026-12-03T00:00:00Z".into(),
                size: 1,
                synced: true,
            },
        ];
        let sorted = newest(std::mem::take(&mut files), 10);
        assert_eq!(sorted[0].path, "/a");
        assert_eq!(newest(Vec::new(), 10).len(), 0);
        assert_eq!(newest(sorted, 1).len(), 1);
    }

    #[test]
    fn mtimes_are_rfc3339_so_the_order_is_lexical() {
        let root = std::env::temp_dir().join(format!("coucou-mtime-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("dir");
        let old = root.join("old.txt");
        let new = root.join("new.txt");
        std::fs::write(&old, b"x").expect("write");
        std::fs::write(&new, b"x").expect("write");
        let file = std::fs::File::options().write(true).open(&old).expect("open");
        file.set_modified(SystemTime::UNIX_EPOCH + StdDuration::from_secs(1_000_000)).expect("mtime");
        let found = walk(&root, 2, 10);
        assert_eq!(found.len(), 2);
        assert!(found[1].path.ends_with("old.txt"), "oldest last");
        assert!(found[0].modified > found[1].modified);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_filestatus_answer_is_matched_to_each_file_in_order() {
        // The pairing logic is in `synced`; this pins the line shape it reads.
        let line = "a/b.png:      up to date";
        let (_, state) = line.rsplit_once(':').expect("colon");
        assert!(state.trim().eq_ignore_ascii_case("up to date"));
        let (_, state) = "x.xtc: syncing".rsplit_once(':').expect("colon");
        assert!(!state.trim().eq_ignore_ascii_case("up to date"));
    }
}
