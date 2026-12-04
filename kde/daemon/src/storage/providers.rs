//! Provider discovery and the contract's `StorageStatus` (CONTRACT.md 1.1,
//! DESIGN.md 6.5).
//!
//! A provider is found, never assumed: the Dropbox client answers `dropbox
//! status`, every `rclone` remote is listed, and a remote's mount point is read
//! from the user's systemd unit and from `/proc/mounts` (a unit's `ExecStart`
//! still names the path while the USB drive is away; only `/proc/mounts` says
//! whether it is mounted now). A tool that is not installed is `missing`; a
//! tool that fails is `error`, and neither is ever a D-Bus error.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::cli::{self, Cli, Error};

/// How often a running daemon re-reads the providers.
pub const REFRESH: Duration = Duration::from_secs(60);
/// `dropbox status` and `rclone listremotes` answer at once, or the client is
/// wedged and the card should say so.
pub const STATUS_LIMIT: Duration = Duration::from_secs(4);
/// `rclone about` on a cloud remote takes a round trip.
pub const ABOUT_LIMIT: Duration = Duration::from_secs(6);
/// `systemctl --user show` is local.
pub const UNITS_LIMIT: Duration = Duration::from_secs(4);
/// One line of state, never a whole listing.
const MAX_DETAIL: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Dropbox,
    Rclone,
}

/// The states the contract lists for Dropbox plus the two for an rclone remote.
/// `missing` is a tool that is not installed; `error` is one that answered badly
/// or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[serde(rename = "uptodate")]
    UpToDate,
    Syncing,
    Paused,
    Stopped,
    Missing,
    #[serde(rename = "error")]
    Error,
    Mounted,
    Unmounted,
}

impl State {
    /// The name on the bus; the tests pin every one of them.
    #[cfg(test)]
    pub fn as_str(self) -> &'static str {
        match self {
            State::UpToDate => "uptodate",
            State::Syncing => "syncing",
            State::Paused => "paused",
            State::Stopped => "stopped",
            State::Missing => "missing",
            State::Error => "error",
            State::Mounted => "mounted",
            State::Unmounted => "unmounted",
        }
    }
}

/// One provider, as the contract's StorageStatus row. The two `local_*` fields
/// are for this module's own use (walking and copying) and never travel.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    pub state: State,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mount_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip)]
    pub local_root: Option<PathBuf>,
    #[serde(skip)]
    pub local_mount: Option<PathBuf>,
}

/// The machine facts discovery needs that are not a command: the home the
/// Dropbox folder lives under, and the mount table. Both are a field so a test
/// can point them at a throwaway directory.
#[derive(Clone, Debug)]
pub struct Machine {
    pub home: PathBuf,
    pub proc_mounts: PathBuf,
    /// Where "is this tool installed" looks; the daemon's `$PATH`, and empty in
    /// a test so the machine's own tools cannot change an answer.
    pub path: Option<std::ffi::OsString>,
}

impl Machine {
    pub fn new(home: &Path) -> Self {
        Machine {
            home: home.to_path_buf(),
            proc_mounts: PathBuf::from("/proc/mounts"),
            path: std::env::var_os("PATH"),
        }
    }

    pub fn has(&self, program: &str) -> bool {
        cli::program_on_path(program, self.path.as_deref()).is_some()
    }

    /// `~/Dropbox`, resolved: it may be a symlink to another disk, and every
    /// file operation needs the real path.
    pub fn dropbox_folder(&self) -> Option<PathBuf> {
        let folder = self.home.join("Dropbox");
        if !folder.is_dir() {
            return None;
        }
        Some(std::fs::canonicalize(&folder).unwrap_or(folder))
    }
}

/// Every provider found now. A failure yields no row, not an error.
pub async fn discover(cli: &dyn Cli, machine: &Machine) -> Vec<Provider> {
    let mounts = tokio::fs::read_to_string(&machine.proc_mounts)
        .await
        .map(|text| parse_proc_mounts(&text))
        .unwrap_or_default();
    let units = units(cli).await;
    let (dropbox, remotes) = tokio::join!(dropbox(cli, machine), rclone(cli, &mounts, &units));
    let mut providers: Vec<Provider> = Vec::new();
    if let Some(dropbox) = dropbox {
        providers.push(dropbox);
    }
    providers.extend(remotes);
    providers
}

async fn dropbox(cli: &dyn Cli, machine: &Machine) -> Option<Provider> {
    let folder = machine.dropbox_folder();
    if !machine.has("dropbox") && folder.is_none() {
        return None;
    }
    let (state, detail) = match cli.run("dropbox", &cli::args(&["status"]), STATUS_LIMIT).await {
        Ok(output) => parse_status(output.text()),
        Err(Error::Missing) => (State::Missing, "The dropbox command is not installed"),
        Err(_) => (State::Error, "The Dropbox client did not answer"),
    };
    Some(Provider {
        id: "dropbox".into(),
        kind: Kind::Dropbox,
        label: "Dropbox".into(),
        state,
        detail: one_line(detail, MAX_DETAIL),
        root: folder.as_deref().map(|path| display(path, &machine.home)),
        remote: None,
        mount_path: None,
        free: None,
        total: None,
        local_root: folder,
        local_mount: None,
    })
}

/// `dropbox status` prints one line: "Up to date", "Syncing (2 files
/// remaining)", "Paused", "Connecting…", "Dropbox isn't running!". The detail is
/// a fixed sentence rather than the tool's own line, so no file name from the
/// account can end up on a card or in a log.
pub fn parse_status(text: &str) -> (State, &'static str) {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
    let lower = line.to_ascii_lowercase();
    if lower.contains("up to date") {
        (State::UpToDate, "Up to date")
    } else if lower.contains("syncing") || lower.contains("indexing") {
        (State::Syncing, "Syncing")
    } else if lower.contains("paused") {
        (State::Paused, "Paused")
    } else if lower.contains("connecting") || lower.contains("starting") {
        (State::Syncing, "Connecting")
    } else if lower.contains("not running") || lower.contains("isn't running") {
        (State::Stopped, "Not running")
    } else if line.is_empty() {
        (State::Error, "The client printed nothing")
    } else {
        (State::Error, "Unrecognised status")
    }
}

async fn rclone(cli: &dyn Cli, mounts: &[ProcMount], units: &[MountSpec]) -> Vec<Provider> {
    let output = match cli.run("rclone", &cli::args(&["listremotes"]), STATUS_LIMIT).await {
        Ok(output) if output.ok() => output,
        _ => return Vec::new(),
    };
    let mut providers = Vec::new();
    for remote in parse_remotes(output.text()) {
        providers.push(remote_provider(cli, &remote, mounts, units).await);
    }
    providers
}

async fn remote_provider(cli: &dyn Cli, remote: &str, mounts: &[ProcMount], units: &[MountSpec]) -> Provider {
    let spec = format!("{remote}:");
    let mounted_at = mounts.iter().find(|mount| source_is(&mount.source, remote)).map(|m| m.target.clone());
    let configured = units.iter().find(|unit| unit.remote == remote).map(|unit| unit.path.clone());
    let mount_path = mounted_at.clone().or(configured);
    let about = cli.run("rclone", &cli::args(&["about", &spec, "--json"]), ABOUT_LIMIT).await;
    // Space is a bonus: a remote that is simply unmounted (its USB drive away)
    // must read `unmounted`, not `error`, even when `about` cannot answer.
    let (free, total) = match &about {
        Ok(output) if output.ok() => parse_about(output.text()).map_or((None, None), |(free, total)| {
            (Some(free), Some(total))
        }),
        _ => (None, None),
    };
    let (state, detail) = if mounted_at.is_some() {
        (State::Mounted, "Mounted")
    } else {
        (State::Unmounted, "Not mounted")
    };
    Provider {
        id: remote.to_string(),
        kind: Kind::Rclone,
        label: label_for(remote),
        state,
        detail: detail.to_string(),
        root: None,
        remote: Some(spec),
        mount_path: mount_path.as_deref().map(|path| path.to_string_lossy().into_owned()),
        free,
        total,
        local_root: None,
        local_mount: mounted_at,
    }
}

fn label_for(remote: &str) -> String {
    match remote {
        "gdrive" => "Google Drive".into(),
        "onedrive" => "OneDrive".into(),
        "dropbox" => "Dropbox".into(),
        "s3" => "S3".into(),
        other => other.to_string(),
    }
}

fn source_is(source: &str, remote: &str) -> bool {
    source == format!("{remote}:") || source.starts_with(&format!("{remote}:"))
}

/// `rclone listremotes`: one `name:` per line.
pub fn parse_remotes(text: &str) -> Vec<String> {
    let mut remotes: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        let Some(name) = line.strip_suffix(':') else { continue };
        if name.is_empty() || name.contains(char::is_whitespace) || name.contains('/') {
            continue;
        }
        if !remotes.iter().any(|known| known == name) {
            remotes.push(name.to_string());
        }
    }
    remotes
}

/// `rclone about <remote>: --json` carries space figures; anything else is the
/// remote not answering and is not worth guessing at.
pub fn parse_about(text: &str) -> Option<(u64, u64)> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    let free = value.get("free").and_then(serde_json::Value::as_u64)?;
    let total = value.get("total").and_then(serde_json::Value::as_u64)?;
    if total == 0 || free > total {
        return None;
    }
    Some((free, total))
}

/// One line of `/proc/mounts`, with the octal escapes the kernel writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcMount {
    pub source: String,
    pub target: PathBuf,
    pub fstype: String,
}

pub fn parse_proc_mounts(text: &str) -> Vec<ProcMount> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let source = unescape(fields.next()?);
            let target = PathBuf::from(unescape(fields.next()?));
            let fstype = fields.next()?.to_string();
            let _options = fields.next();
            Some(ProcMount { source, target, fstype })
        })
        .collect()
}

/// `\040` is a space, `\011` a tab, `\012` a newline, `\134` a backslash.
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let digits = &text[i + 1..i + 4];
            if let Ok(value) = u8::from_str_radix(digits, 8) {
                out.push(value as char);
                i += 4;
                continue;
            }
        }
        // A valid UTF-8 char can be several bytes; take it whole.
        let ch = text[i..].chars().next().unwrap_or('\u{fffd}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// An rclone mount that a user systemd unit starts: the remote and the path it
/// would be mounted at (which exists as a unit even while the drive is away).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountSpec {
    pub remote: String,
    pub path: PathBuf,
}

/// `systemctl --user show --property=Id --property=ExecStart -- '*.service'`:
/// blocks separated by blank lines, one `ExecStart=` per unit, whose `argv[]`
/// runs `/usr/bin/rclone mount <remote>: <path> …`.
pub fn parse_units(text: &str) -> Vec<MountSpec> {
    let mut specs = Vec::new();
    for block in text.split("\n\n") {
        let Some(exec) = block.lines().find_map(|line| line.strip_prefix("ExecStart=")) else {
            continue;
        };
        if !exec.contains("rclone") {
            continue;
        }
        let tokens: Vec<&str> = exec.split_whitespace().collect();
        let Some(at) = tokens.iter().position(|token| *token == "mount") else { continue };
        let (Some(remote), Some(path)) = (tokens.get(at + 1), tokens.get(at + 2)) else { continue };
        let Some(name) = remote.strip_suffix(':') else { continue };
        if name.is_empty() || !path.starts_with('/') {
            continue;
        }
        specs.push(MountSpec { remote: name.to_string(), path: PathBuf::from(*path) });
    }
    specs
}

async fn units(cli: &dyn Cli) -> Vec<MountSpec> {
    let args = cli::args(&["--user", "show", "--property=Id", "--property=ExecStart", "--", "*.service"]);
    match cli.run("systemctl", &args, UNITS_LIMIT).await {
        Ok(output) if output.ok() => parse_units(&output.stdout),
        _ => Vec::new(),
    }
}

/// A path for display: `~` for the user's home, as the contract shows it.
pub fn display(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// At most `max` characters on one line: a tool's answer must not be able to
/// wrap a card.
fn one_line(text: &str, max: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max {
        return clean;
    }
    let mut out: String = clean.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The status cache, with the instant it was taken.
pub struct Cache {
    pub providers: Vec<Provider>,
    pub at: Option<Instant>,
}

impl Cache {
    pub fn empty() -> Self {
        Cache { providers: Vec::new(), at: None }
    }

    pub fn fresh(&self) -> bool {
        self.at.is_some_and(|at| at.elapsed() < REFRESH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropbox_status_lines_become_states() {
        assert_eq!(parse_status("Up to date\n"), (State::UpToDate, "Up to date"));
        assert_eq!(parse_status("Syncing (2 files remaining)"), (State::Syncing, "Syncing"));
        assert_eq!(parse_status("Indexing 12 files…"), (State::Syncing, "Syncing"));
        assert_eq!(parse_status("Paused"), (State::Paused, "Paused"));
        assert_eq!(parse_status("Connecting…"), (State::Syncing, "Connecting"));
        assert_eq!(parse_status("Dropbox isn't running!"), (State::Stopped, "Not running"));
        assert_eq!(parse_status(""), (State::Error, "The client printed nothing"));
        assert_eq!(parse_status("something new"), (State::Error, "Unrecognised status"));
        // A file name the tool happens to print never survives as the detail.
        assert_eq!(parse_status("Syncing secret-name.pdf").1, "Syncing");
    }

    #[test]
    fn remotes_are_names_without_a_colon() {
        assert_eq!(parse_remotes("gdrive:\nonedrive:\n"), ["gdrive", "onedrive"]);
        assert_eq!(parse_remotes("gdrive:\ngdrive:\n"), ["gdrive"]);
        assert_eq!(parse_remotes("bad name:\nno-colon\n:\n"), Vec::<String>::new());
    }

    #[test]
    fn about_needs_free_and_total_and_a_sane_total() {
        assert_eq!(
            parse_about(r#"{"total":100,"used":10,"free":90}"#),
            Some((90, 100))
        );
        assert_eq!(parse_about(r#"{"total":0,"free":0}"#), None);
        assert_eq!(parse_about(r#"{"total":10,"free":20}"#), None);
        assert_eq!(parse_about("quota exceeded"), None);
    }

    #[test]
    fn proc_mounts_are_read_with_their_escapes() {
        let text = "gdrive: /run/media/u/My\\040Drive fuse.rclone rw,nosuid 0 0\n\
                    /dev/sda1 / ext4 rw 0 0\n";
        let mounts = parse_proc_mounts(text);
        assert_eq!(mounts.len(), 2);
        assert_eq!(mounts[0].source, "gdrive:");
        assert_eq!(mounts[0].target, PathBuf::from("/run/media/u/My Drive"));
        assert_eq!(mounts[0].fstype, "fuse.rclone");
        assert!(source_is(&mounts[0].source, "gdrive"));
        assert!(!source_is(&mounts[0].source, "gdr"));
        assert!(!source_is("/dev/sda1", "gdrive"));
    }

    #[test]
    fn a_unit_names_the_mount_point_even_while_unmounted() {
        let text = "Id=rclone-gdrive.service\n\
                    ActiveState=activating\n\
                    ExecStart={ path=/usr/bin/rclone ; argv[]=/usr/bin/rclone mount gdrive: /run/media/u/Support/GoogleDrive --cache-dir /tmp/c --vfs-cache-mode full ; ignore_errors=no ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }\n\
                    \n\
                    Id=other.service\n\
                    ExecStart={ path=/bin/true ; argv[]=/bin/true ; ignore_errors=no }\n";
        let specs = parse_units(text);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].remote, "gdrive");
        assert_eq!(specs[0].path, PathBuf::from("/run/media/u/Support/GoogleDrive"));
        // A `copy` or `sync` unit is not a mount.
        assert!(parse_units("ExecStart={ argv[]=/usr/bin/rclone copy a: b: }").is_empty());
        assert!(parse_units("ExecStart={ argv[]=/usr/bin/rclone mount /tmp --flag }").is_empty());
    }

    #[test]
    fn a_home_path_is_shown_with_a_tilde() {
        let home = Path::new("/home/u");
        assert_eq!(display(Path::new("/home/u/Dropbox"), home), "~/Dropbox");
        assert_eq!(display(Path::new("/home/u"), home), "~");
        assert_eq!(display(Path::new("/run/media/x"), home), "/run/media/x");
    }

    #[test]
    fn a_status_cache_is_fresh_only_after_a_read() {
        let mut cache = Cache::empty();
        assert!(!cache.fresh(), "never read is not fresh");
        cache.at = Some(Instant::now());
        assert!(cache.fresh());
        cache.at = Some(Instant::now() - REFRESH - Duration::from_secs(1));
        assert!(!cache.fresh(), "a minute old is due for a refresh");
    }

    #[test]
    fn the_state_names_are_the_contracts() {
        for (state, name) in [
            (State::UpToDate, "uptodate"),
            (State::Syncing, "syncing"),
            (State::Paused, "paused"),
            (State::Stopped, "stopped"),
            (State::Missing, "missing"),
            (State::Error, "error"),
            (State::Mounted, "mounted"),
            (State::Unmounted, "unmounted"),
        ] {
            assert_eq!(state.as_str(), name);
            assert_eq!(serde_json::to_value(state).expect("JSON"), serde_json::json!(name));
        }
    }
}
