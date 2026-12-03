//! A stand-in for the `tauri` crate, for spike 1 only.
//!
//! It exists so that upstream modules which mention `tauri::…` can be compiled
//! headless by path, without editing them and without linking GTK or WebKit.
//! It provides only the items those modules actually use:
//!
//! * `AppHandle`: a handle holding managed state and the event bus.
//! * `Manager`: `state`, `try_state`, `manage`, `path`.
//! * `Emitter`: `emit`, `emit_to` — routed to an in-process channel instead of
//!   a webview.
//! * `State<T>`: an owned handle that derefs to `T`.
//! * `WebviewWindow`: a plain struct with a label (no window behind it).
//! * `async_runtime`: `spawn`, `spawn_blocking`, `block_on`, on a tokio runtime
//!   owned by this crate.
//! * `path::BaseDirectory` and `PathResolver` for `app.path().resolve(…)`.
//! * `#[tauri::command]`, a no-op attribute (see `tauri-macros`).
//!
//! Everything here is a lie in the same direction: a headless daemon has no
//! window, so events go to whoever subscribed to the bus. The two places where
//! that changes behaviour are called out in `REPORT.md`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;

pub use tauri_macros::command;

// ── Errors ────────────────────────────────────────────────────────────────────

/// `tauri::Error`. Only ever constructed by the shim itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

// ── Event bus ─────────────────────────────────────────────────────────────────

/// One event, as a webview would have received it: the event name, the target
/// window label (`"island"`, `"settings"`, or `"*"` for `emit`), and the JSON
/// payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub seq: u64,
    pub event: String,
    pub target: String,
    pub payload: serde_json::Value,
}

struct Bus {
    next: AtomicU64,
    subscribers: Mutex<HashMap<u64, std::sync::mpsc::Sender<Event>>>,
    /// Everything emitted so far, so a test can look after the fact.
    log: Mutex<Vec<Event>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| Bus {
        next: AtomicU64::new(0),
        subscribers: Mutex::new(HashMap::new()),
        log: Mutex::new(Vec::new()),
    })
}

/// Subscribe to every event emitted through the shim, from now on.
pub fn subscribe() -> std::sync::mpsc::Receiver<Event> {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = bus().next.fetch_add(1, Ordering::Relaxed);
    bus().subscribers.lock().unwrap().insert(id, tx);
    rx
}

/// Every event emitted so far in this process, oldest first.
pub fn events() -> Vec<Event> {
    bus().log.lock().unwrap().clone()
}

/// Drop the recorded events (a test's own bookkeeping, not a tauri item).
pub fn clear_events() {
    bus().log.lock().unwrap().clear();
}

fn publish(target: &str, event: &str, payload: serde_json::Value) {
    let seq = bus().next.fetch_add(1, Ordering::Relaxed);
    let ev = Event { seq, event: event.to_string(), target: target.to_string(), payload };
    bus().log.lock().unwrap().push(ev.clone());
    let mut subs = bus().subscribers.lock().unwrap();
    subs.retain(|_, tx| tx.send(ev.clone()).is_ok());
}

// ── Emitter / Manager ─────────────────────────────────────────────────────────

/// `tauri::Emitter`, narrowed to what the modules use.
pub trait Emitter {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<()> {
        publish("*", event, to_value(payload));
        Ok(())
    }

    fn emit_to<I: AsTarget, S: Serialize + Clone>(&self, target: I, event: &str, payload: S) -> Result<()> {
        publish(target.target(), event, to_value(payload));
        Ok(())
    }
}

fn to_value<S: Serialize>(payload: S) -> serde_json::Value {
    serde_json::to_value(payload).unwrap_or(serde_json::Value::Null)
}

/// What `emit_to` takes: a window label, `"*"`, or a list of labels.
pub trait AsTarget {
    fn target(&self) -> &str;
}

impl AsTarget for &str {
    fn target(&self) -> &str {
        self
    }
}

impl AsTarget for String {
    fn target(&self) -> &str {
        self
    }
}

impl AsTarget for &String {
    fn target(&self) -> &str {
        self
    }
}

impl AsTarget for crate::WebviewWindow {
    fn target(&self) -> &str {
        self.label()
    }
}

/// `tauri::Manager`, narrowed to what the modules use.
pub trait Manager {
    /// The managed state of type `T`. Panics when it was never `manage`d, as
    /// the real one does.
    fn state<T: Send + Sync + 'static>(&self) -> State<T> {
        self.try_state::<T>().unwrap_or_else(|| {
            panic!("state of type {} was not managed", std::any::type_name::<T>())
        })
    }

    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<T>>;

    /// Registers a value for `state::<T>()`. False when one was already there.
    fn manage<T: Send + Sync + 'static>(&self, value: T) -> bool;

    fn path(&self) -> PathResolver;
}

// ── State ─────────────────────────────────────────────────────────────────────

/// `tauri::State<T>`: a handle that derefs to the managed value. The real one
/// borrows from the app; this one holds an `Arc`, because the daemon's callers
/// take it by value.
pub struct State<T> {
    value: Arc<T>,
}

impl<T> State<T> {
    /// Not a tauri item: the shim needs to build one from an `Arc`.
    pub fn from_arc(value: Arc<T>) -> Self {
        Self { value }
    }
}

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        Self { value: Arc::clone(&self.value) }
    }
}

impl<T> std::ops::Deref for State<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

// ── AppHandle ─────────────────────────────────────────────────────────────────

/// `tauri::AppHandle`. One per process in the daemon; `Clone` is cheap.
#[derive(Clone)]
pub struct AppHandle {
    states: Arc<Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>>,
}

impl Default for AppHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl AppHandle {
    pub fn new() -> Self {
        Self { states: Arc::new(Mutex::new(HashMap::new())) }
    }
}

impl fmt::Debug for AppHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AppHandle")
    }
}

impl Manager for AppHandle {
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<T>> {
        let states = self.states.lock().unwrap();
        let any = states.get(&TypeId::of::<T>())?;
        let arc = any.clone().downcast::<T>().ok()?;
        Some(State::from_arc(arc))
    }

    fn manage<T: Send + Sync + 'static>(&self, value: T) -> bool {
        let mut states = self.states.lock().unwrap();
        if states.contains_key(&TypeId::of::<T>()) {
            return false;
        }
        states.insert(TypeId::of::<T>(), Arc::new(value));
        true
    }

    fn path(&self) -> PathResolver {
        PathResolver
    }
}

impl Emitter for AppHandle {}

// ── WebviewWindow ─────────────────────────────────────────────────────────────

/// `tauri::WebviewWindow`, as a label. Nothing is shown and nothing is drawn.
/// `label()` is what upstream uses it for: a guard on which window may run a
/// command (`agy_approvals.rs`), and the target of `emit_to`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WebviewWindow {
    label: String,
}

impl WebviewWindow {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into() }
    }

    pub fn label(&self) -> &str {
        &self.label
    }
}

impl Emitter for WebviewWindow {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<()> {
        publish(self.label(), event, to_value(payload));
        Ok(())
    }
}

// ── Paths ─────────────────────────────────────────────────────────────────────

pub mod path {
    /// `tauri::path::BaseDirectory`. Only the variants the modules name are
    /// here; `Resource` is the one that matters for the relay binary.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BaseDirectory {
        Resource,
        AppConfig,
        AppData,
        AppLocalData,
        HomeDir,
        TempDir,
    }
}

/// `tauri::path::PathResolver`.
#[derive(Debug, Clone, Copy)]
pub struct PathResolver;

impl PathResolver {
    /// Resolves `path` against `base`. `Resource` is taken as the directory the
    /// running executable lives in: the real app answers with the bundle's
    /// resource dir, which for a distro-installed daemon and for upstream's
    /// AppImage are both next to the binary. Recorded as a behaviour change.
    pub fn resolve(&self, path: impl AsRef<Path>, base: path::BaseDirectory) -> Result<PathBuf> {
        use path::BaseDirectory::*;
        let name = path.as_ref();
        if name.is_absolute() {
            return Ok(name.to_path_buf());
        }
        let dir = match base {
            Resource => std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from(".")),
            AppConfig => xdg("XDG_CONFIG_HOME", ".config"),
            AppData | AppLocalData => xdg("XDG_DATA_HOME", ".local/share"),
            HomeDir => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()),
            TempDir => std::env::temp_dir(),
        };
        Ok(dir.join(name))
    }
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

// ── async_runtime ─────────────────────────────────────────────────────────────

pub mod async_runtime {
    //! `tauri::async_runtime`. The real one is tokio too; this one owns its
    //! runtime so `spawn` works from a context that has none (a test, a
    //! synchronous caller), which is how the daemon will call it.

    use std::future::Future;
    use std::pin::Pin;
    use std::sync::OnceLock;
    use std::task::{Context, Poll};

    fn runtime() -> &'static tokio::runtime::Runtime {
        static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
        RT.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("shim-async")
                .build()
                .expect("shim runtime")
        })
    }

    /// What `spawn_blocking` returns here: a future resolving to the closure's
    /// value or to a join error, like tokio's `JoinHandle`.
    pub struct JoinHandle<T> {
        inner: tokio::task::JoinHandle<T>,
    }

    /// `tauri::async_runtime::JoinError`.
    #[derive(Debug)]
    pub struct JoinError(tokio::task::JoinError);

    impl std::fmt::Display for JoinError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            std::fmt::Display::fmt(&self.0, f)
        }
    }

    impl std::error::Error for JoinError {}

    impl<T> Future for JoinHandle<T> {
        type Output = Result<T, JoinError>;
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            Pin::new(&mut self.inner).poll(cx).map_err(JoinError)
        }
    }

    /// Detaches the task, as `tauri::async_runtime::spawn` does.
    pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        JoinHandle { inner: runtime().spawn(future) }
    }

    pub fn spawn_blocking<F, R>(f: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        JoinHandle { inner: runtime().spawn_blocking(f) }
    }

    pub fn block_on<F: Future>(future: F) -> F::Output {
        runtime().block_on(future)
    }
}
