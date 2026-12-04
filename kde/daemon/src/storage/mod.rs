//! Cloud storage: providers, projects, recent files and transfers, and
//! `org.coucou.Storage1` (DESIGN.md 6.5; CONTRACT.md 1.1).
//!
//! Four jobs, in five files:
//!
//! * `providers` — what is on this machine now: the Dropbox client's state, each
//!   rclone remote, its mount and its free space;
//! * `projects` — the register, `SetProject`'s validation, and `project_for`,
//!   which the registry uses to label a session;
//! * `recent` — the newest files under a project's cloud folders;
//! * `transfer` — the guardrails and the three ways a file is copied;
//! * `links` — a share link, and showing a local file in Dolphin.
//!
//! Nothing leaves the machine on its own: every copy and every link comes from
//! a caller-checked method, and no method ever moves or deletes a user's file.
//! The command line tools are behind [`cli::Cli`], so every test runs on fakes
//! and never touches the real Dropbox, Drive or home.

pub mod cli;
mod iface;
mod links;
mod projects;
mod providers;
mod recent;
mod time;
mod transfer;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use projects::project_for;

/// The running storage. The session snapshot carries `projects`, and the
/// registry (which serves it) is not this package's to edit: the owner can fill
/// that field from here in two lines. Set once by [`start`].
static CURRENT: OnceLock<Arc<Storage>> = OnceLock::new();

/// The running storage, or None before [`start`] (a unit test, a bin that
/// serves only part of the daemon).
#[allow(dead_code)]
pub fn current() -> Option<Arc<Storage>> {
    CURRENT.get().cloned()
}

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};
use tokio::sync::mpsc;
use zbus::object_server::SignalEmitter;

use providers::Provider;
use transfer::{Destination, Progress, Step};

/// What can go wrong before a failure becomes a D-Bus error (CONTRACT.md,
/// errors). Each variant is one `org.coucou.Error.*` name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
    // Part of the contract's error set; nothing in storage is stale.
    #[allow(dead_code)]
    Stale(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Failure::NotFound(message)
            | Failure::Refused(message)
            | Failure::Invalid(message)
            | Failure::Unavailable(message)
            | Failure::Stale(message) => message,
        };
        f.write_str(message)
    }
}

/// What the bus hears from this package.
#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    Progress(String, String),
    Done(String, String),
    Changed,
}

pub struct Storage {
    home: PathBuf,
    cli: Arc<dyn cli::Cli>,
    machine: providers::Machine,
    projects: projects::Store,
    status: Mutex<providers::Cache>,
    /// One refresh at a time: `Status` and the timer must not both run the CLI.
    refreshing: tokio::sync::Mutex<()>,
    recent: recent::Recent,
    jobs: Mutex<Jobs>,
    /// Absent in tests: the rules are the same code path, only the signal is
    /// skipped.
    emitter: Option<SignalEmitter<'static>>,
    recorded: Mutex<Vec<Signal>>,
}

#[derive(Default)]
struct Jobs {
    next: u64,
    /// The files of every job that has not finished, so a long upload can be
    /// seen without the signal log.
    #[allow(dead_code)]
    active: BTreeMap<String, usize>,
}

impl Storage {
    /// The real machine: the user's home, the real commands.
    pub fn new() -> Self {
        Self::build(coucou_core::platform::home_dir(), Arc::new(cli::System), None)
    }

    /// A daemon connection: every signal goes out on it.
    fn with_emitter(home: PathBuf, emitter: SignalEmitter<'static>) -> Self {
        Self::build(home, Arc::new(cli::System), Some(emitter))
    }

    fn build(home: PathBuf, cli: Arc<dyn cli::Cli>, emitter: Option<SignalEmitter<'static>>) -> Self {
        Storage {
            machine: providers::Machine::new(&home),
            projects: projects::Store::new(&home),
            home,
            cli,
            status: Mutex::new(providers::Cache::empty()),
            refreshing: tokio::sync::Mutex::new(()),
            recent: recent::Recent::new(),
            jobs: Mutex::new(Jobs::default()),
            emitter,
            recorded: Mutex::new(Vec::new()),
        }
    }

    /// A storage whose home is `home` and whose commands are `cli` — what every
    /// test uses, never the real home.
    #[cfg(test)]
    pub(crate) fn in_home(home: &std::path::Path, cli: Arc<dyn cli::Cli>) -> Self {
        let mut storage = Self::build(home.to_path_buf(), cli, None);
        // The mount table and `$PATH` are machine facts; a test points both at
        // its own empty values so nothing on the test machine can change an
        // answer.
        storage.machine.proc_mounts = home.join("proc-mounts");
        storage.machine.path = Some(std::ffi::OsString::new());
        storage
    }

    /// Test-only view of what the bus would have heard.
    #[cfg(test)]
    pub(crate) fn signals(&self) -> Vec<Signal> {
        self.recorded.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    // ── Providers ─────────────────────────────────────────────────────────────

    /// The providers, from the cache when it is younger than a minute and from
    /// the tools otherwise. A call that cannot answer loses a provider, never
    /// the whole status.
    ///
    /// A read that is already running is not waited for: the first `Status`
    /// after the daemon starts would otherwise sit behind a slow `rclone about`
    /// for seconds. The caller gets the last list (empty before the first read)
    /// and the `Changed` that follows the read brings it back.
    pub async fn providers(&self) -> Vec<Provider> {
        if let Some(providers) = self.cached_providers() {
            return providers;
        }
        let Ok(_guard) = self.refreshing.try_lock() else {
            return self.status.lock().unwrap_or_else(|p| p.into_inner()).providers.clone();
        };
        // Another caller may have finished a read while this one waited.
        if let Some(providers) = self.cached_providers() {
            return providers;
        }
        self.read_providers().await
    }

    /// The providers, waiting for a read already in flight. A user action that
    /// must know whether a provider exists (`SetProject`, `FileTo`) may not be
    /// refused because the first read of the daemon had not finished yet.
    async fn providers_settled(&self) -> Vec<Provider> {
        if let Some(providers) = self.cached_providers() {
            return providers;
        }
        let _guard = self.refreshing.lock().await;
        if let Some(providers) = self.cached_providers() {
            return providers;
        }
        self.read_providers().await
    }

    /// One discovery, stored for the next minute. The caller holds
    /// `refreshing`, so only one of these runs at a time.
    async fn read_providers(&self) -> Vec<Provider> {
        let providers = providers::discover(self.cli.as_ref(), &self.machine).await;
        {
            let mut cache = self.status.lock().unwrap_or_else(|p| p.into_inner());
            cache.providers = providers.clone();
            cache.at = Some(std::time::Instant::now());
        }
        providers
    }

    fn cached_providers(&self) -> Option<Vec<Provider>> {
        let cache = self.status.lock().unwrap_or_else(|p| p.into_inner());
        cache.fresh().then(|| cache.providers.clone())
    }

    /// The contract's StorageStatus.
    pub async fn status_json(&self) -> String {
        let providers = self.providers().await;
        json!({ "providers": providers }).to_string()
    }

    /// Re-reads the providers and announces a real change. The timer calls this;
    /// a failed read keeps the last good list rather than emptying the card. A
    /// read already in flight (an on-demand `Status`) is not duplicated.
    async fn refresh_and_announce(&self) {
        let Ok(_guard) = self.refreshing.try_lock() else { return };
        let before = {
            let cache = self.status.lock().unwrap_or_else(|p| p.into_inner());
            serde_json::to_string(&cache.providers).unwrap_or_default()
        };
        let providers = providers::discover(self.cli.as_ref(), &self.machine).await;
        let after = serde_json::to_string(&providers).unwrap_or_default();
        {
            let mut cache = self.status.lock().unwrap_or_else(|p| p.into_inner());
            cache.providers = providers;
            cache.at = Some(std::time::Instant::now());
        }
        if before != after {
            self.emit(Signal::Changed).await;
        }
    }

    // ── Projects ──────────────────────────────────────────────────────────────

    pub fn projects(&self) -> Vec<projects::Project> {
        self.projects.load()
    }

    pub fn projects_json(&self) -> String {
        let list: Vec<Value> = self.projects().iter().map(projects::Project::to_json).collect();
        Value::Array(list).to_string()
    }

    /// `SetProject`: validated against the providers found now, written whole.
    pub async fn set_project(&self, json: &str) -> Result<projects::Project, Failure> {
        let value: Value = serde_json::from_str(json)
            .map_err(|_| Failure::Invalid("the project is not JSON".into()))?;
        let providers = self.providers_settled().await;
        let known = |id: &str| providers.iter().any(|provider| provider.id == id);
        let saved = self.projects.set(&value, &known)?;
        self.emit(Signal::Changed).await;
        Ok(saved)
    }

    // ── Recent ────────────────────────────────────────────────────────────────

    /// The newest files in one project's cloud folders, or in every project's
    /// when `project` is empty. A project that does not exist is `NotFound`.
    pub async fn recent_json(&self, project: &str, limit: u32) -> Result<String, Failure> {
        let limit = recent::bounded(limit);
        let all = self.projects();
        let chosen: Vec<&projects::Project> = if project.is_empty() {
            all.iter().collect()
        } else {
            vec![all.iter().find(|p| p.id == project).ok_or_else(|| {
                Failure::NotFound(format!("no project {project:?}"))
            })?]
        };
        let providers = self.providers().await;
        let mut files = Vec::new();
        for chosen in chosen {
            files.extend(self.recent.for_project(self.cli.as_ref(), &providers, chosen, limit).await);
        }
        files.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
        files.truncate(limit);
        Ok(serde_json::to_string(&files).unwrap_or_else(|_| "[]".into()))
    }

    /// `FileTo`: copy files into a project's default cloud folder.
    pub async fn file_to(
        self: &Arc<Self>,
        paths: &[String],
        project: &str,
        subdir: &str,
        options: &str,
    ) -> Result<String, Failure> {
        let options = transfer::Options::parse(options)?;
        let project = self
            .projects
            .find(project)
            .ok_or_else(|| Failure::NotFound(format!("no project {project:?}")))?;
        let cloud = project
            .default_destination()
            .cloned()
            .ok_or_else(|| Failure::Invalid(format!("{}.cloud names no destination", project.id)))?;
        if !valid_subdir(subdir) {
            return Err(Failure::Invalid("subdir must be a relative path".into()));
        }
        let dest = self.destination(&cloud.provider, &cloud.path, subdir).await?;
        self.queue(paths, dest, options).await
    }

    /// `Upload`: copy files to a provider path such as `gdrive:Shared/results`.
    pub async fn upload(self: &Arc<Self>, paths: &[String], target: &str, options: &str) -> Result<String, Failure> {
        let options = transfer::Options::parse(options)?;
        let (provider, path) = self.upload_target(target).await?;
        let dest = self.destination(&provider, &path, "").await?;
        self.queue(paths, dest, options).await
    }

    /// `gdrive:Shared/results`, `dropbox:Research/x` or a bare `Research/x`
    /// (Dropbox). The final segment of a provider path is a directory to copy
    /// into, not a file to replace.
    async fn upload_target(&self, target: &str) -> Result<(String, String), Failure> {
        let target = target.trim();
        if target.is_empty() {
            return Err(Failure::Invalid("no target was given".into()));
        }
        if let Some((name, rest)) = target.split_once(':') {
            let rest = rest.trim_matches('/');
            if rest.is_empty() {
                return Err(Failure::Invalid("the target must name a folder, not the remote's root".into()));
            }
            if !projects::valid_cloud_path(rest) {
                return Err(Failure::Invalid("the target must be a relative provider path".into()));
            }
            if name != "dropbox" {
                let providers = self.providers_settled().await;
                if !providers.iter().any(|p| p.id == name && p.remote.is_some()) {
                    return Err(Failure::NotFound(format!("no rclone remote named {name:?}")));
                }
            }
            return Ok((name.to_string(), rest.to_string()));
        }
        if target.starts_with('/') || target.starts_with('~') {
            return Err(Failure::Invalid("Upload takes a provider path, not a local path".into()));
        }
        let rest = target.trim_matches('/');
        if !projects::valid_cloud_path(rest) {
            return Err(Failure::Invalid("the target must be a relative provider path".into()));
        }
        Ok(("dropbox".to_string(), rest.to_string()))
    }

    /// The destination for a provider and a folder path, with `subdir` appended.
    async fn destination(&self, provider: &str, path: &str, subdir: &str) -> Result<Destination, Failure> {
        let providers = self.providers_settled().await;
        let found = providers
            .iter()
            .find(|p| p.id == provider)
            .ok_or_else(|| Failure::NotFound(format!("no provider {provider:?}")))?;
        let relative = join_relative(path, subdir);
        match found.kind {
            providers::Kind::Dropbox => match found.local_root.as_deref() {
                Some(root) => Ok(Destination::Dropbox(root.join(&relative))),
                // No synced folder: `dbxcli put` is the only way onto the account.
                None if self.machine.has("dbxcli") => Ok(Destination::Dbxcli(relative)),
                None => Err(Failure::Unavailable(
                    "the Dropbox folder is not on this machine and dbxcli is not installed".into(),
                )),
            },
            providers::Kind::Rclone => {
                Ok(Destination::Rclone { remote: found.id.clone(), path: relative })
            }
        }
    }

    /// The shared half of `FileTo` and `Upload`: guardrails, destination names,
    /// then the background job.
    async fn queue(self: &Arc<Self>, paths: &[String], dest: Destination, options: transfer::Options) -> Result<String, Failure> {
        let steps = transfer::prepare(paths, options)?;
        let mut existing = transfer::existing(self.cli.as_ref(), &dest).await?;
        let mut planned = Vec::with_capacity(steps.len());
        for step in steps {
            let name = transfer::name_for(&step.name, &existing, options.overwrite)?;
            existing.push(name.clone());
            planned.push(Step { name, ..step });
        }
        let job = {
            let mut jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
            jobs.next += 1;
            let job = job_id(jobs.next);
            jobs.active.insert(job.clone(), planned.len());
            job
        };
        // The job id goes back to the caller before the copy starts: a UI shows
        // the row at once and the signals arrive on its signal stream.
        let app = self.clone();
        let started = job.clone();
        tokio::spawn(async move { app.execute(started, dest, planned).await });
        Ok(job)
    }

    /// Runs one queued job and forwards its progress. A panic in the worker is
    /// reported as a failed job, never left as a row that never finishes.
    async fn execute(self: Arc<Self>, job: String, dest: Destination, steps: Vec<Step>) {
        let total = steps.len();
        let (tx, mut rx) = mpsc::unbounded_channel::<Progress>();
        let cli = self.cli.clone();
        let work = {
            let dest = dest.clone();
            tokio::spawn(async move {
                let mut report = |progress: Progress| {
                    let _ = tx.send(progress);
                };
                transfer::run(cli.as_ref(), &dest, &steps, &mut report).await
            })
        };
        while let Some(progress) = rx.recv().await {
            let json = json!({
                "job": job,
                "done": progress.done,
                "total": progress.total,
                "bytes": progress.bytes,
                "totalBytes": progress.total_bytes,
                "file": progress.file,
            })
            .to_string();
            self.emit(Signal::Progress(job.clone(), json)).await;
        }
        let outcomes = match work.await {
            Ok(outcomes) => outcomes,
            Err(error) => {
                eprintln!("storage: a {total}-file job's worker ended: {error}");
                Vec::new()
            }
        };
        let files: Vec<Value> = outcomes
            .iter()
            .map(|outcome| {
                let mut file = json!({ "from": outcome.from, "to": outcome.to, "ok": outcome.error.is_none() });
                if let (Some(error), Some(map)) = (&outcome.error, file.as_object_mut()) {
                    map.insert("error".into(), Value::String(error.clone()));
                }
                file
            })
            .collect();
        let mut error = outcomes.iter().find_map(|outcome| outcome.error.clone());
        if outcomes.len() != total && error.is_none() {
            // A worker that died took the rest of the job with it.
            error = Some("the copy did not finish".to_string());
        }
        let ok = outcomes.len() == total && outcomes.iter().all(|outcome| outcome.error.is_none());
        let json = json!({ "job": job, "ok": ok, "files": files, "error": error }).to_string();
        self.jobs.lock().unwrap_or_else(|p| p.into_inner()).active.remove(&job);
        self.emit(Signal::Done(job.clone(), json)).await;
    }

    // ── Links and revealing ───────────────────────────────────────────────────

    pub async fn share_link(&self, path: &str) -> Result<String, Failure> {
        let providers = self.providers_settled().await;
        links::share_link(self.cli.as_ref(), &providers, &self.home, path).await
    }

    pub async fn reveal(&self, path: &str) -> Result<(), Failure> {
        let providers = self.providers_settled().await;
        links::reveal(self.cli.as_ref(), &providers, &self.home, path).await
    }

    // ── Signals ───────────────────────────────────────────────────────────────

    async fn emit(&self, signal: Signal) {
        {
            let mut recorded = self.recorded.lock().unwrap_or_else(|p| p.into_inner());
            recorded.push(signal.clone());
            if recorded.len() > 256 {
                recorded.remove(0);
            }
        }
        let Some(emitter) = &self.emitter else { return };
        match signal {
            Signal::Progress(job, json) => iface::emit_progress(emitter, &job, &json).await,
            Signal::Done(job, json) => iface::emit_done(emitter, &job, &json).await,
            Signal::Changed => iface::emit_changed(emitter).await,
        }
    }
}

impl Default for Storage {
    fn default() -> Self {
        Self::new()
    }
}

/// A subdirectory below a cloud folder: relative, and unable to climb out of it.
fn valid_subdir(subdir: &str) -> bool {
    let trimmed = subdir.trim_matches('/');
    trimmed.is_empty() || projects::valid_cloud_path(trimmed)
}

fn join_relative(base: &str, extra: &str) -> String {
    let base = base.trim_matches('/');
    let extra = extra.trim_matches('/');
    match (base.is_empty(), extra.is_empty()) {
        (true, true) => String::new(),
        (true, false) => extra.to_string(),
        (false, true) => base.to_string(),
        (false, false) => format!("{base}/{extra}"),
    }
}

/// A job id for this daemon's lifetime, and the job's own size.
fn job_id(next: u64) -> String {
    format!("j-{next}")
}

/// Serves `org.coucou.Storage1` on the daemon's connection and starts the status
/// timer. Returns once the interface is registered.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let app = Arc::new(Storage::with_emitter(coucou_core::platform::home_dir(), emitter));
    let _ = CURRENT.set(app.clone());
    // The old register seeds the new one once; a failure is logged and the
    // daemon keeps running with what it has.
    app.projects.seed();
    conn.object_server()
        .at(crate::OBJECT_PATH, iface::Storage1::new(app.clone()))
        .await?;
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(providers::REFRESH);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            app.refresh_and_announce().await;
        }
    });
    Ok(())
}
