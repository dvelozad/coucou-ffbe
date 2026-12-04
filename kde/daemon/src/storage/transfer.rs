//! Transfers: the guardrails every copy follows, and the three ways a file
//! leaves this machine (CONTRACT.md 1.1, TransferOptions and behaviour 7-8;
//! DESIGN.md 6.5).
//!
//! The rules live in one place because a UI must not be able to bypass them by
//! calling `Upload` instead of `FileTo`:
//!
//! * copy only — a source is opened read-only and never renamed or removed;
//! * regular files only, the user's own, never `/proc`, `/sys` or a device;
//! * a destination name that differs from an existing one only by case is
//!   refused (Dropbox would make a conflict copy);
//! * over 500 MB needs `confirmLarge`; raw simulation output needs `confirmRaw`;
//! * an existing name becomes " (2)" unless `overwrite` says otherwise.
//!
//! Directories are refused in this phase. A folder should be copied file by
//! file with the same rules (each file still needs its own confirmation for
//! size and format), keeps its relative layout under the subdirectory, and
//! reports every file in `JobDone` — that is the extension point, and it is not
//! implemented yet.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use super::cli::{self, Cli, Error};
use super::Failure;

/// 500 MB, the contract's threshold for asking first.
pub const LARGE: u64 = 500 * 1024 * 1024;
/// A `log.lammps`-style log is raw output once it is this big.
pub const RAW_LOG: u64 = 50 * 1024 * 1024;
/// Extensions that are always a simulation's raw output.
pub const RAW_EXTENSIONS: &[&str] = &["xtc", "trr", "dcd", "lammpstrj", "nc", "h5", "dump"];
/// One call is a handful of files a person picked, not a directory tree.
const MAX_FILES: usize = 64;
const RCLONE_STATS: Duration = Duration::from_secs(30 * 60);
/// A progress line per 150 ms is already more than a card can show.
const PROGRESS_EVERY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Options {
    pub confirm_large: bool,
    pub confirm_raw: bool,
    pub overwrite: bool,
}

impl Options {
    /// An absent or empty string is the defaults; anything else must be exactly
    /// the contract's object, so a UI typo is refused rather than ignored.
    pub fn parse(text: &str) -> Result<Options, Failure> {
        if text.trim().is_empty() {
            return Ok(Options::default());
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|err| Failure::Invalid(format!("options: {}", first_line(&err.to_string()))))?;
        // A struct also deserialises from a JSON array; the contract's options
        // are an object, and `[]` is a UI bug rather than "the defaults".
        if !value.is_object() {
            return Err(Failure::Invalid("options is not a JSON object".into()));
        }
        serde_json::from_value(value).map_err(|err| Failure::Invalid(format!("options: {}", first_line(&err.to_string()))))
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("not TransferOptions").chars().take(120).collect()
}

/// Where a copy goes. One enum so the rules above cannot be applied to one
/// backend and forgotten for another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// Into the synced Dropbox folder: an ordinary file copy, never a move.
    Dropbox(PathBuf),
    /// Onto a Dropbox account this machine has no synced folder for.
    Dbxcli(String),
    /// `rclone copyto remote:path/name`.
    Rclone { remote: String, path: String },
}

impl Destination {
    /// What the file is called in `JobDone` and on a card: the local path for a
    /// synced folder, the provider path otherwise.
    pub fn display(&self, name: &str) -> String {
        match self {
            Destination::Dropbox(dir) => dir.join(name).to_string_lossy().into_owned(),
            Destination::Dbxcli(path) => join_spec("dropbox:", path, name),
            Destination::Rclone { remote, path } => join_spec(&format!("{remote}:"), path, name),
        }
    }

    /// The command's destination, spaced away from the display form.
    fn spec(&self, name: &str) -> String {
        match self {
            Destination::Dropbox(dir) => dir.join(name).to_string_lossy().into_owned(),
            Destination::Dbxcli(path) => join_spec("", path, name),
            Destination::Rclone { remote, path } => join_spec(&format!("{remote}:"), path, name),
        }
    }
}

fn join_spec(root: &str, path: &str, name: &str) -> String {
    let path = path.trim_matches('/');
    if path.is_empty() {
        format!("{root}{name}")
    } else {
        format!("{root}{path}/{name}")
    }
}

/// One file to copy, with what the rules needed to know about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub from: PathBuf,
    pub name: String,
    pub size: u64,
}

/// The user's files, checked before anything is queued. A refusal here leaves
/// nothing half-done: the caller gets `org.coucou.Error.Invalid` (or `Refused`)
/// and no job exists.
pub fn prepare(paths: &[String], options: Options) -> Result<Vec<Step>, Failure> {
    if paths.is_empty() {
        return Err(Failure::Invalid("no files were given".into()));
    }
    if paths.len() > MAX_FILES {
        return Err(Failure::Invalid(format!("more than {MAX_FILES} files in one transfer")));
    }
    let euid = unsafe { libc::geteuid() };
    let mut steps = Vec::with_capacity(paths.len());
    for path in paths {
        let path = expand(path);
        if !path.is_absolute() {
            return Err(Failure::Invalid("every file must be an absolute path".into()));
        }
        if forbidden(&path) {
            return Err(Failure::Refused("a file under /proc, /sys or /dev cannot be sent".into()));
        }
        let meta = std::fs::metadata(&path)
            .map_err(|_| Failure::NotFound(format!("{} does not exist", cli::name_of(&path))))?;
        if meta.is_dir() {
            return Err(Failure::Invalid(format!(
                "{} is a directory; this phase copies files only",
                cli::name_of(&path)
            )));
        }
        if !meta.is_file() {
            return Err(Failure::Refused(format!("{} is not a regular file", cli::name_of(&path))));
        }
        use std::os::unix::fs::MetadataExt;
        if !owned(meta.uid(), euid) {
            return Err(Failure::Refused(format!("{} belongs to another user", cli::name_of(&path))));
        }
        let name = cli::name_of(&path);
        if raw_format(&name, meta.len()) && !options.confirm_raw {
            return Err(Failure::Invalid(format!(
                "{} is raw simulation output; confirmRaw is needed",
                name
            )));
        }
        if meta.len() > LARGE && !options.confirm_large {
            return Err(Failure::Invalid(format!("{} is over 500 MB; confirmLarge is needed", name)));
        }
        steps.push(Step { from: path, name, size: meta.len() });
    }
    Ok(steps)
}

/// `~/x` is what a drop target gives; only the home prefix is expanded, and
/// nothing else in the environment may decide where a file is.
fn expand(path: &str) -> PathBuf {
    if path == "~" {
        return std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn forbidden(path: &Path) -> bool {
    ["/proc", "/sys", "/dev"].iter().any(|root| path.starts_with(root))
}

/// The file must be the caller's: sending another account's file is not
/// something a widget should be able to do, even on a shared machine.
pub fn owned(uid: u32, euid: u32) -> bool {
    uid == euid
}

/// `.xtc`, `.trr`, `.dcd`, `.lammpstrj`, `.nc`, `.h5`, `.dump` always; a
/// `log.lammps`-style log once it is over 50 MB.
pub fn raw_format(name: &str, size: u64) -> bool {
    let lower = name.to_ascii_lowercase();
    if let Some((_, extension)) = lower.rsplit_once('.') {
        if RAW_EXTENSIONS.contains(&extension) {
            return true;
        }
    }
    lower.starts_with("log.") && size > RAW_LOG
}

/// The destination name for `name` among `existing`: the name itself, or a
/// " (2)" variant when it is taken. A name that differs from an existing one
/// only by case is refused, with or without `overwrite`.
pub fn name_for(name: &str, existing: &[String], overwrite: bool) -> Result<String, Failure> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return Err(Failure::Invalid("the file's name cannot be used as a destination".into()));
    }
    if existing.iter().any(|known| known != name && known.eq_ignore_ascii_case(name)) {
        return Err(Failure::Invalid(format!(
            "{name} differs only by case from a file already there"
        )));
    }
    if !existing.iter().any(|known| known == name) {
        return Ok(name.to_string());
    }
    if overwrite {
        return Ok(name.to_string());
    }
    let (stem, extension) = split_name(name);
    for counter in 2..10_000u32 {
        let candidate = format!("{stem} ({counter}){extension}");
        if !existing.iter().any(|known| known.eq_ignore_ascii_case(&candidate)) {
            return Ok(candidate);
        }
    }
    Err(Failure::Invalid(format!("no free name is left for {name}")))
}

fn split_name(name: &str) -> (String, String) {
    // A dot at the start is part of the name, not an extension.
    match name.rfind('.') {
        Some(at) if at > 0 => (name[..at].to_string(), name[at..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// What is already in the destination directory. An empty or missing directory
/// is an empty list; a directory that cannot be listed is an error, because the
/// case rule cannot be applied without it.
pub async fn existing(cli: &dyn Cli, dest: &Destination) -> Result<Vec<String>, Failure> {
    match dest {
        Destination::Dropbox(dir) => match std::fs::read_dir(dir) {
            Ok(entries) => Ok(entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(Failure::Unavailable(format!("cannot list the destination: {}", err.kind()))),
        },
        Destination::Dbxcli(path) => {
            let args = if path.trim_matches('/').is_empty() {
                cli::args(&["ls"])
            } else {
                cli::args(&["ls", path])
            };
            match cli.run("dbxcli", &args, Duration::from_secs(30)).await {
                Ok(output) if output.ok() => Ok(parse_dbxcli_ls(output.text())),
                Ok(output) if missing_path(&output.stderr) => Ok(Vec::new()),
                Ok(_) => Err(Failure::Unavailable("dbxcli could not list the destination".into())),
                Err(Error::Missing) => Err(Failure::Unavailable("dbxcli is not installed".into())),
                Err(_) => Err(Failure::Unavailable("dbxcli did not answer".into())),
            }
        }
        Destination::Rclone { remote, path } => {
            let spec = join_spec(&format!("{remote}:"), path, "").trim_end_matches('/').to_string();
            let args = cli::args(&["lsjson", &spec, "--max-depth", "1"]);
            match cli.run("rclone", &args, Duration::from_secs(60)).await {
                Ok(output) if output.ok() => Ok(parse_lsjson_names(&output.text())),
                Ok(output) if missing_path(&output.stderr) => Ok(Vec::new()),
                Ok(_) => Err(Failure::Unavailable("rclone could not list the destination".into())),
                Err(Error::Missing) => Err(Failure::Unavailable("rclone is not installed".into())),
                Err(_) => Err(Failure::Unavailable("rclone did not answer".into())),
            }
        }
    }
}

/// rclone's wording when the target directory does not exist yet.
fn missing_path(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("not found") || lower.contains("doesn't exist") || lower.contains("directory not found")
}

/// `dbxcli ls`: one entry per line, directories with a trailing slash.
pub fn parse_dbxcli_ls(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case("not found"))
        .map(|line| line.trim_end_matches('/').to_string())
        .filter(|name| !name.is_empty() && !name.contains('/'))
        .collect()
}

/// `rclone lsjson`: `{"Path","Name","Size","ModTime","IsDir"}` per entry.
pub fn parse_lsjson_names(text: &str) -> Vec<String> {
    let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(text.trim()) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| entry.get("Name").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// One progress figure for the bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub bytes: u64,
    pub total_bytes: u64,
    pub file: String,
}

/// One file's result, for `JobDone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub from: String,
    pub to: String,
    pub error: Option<String>,
}

/// Copies every step, reporting progress as it goes. A failure on one file does
/// not stop the rest: `JobDone` must report every file that was asked for.
pub async fn run(
    cli: &dyn Cli,
    dest: &Destination,
    steps: &[Step],
    report: &mut (dyn FnMut(Progress) + Send),
) -> Vec<Outcome> {
    let total_bytes: u64 = steps.iter().fold(0u64, |sum, step| sum.saturating_add(step.size));
    let total = steps.len();
    let mut outcomes = Vec::with_capacity(total);
    let mut done_bytes = 0u64;
    let mut last = Instant::now() - PROGRESS_EVERY;
    for (index, step) in steps.iter().enumerate() {
        let to = dest.display(&step.name);
        let mut sent = 0u64;
        let copied = match dest {
            Destination::Dropbox(dir) => copy_local(&step.from, &dir.join(&step.name), &mut |bytes| {
                let now = Instant::now();
                if now.duration_since(last) >= PROGRESS_EVERY || bytes >= step.size {
                    last = now;
                    report(Progress {
                        done: index,
                        total,
                        bytes: done_bytes.saturating_add(bytes),
                        total_bytes,
                        file: step.name.clone(),
                    });
                }
            })
            .await,
            Destination::Dbxcli(path) => {
                let args = cli::args(&["put", &step.from.to_string_lossy(), &dest_spec(path, &step.name)]);
                report(Progress {
                    done: index,
                    total,
                    bytes: done_bytes,
                    total_bytes,
                    file: step.name.clone(),
                });
                match cli.run("dbxcli", &args, RCLONE_STATS).await {
                    Ok(output) if output.ok() => Ok(()),
                    Ok(output) => Err(Error::Exit(output.code)),
                    Err(error) => Err(error),
                }
            }
            Destination::Rclone { .. } => {
                let mut on_line = |line: &str| {
                    if let Some((bytes, _)) = parse_stats_line(line) {
                        let bytes = bytes.min(step.size);
                        if bytes > sent {
                            sent = bytes;
                            report(Progress {
                                done: index,
                                total,
                                bytes: done_bytes.saturating_add(sent),
                                total_bytes,
                                file: step.name.clone(),
                            });
                        }
                    }
                };
                let args = cli::args(&[
                    "copyto",
                    &step.from.to_string_lossy(),
                    &dest.spec(&step.name),
                    "--stats",
                    "1s",
                    "--stats-one-line",
                    "--stats-log-level",
                    "NOTICE",
                ]);
                let result = cli.run_lines("rclone", &args, RCLONE_STATS, &mut on_line).await;
                result.and_then(|output| if output.ok() { Ok(()) } else { Err(Error::Exit(output.code)) })
            }
        };
        let error = copied.err().map(reason);
        if error.is_none() {
            done_bytes = done_bytes.saturating_add(step.size);
        }
        report(Progress {
            done: index + 1,
            total,
            bytes: done_bytes,
            total_bytes,
            file: step.name.clone(),
        });
        outcomes.push(Outcome { from: step.from.to_string_lossy().into_owned(), to, error });
    }
    outcomes
}

fn dest_spec(path: &str, name: &str) -> String {
    join_spec("", path, name)
}

/// A failed backend as one short sentence for `JobDone`: the tool and the exit
/// code, never its stderr (which may quote a path from the account).
fn reason(error: Error) -> String {
    match error {
        Error::Missing => "the tool is not installed".to_string(),
        Error::Timeout => "the tool did not answer in time".to_string(),
        Error::Exit(Some(code)) => format!("the copy failed (exit {code})"),
        Error::Exit(None) => "the copy was killed".to_string(),
        Error::Spawn(why) => format!("the tool could not be started ({why})"),
    }
}

/// A file copy that never blocks the runtime for a whole gigabyte and can say
/// how far it got. The source is only ever read; the destination is created or
/// truncated, which is what "copy into the folder" means.
pub async fn copy_local(
    from: &Path,
    to: &Path,
    on_bytes: &mut (dyn FnMut(u64) + Send),
) -> Result<(), Error> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    if let Some(parent) = to.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| Error::Spawn(err.kind().to_string()))?;
    }
    let mut source = tokio::fs::File::open(from).await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
    let mut target = tokio::fs::File::create(to).await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut written = 0u64;
    loop {
        let read = source.read(&mut buffer).await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
        if read == 0 {
            break;
        }
        target
            .write_all(&buffer[..read])
            .await
            .map_err(|err| Error::Spawn(err.kind().to_string()))?;
        written += read as u64;
        on_bytes(written);
    }
    target.flush().await.map_err(|err| Error::Spawn(err.kind().to_string()))?;
    Ok(())
}

/// `rclone --stats-one-line`: "Transferred:   1.234 MiB / 5.678 MiB, 21%, …".
/// Returns (bytes done, bytes total) when the line carries a transfer figure.
pub fn parse_stats_line(line: &str) -> Option<(u64, u64)> {
    let at = line.find("Transferred:")?;
    let rest = line[at + "Transferred:".len()..].trim_start();
    let amount = rest.split(',').next()?.trim();
    let (done, total) = amount.split_once('/')?;
    let done = parse_size(done.trim())?;
    let total = parse_size(total.trim())?;
    if total == 0 {
        return None;
    }
    Some((done, total))
}

/// "1.234 MiB", "512 B", "2 GiB" → bytes.
fn parse_size(text: &str) -> Option<u64> {
    let mut parts = text.split_whitespace();
    let number: f64 = parts.next()?.replace(',', "").parse().ok()?;
    let unit = parts.next().unwrap_or("B");
    let factor = match unit.to_ascii_lowercase().as_str() {
        "b" | "bytes" => 1.0,
        "kib" | "k" | "kb" => 1024.0,
        "mib" | "m" | "mb" => 1024.0 * 1024.0,
        "gib" | "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
        "tib" | "t" | "tb" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    Some((number * factor) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::cli::fake::Fake;

    #[test]
    fn options_are_the_contracts_object_and_nothing_else() {
        assert_eq!(Options::parse("").expect("defaults"), Options::default());
        assert_eq!(
            Options::parse(r#"{"confirmLarge":true,"confirmRaw":false,"overwrite":true}"#).expect("ok"),
            Options { confirm_large: true, confirm_raw: false, overwrite: true }
        );
        for bad in [
            r#"{"confirm_large":true}"#,
            r#"{"confirmLarge":"yes"}"#,
            r#"{"overwrite":true,"nonsense":1}"#,
            "[]",
            "not json",
        ] {
            assert!(Options::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn raw_formats_are_the_documented_ones() {
        for name in ["run.xtc", "a.TRR", "x.dcd", "out.lammpstrj", "f.nc", "f.h5", "f.dump"] {
            assert!(raw_format(name, 0), "{name}");
        }
        assert!(!raw_format("fig.png", 900 * 1024 * 1024));
        assert!(!raw_format("log.lammps", 10), "a small log is not raw output");
        assert!(raw_format("log.lammps", RAW_LOG + 1));
        assert!(raw_format("log.2026-12-04", RAW_LOG + 1));
        assert!(!raw_format("figure.xtc.png", 1), "only the last extension counts");
    }

    #[test]
    fn only_the_users_own_files_are_sent() {
        assert!(owned(1000, 1000));
        assert!(!owned(0, 1000), "root's files");
        assert!(!owned(1001, 1000), "somebody else's");
    }

    #[test]
    fn a_taken_name_gets_a_number_and_a_case_twin_is_refused() {
        let existing = vec!["a.txt".to_string(), "b.txt".to_string()];
        assert_eq!(name_for("c.txt", &existing, false).expect("free"), "c.txt");
        assert_eq!(name_for("a.txt", &existing, true).expect("overwrite"), "a.txt");
        assert_eq!(name_for("a.txt", &existing, false).expect("unique"), "a (2).txt");
        let both = vec!["a.txt".into(), "a (2).txt".into()];
        assert_eq!(name_for("a.txt", &both, false).expect("unique"), "a (3).txt");
        assert!(name_for("A.txt", &existing, false).is_err(), "case twin");
        assert!(name_for("A.txt", &existing, true).is_err(), "case twin even with overwrite");
        assert_eq!(name_for(".bashrc", &[], false).expect("dotfile"), ".bashrc");
        assert_eq!(
            name_for(".bashrc", &[".bashrc".into()], false).expect("dotfile numbered"),
            ".bashrc (2)"
        );
        assert!(name_for("", &[], false).is_err());
        assert!(name_for("a/b", &[], false).is_err());
    }

    #[tokio::test]
    async fn a_dropbox_with_no_synced_folder_goes_through_dbxcli() {
        let temp = std::env::temp_dir().join(format!("coucou-dbxcli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).expect("dir");
        let from = temp.join("a.txt");
        std::fs::write(&from, b"hello").expect("write");
        let fake = Fake::new()
            .on("dbxcli", &["ls"], "a.txt\nfolder/\n")
            .on("dbxcli", &["put"], "");
        let dest = Destination::Dbxcli("Research/x".into());
        assert_eq!(
            existing(&fake, &dest).await.expect("a listing"),
            ["a.txt", "folder"],
            "directories collide too"
        );

        let steps = prepare(&[from.to_string_lossy().into_owned()], Options::default()).expect("a file");
        let mut progress = Vec::new();
        let outcomes = run(&fake, &dest, &steps, &mut |p| progress.push(p)).await;
        assert_eq!(outcomes[0].error, None);
        assert_eq!(outcomes[0].to, "dropbox:Research/x/a.txt");
        let put = fake
            .calls()
            .into_iter()
            .find(|call| call.program == "dbxcli" && call.args.first().map(String::as_str) == Some("put"))
            .expect("a put");
        assert_eq!(put.args[2], "Research/x/a.txt");
        assert!(!progress.is_empty());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn rclone_stats_lines_give_bytes() {
        assert_eq!(
            parse_stats_line("Transferred:   1.234 MiB / 5.678 MiB, 21%, 1.2 MiB/s, ETA 3s"),
            Some((1293942, 5953814))
        );
        assert_eq!(parse_stats_line("Transferred:   512 B / 2 KiB, 25%"), Some((512, 2048)));
        assert_eq!(parse_stats_line("Transferred: 0 B / 0 B, -"), None);
        assert_eq!(parse_stats_line("Errors: 0"), None);
        assert_eq!(parse_stats_line("Transferred: soon / later"), None);
    }

    #[test]
    fn dbxcli_and_rclone_listings_are_names_only() {
        assert_eq!(parse_dbxcli_ls("a.png\nfolder/\n\n"), ["a.png", "folder"]);
        let json = r#"[{"Path":"a.png","Name":"a.png","Size":1,"IsDir":false},
                       {"Path":"d","Name":"d","Size":-1,"IsDir":true}]"#;
        assert_eq!(parse_lsjson_names(json), ["a.png", "d"]);
        assert_eq!(parse_lsjson_names("not json"), Vec::<String>::new());
    }

    #[test]
    fn a_destination_display_keeps_the_provider_prefix() {
        let rclone = Destination::Rclone { remote: "gdrive".into(), path: "Shared/x".into() };
        assert_eq!(rclone.display("f.png"), "gdrive:Shared/x/f.png");
        assert_eq!(rclone.spec("f.png"), "gdrive:Shared/x/f.png");
        let dropbox = Destination::Dbxcli("Research/x".into());
        assert_eq!(dropbox.display("f.png"), "dropbox:Research/x/f.png");
        assert_eq!(dropbox.spec("f.png"), "Research/x/f.png");
        let local = Destination::Dropbox(PathBuf::from("/tmp/d"));
        assert_eq!(local.display("f.png"), "/tmp/d/f.png");
    }

    #[test]
    fn the_guardrails_apply_before_a_job_exists() {
        let temp = std::env::temp_dir().join(format!("coucou-prepare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).expect("dir");
        let file = temp.join("a.bin");
        std::fs::write(&file, b"hello").expect("write");
        let dir = temp.join("sub");
        std::fs::create_dir_all(&dir).expect("dir");

        let good = prepare(&[file.to_string_lossy().into_owned()], Options::default()).expect("a file");
        assert_eq!(good.len(), 1);
        assert_eq!(good[0].size, 5);

        assert!(prepare(&[], Options::default()).is_err());
        assert!(prepare(&[dir.to_string_lossy().into_owned()], Options::default()).is_err(), "directory");
        assert!(prepare(&["relative.txt".into()], Options::default()).is_err(), "not absolute");
        assert!(prepare(&["/proc/self/status".into()], Options::default()).is_err(), "/proc");
        assert!(prepare(&["/sys/kernel".into()], Options::default()).is_err(), "/sys");
        assert!(prepare(&["/dev/null".into()], Options::default()).is_err(), "device");
        assert!(prepare(&[temp.join("nope").to_string_lossy().into_owned()], Options::default()).is_err());

        // The raw rule, named after its extension.
        let raw = temp.join("run.xtc");
        std::fs::write(&raw, b"x").expect("write");
        let raw = raw.to_string_lossy().into_owned();
        assert!(prepare(&[raw.clone()], Options::default()).is_err());
        assert!(prepare(&[raw], Options { confirm_raw: true, ..Options::default() }).is_ok());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn a_file_over_500mb_needs_a_confirmation() {
        let temp = std::env::temp_dir().join(format!("coucou-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).expect("dir");
        let file = temp.join("big.bin");
        // Sparse: the size is what the rule reads, not the blocks.
        let handle = std::fs::File::create(&file).expect("create");
        handle.set_len(LARGE + 1).expect("len");
        drop(handle);
        let path = file.to_string_lossy().into_owned();
        assert!(prepare(&[path.clone()], Options::default()).is_err());
        assert!(prepare(&[path], Options { confirm_large: true, ..Options::default() }).is_ok());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[tokio::test]
    async fn a_local_copy_reports_bytes_and_leaves_the_source_alone() {
        let temp = std::env::temp_dir().join(format!("coucou-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join("from")).expect("dir");
        let from = temp.join("from").join("a.bin");
        std::fs::write(&from, vec![7u8; 3 * 1024 * 1024 + 17]).expect("write");
        let to = temp.join("to").join("a.bin");
        let mut seen = Vec::new();
        copy_local(&from, &to, &mut |bytes| seen.push(bytes)).await.expect("copy");
        assert_eq!(std::fs::read(&to).expect("dest").len(), 3 * 1024 * 1024 + 17);
        assert!(from.exists(), "copy, never move");
        assert_eq!(*seen.last().expect("progress"), 3 * 1024 * 1024 + 17);
        assert!(seen.windows(2).all(|pair| pair[0] <= pair[1]), "monotonic");
        let _ = std::fs::remove_dir_all(&temp);
    }
}
