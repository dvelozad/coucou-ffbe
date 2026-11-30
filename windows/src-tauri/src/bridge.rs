//! The bridge: the real island, shown somewhere else on this machine (a KDE
//! widget's web view), talking to this running app. Off unless Coucou is
//! started with `--bridge`.
//!
//! One generic path, no per-command code: an allowed command is handed to
//! Tauri's own dispatcher as if the island window had invoked it, and the
//! events the app sends the island are queued for the page to collect.
//!
//! What it can do includes answering an agent's permission request, so it is
//! closed by default and locked down: loopback only; a random token, new at
//! every start, in a file only this user can read; the token required in a
//! custom header (a web page elsewhere cannot add one without a CORS approval
//! that is never given); `Host` and `Origin` must be our own, which stops DNS
//! rebinding; and only the commands listed in `ALLOWED` run.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Listener, Manager};

use crate::island::WINDOW_LABEL;

const BRIDGE_ARG: &str = "--bridge";
const TOKEN_HEADER: &str = "x-coucou-token";

/// What the island may do through the bridge: start up and look like itself,
/// show and act on agent sessions, chat, refresh and open its integrations.
/// Left out on purpose: anything that writes a secret or an agent's
/// configuration, quits or updates the app, starts or closes things, moves the
/// app's own windows, or reaches the phone, WhatsApp, dictation or files.
const ALLOWED: &[&str] = &[
    // starting up, looking and sounding like itself
    "boot", "kde_theme", "log_line", "set_system_languages", "list_monitors",
    "custom_sounds", "custom_sound", "shortcuts_status", "open_settings_window",
    // narrowed to what the island itself changes: see `island_settings`
    "save_settings",
    // the island's own tabs: a new session, and a file dropped on it
    "launch_session", "pick_folder", "ingest_file", "drop_into_session",
    // its recap and update cards (installing an update is not among them: it
    // would replace this build with the original's)
    "recap_mark_shown", "recap_set_hide_projects", "recap_reveal_saved",
    "update_shown", "update_later", "update_dismiss", "update_open_page",
    // agents and herdr
    "herdr_panes", "herdr_agents", "herdr_workspaces", "herdr_screen",
    "herdr_focus", "herdr_send", "herdr_keys",
    "approval_ack", "approval_decline", "approval_decision", "approval_answer",
    "hooks_status", "agent_hooks_status", "agy_approvals_status",
    "open_session", "open_in_vscode", "open_file_in_vscode", "open_claude_desktop",
    // chat, with the keys the app already holds (the page never sees them)
    "chat_send", "chat_models", "chat_reset", "claude_ready", "claude_api_models",
    "secret_present", "subscription_status", "codex_plan_usage",
    // integrations
    "refresh_integration", "github_refresh", "open_url", "open_gitlab_url",
    "open_gitea", "open_gitea_url", "open_n8n",
    "spotify_installed", "spotify_refresh", "spotify_control", "spotify_open",
    // read-only views
    "recap_history", "recap_prefs", "update_status", "phone_link_status", "lab_projects",
];

/// A global shortcut pressed while a page is connected (shortcuts.rs). The page
/// hears it as the island's own `shortcut` event, or `open-wardrobe`.
pub const SHORTCUT_EVENT: &str = "bridge-shortcut";

/// The app events passed on to the page.
const EVENTS: &[&str] = &[
    "hook", "approval-expired", "chat-delta", "integration", "github-alerts",
    "spotify", "spotify-artwork", "sounds-changed", "settings-changed", "kde-theme",
    "update-status", "update-offer", "secrets-changed", "recap-check",
];

/// Preferred, so that a service which allows pages by origin (Mission Control,
/// for the party sprites) can name it. If it is taken, any free port serves:
/// the token, not the port, is what protects the bridge.
const PORT: u16 = 47811;

const MAX_BODY: usize = 256 * 1024;
const MAX_QUEUE: usize = 200;
const MAX_CLIENTS: usize = 24;
const POLL_WAIT: Duration = Duration::from_secs(25);
const CALL_WAIT: Duration = Duration::from_secs(30);
/// A chat answer is as long as the model takes.
const CHAT_WAIT: Duration = Duration::from_secs(600);

/// How long after its last request a page still counts as connected: it polls
/// again at once, so this only covers the gap between two polls.
const GRACE: Duration = Duration::from_secs(5);

/// Whether a bridge page is connected, from its event polls.
#[derive(Default)]
pub struct Presence {
    open: usize,
    last: Option<Instant>,
}

impl Presence {
    pub fn began(&mut self, now: Instant) {
        self.open += 1;
        self.last = Some(now);
    }

    pub fn ended(&mut self, now: Instant) {
        self.open = self.open.saturating_sub(1);
        self.last = Some(now);
    }

    pub fn attached(&self, now: Instant) -> bool {
        self.open > 0 || self.last.is_some_and(|t| now.duration_since(t) < GRACE)
    }
}

static PRESENCE: Mutex<Presence> = Mutex::new(Presence { open: 0, last: None });

/// While a bridge page is connected, it is the island on screen: the app's own
/// island is hidden, and what the hidden one says about a card (it is up, or
/// cannot be shown) must not count. Only a page that really shows the card may
/// start the long wait, so if that page is broken the request goes back to the
/// terminal at once, as with Coucou closed.
pub fn widget_attached() -> bool {
    PRESENCE.lock().unwrap().attached(Instant::now())
}

/// What the page may change: the settings the island itself writes (sound,
/// auto-close, outfit, chat model, pills). It saves its whole settings object,
/// so everything else in it is dropped and the app's current values are kept.
fn island_setting(key: &str, value: &Value) -> bool {
    let short = |v: &Value| v.as_str().is_some_and(|s| s.len() <= 120);
    match key {
        "soundEnabled" => value.is_boolean(),
        "soundVolume" => value.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)),
        "autoCloseInterval" => value.as_f64().is_some_and(|v| (5.0..=120.0).contains(&v)),
        "mochiOutfit" | "chatProvider" | "model" | "mainPill" => short(value),
        "chatModels" => value.as_object().is_some_and(|m| m.len() <= 40 && m.values().all(short)),
        "activeIntegrations" => value.as_array().is_some_and(|a| a.len() <= 60 && a.iter().all(short)),
        _ => false,
    }
}

fn island_settings(current: Value, wanted: &Value) -> Value {
    let mut merged = current;
    if let (Some(merged), Some(wanted)) = (merged.as_object_mut(), wanted.as_object()) {
        for (key, value) in wanted {
            // Only settings the app already has: a page adds none.
            if merged.contains_key(key) && island_setting(key, value) {
                merged.insert(key.clone(), value.clone());
            }
        }
    }
    merged
}

/// Whether `command` may be run over the bridge.
pub fn allowed(command: &str) -> bool {
    ALLOWED.contains(&command)
}

pub fn requested(args: &[String]) -> bool {
    args.iter().any(|a| a == BRIDGE_ARG)
}

#[derive(Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// `Host` is our own loopback address and, when a browser sends one, so is
/// `Origin`. A page on another site, or a DNS name rebound to 127.0.0.1, fails.
pub fn from_our_page(request: &Request, port: u16) -> bool {
    let host = format!("127.0.0.1:{port}");
    request.header("host") == Some(host.as_str())
        && request.header("origin").map_or(true, |o| o == format!("http://{host}"))
}

pub fn has_token(request: &Request, token: &str) -> bool {
    let Some(given) = request.header(TOKEN_HEADER) else { return false };
    // Compared in full, so timing tells nothing about a prefix.
    given.len() == token.len()
        && given.bytes().zip(token.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// Only the built page and its own files are served.
pub fn asset_path(path: &str) -> Option<&str> {
    if path == "/" || path == "/index.html" {
        return Some("index.html");
    }
    let rest = path.strip_prefix('/')?;
    let plain = !rest.contains("..") && !rest.contains('\\') && !rest.contains('%');
    (plain && (rest.starts_with("assets/") || rest.starts_with("sounds/"))).then_some(rest)
}

#[derive(Default)]
struct Queue {
    events: Mutex<(u64, VecDeque<(u64, &'static str, Value)>)>,
    arrived: Condvar,
}

impl Queue {
    fn push(&self, name: &'static str, payload: Value) {
        let mut guard = self.events.lock().unwrap();
        guard.0 += 1;
        let seq = guard.0;
        guard.1.push_back((seq, name, payload));
        while guard.1.len() > MAX_QUEUE {
            guard.1.pop_front();
        }
        self.arrived.notify_all();
    }

    /// Events after `since`, waiting for one if there are none yet. `since` of
    /// `None` is a page that just loaded: it starts from now.
    fn after(&self, since: Option<u64>, wait: Duration) -> (u64, Vec<Value>) {
        let mut guard = self.events.lock().unwrap();
        let Some(since) = since else { return (guard.0, Vec::new()) };
        let deadline = Instant::now() + wait;
        while guard.0 <= since {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            guard = self.arrived.wait_timeout(guard, left).unwrap().0;
        }
        let list = guard
            .1
            .iter()
            .filter(|(seq, _, _)| *seq > since)
            .map(|(_, name, payload)| json!({ "event": name, "payload": payload }))
            .collect();
        (guard.0, list)
    }
}

struct State {
    app: AppHandle,
    port: u16,
    token: String,
    queue: Queue,
    clients: AtomicUsize,
}

fn new_token() -> Option<String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 32];
    ring::rand::SystemRandom::new().fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Where a client on this machine finds the port and token.
pub fn info_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(dir).join("coucou-bridge.json"))
}

#[cfg(unix)]
fn write_private(path: &PathBuf, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // Removed first, so the mode below is the one the file really gets.
    let _ = std::fs::remove_file(path);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn write_private(_path: &PathBuf, _text: &str) -> std::io::Result<()> {
    Err(std::io::Error::other("the bridge is not available here"))
}

pub fn start(app: AppHandle) -> Result<(), String> {
    let path = info_path().ok_or("no XDG_RUNTIME_DIR")?;
    let listener = TcpListener::bind(("127.0.0.1", PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = new_token().ok_or("no random numbers")?;
    write_private(&path, &json!({ "port": port, "token": token }).to_string()).map_err(|e| e.to_string())?;

    let state = Arc::new(State { app: app.clone(), port, token, queue: Queue::default(), clients: AtomicUsize::new(0) });
    for &name in EVENTS {
        let state = state.clone();
        app.listen_any(name, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            state.queue.push(name, payload);
        });
    }
    {
        let state = state.clone();
        app.listen_any(SHORTCUT_EVENT, move |event| {
            let action: String = serde_json::from_str(event.payload()).unwrap_or_default();
            if action == "wardrobeToggle" {
                state.queue.push("open-wardrobe", Value::Null);
            } else if !action.is_empty() {
                state.queue.push("shortcut", json!(action));
            }
        });
    }
    // The app's own island steps aside while a page is connected, and comes
    // back when it goes.
    let island = app.clone();
    std::thread::spawn(move || {
        let mut hidden = false;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let attached = widget_attached();
            if attached != hidden {
                hidden = attached;
                let handle = island.clone();
                let _ = island.run_on_main_thread(move || {
                    if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
                        let _ = if attached { window.hide() } else { window.show() };
                    }
                });
                crate::log::line(format!("bridge: page {}", if attached { "connected, own island hidden" } else { "gone, own island back" }));
            }
        }
    });
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let state = state.clone();
            if state.clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
                state.clients.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            std::thread::spawn(move || {
                let _ = serve(&state, stream);
                state.clients.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    crate::log::line(format!("bridge: listening on 127.0.0.1:{port}"));
    Ok(())
}

fn read_request(reader: &mut impl BufRead) -> Option<(Request, Vec<u8>)> {
    let mut line = String::new();
    reader.by_ref().take(8192).read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = Request { method, path: path.into(), query: query.into(), headers: Vec::new() };
    let mut length = 0usize;
    for _ in 0..64 {
        let mut header = String::new();
        reader.by_ref().take(8192).read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            if length > MAX_BODY {
                return None;
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).ok()?;
            return Some((request, body));
        }
        let (name, value) = header.split_once(':')?;
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if name == "content-length" {
            length = value.parse().ok()?;
        }
        request.headers.push((name, value));
    }
    None
}

fn respond(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn respond_json(stream: &mut TcpStream, status: &str, value: Value) -> std::io::Result<()> {
    respond(stream, status, "application/json", value.to_string().as_bytes())
}

fn serve(state: &State, mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let Some((request, body)) = read_request(&mut BufReader::new(stream.try_clone()?)) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"bad request");
    };
    if !from_our_page(&request, state.port) {
        return respond(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/bridge.js") => respond(&mut stream, "200 OK", "text/javascript", include_str!("bridge.js").as_bytes()),
        ("POST", "/invoke") if has_token(&request, &state.token) => {
            let call: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let command = call.get("cmd").and_then(Value::as_str).unwrap_or_default();
            if !allowed(command) {
                return respond_json(&mut stream, "200 OK", json!({ "ok": true, "data": null, "refused": true }));
            }
            let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
            let answer = match dispatch(&state.app, command, args) {
                Ok(data) => json!({ "ok": true, "data": data }),
                Err(error) => json!({ "ok": false, "error": error }),
            };
            respond_json(&mut stream, "200 OK", answer)
        }
        ("GET", "/events") if has_token(&request, &state.token) => {
            let since = request.query.strip_prefix("since=").and_then(|s| s.parse().ok());
            PRESENCE.lock().unwrap().began(Instant::now());
            let (seq, events) = state.queue.after(since, POLL_WAIT);
            PRESENCE.lock().unwrap().ended(Instant::now());
            respond_json(&mut stream, "200 OK", json!({ "seq": seq, "events": events }))
        }
        ("POST", "/invoke") | ("GET", "/events") => respond(&mut stream, "401 Unauthorized", "text/plain", b"no token"),
        ("GET", path) => {
            let asset = asset_path(path).and_then(|p| state.app.asset_resolver().get(p.to_string()));
            match asset {
                Some(asset) if asset.mime_type.starts_with("text/html") => {
                    // The bridge must exist before the page's own module runs.
                    let html = String::from_utf8_lossy(&asset.bytes).replacen("<head>", "<head><script src=\"/bridge.js\"></script>", 1);
                    respond(&mut stream, "200 OK", &asset.mime_type, html.as_bytes())
                }
                Some(asset) => respond(&mut stream, "200 OK", &asset.mime_type, &asset.bytes),
                None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
            }
        }
        _ => respond(&mut stream, "405 Method Not Allowed", "text/plain", b"no"),
    }
}

/// Runs one command through Tauri's own dispatcher, as the island window.
fn dispatch(app: &AppHandle, command: &str, args: Value) -> Result<Value, Value> {
    // These two are ignored from the app's own island while a page is
    // connected (lib.rs), so the page's go straight to the waiting request.
    if let "approval_ack" | "approval_decline" = command {
        let id = args.get("requestId").and_then(Value::as_str).ok_or_else(|| json!("no requestId"))?;
        if command == "approval_ack" {
            crate::pipe::acknowledge(app, id);
        } else {
            crate::recap::forget_request(app, id);
            crate::pipe::decline(app, id);
        }
        return Ok(Value::Null);
    }
    let args = if command == "save_settings" {
        let shared = app.state::<crate::Shared>();
        let current = serde_json::to_value(shared.settings.lock().unwrap().clone()).map_err(|e| json!(e.to_string()))?;
        json!({ "settings": island_settings(current, args.get("settings").unwrap_or(&Value::Null)) })
    } else {
        args
    };
    let window = app.get_webview_window(WINDOW_LABEL).ok_or_else(|| json!("no island window"))?;
    let local = if cfg!(windows) { "http://tauri.localhost/" } else { "tauri://localhost/" };
    let request = InvokeRequest {
        cmd: command.to_string(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: local.parse().map_err(|_| json!("bad url"))?,
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: app.invoke_key().to_string(),
    };
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    window.on_message(
        request,
        Box::new(move |_webview, _command, response, _callback, _error| {
            let _ = send.try_send(response);
        }),
    );
    let wait = if matches!(command, "chat_send" | "pick_folder") { CHAT_WAIT } else { CALL_WAIT };
    match receive.recv_timeout(wait) {
        Ok(InvokeResponse::Ok(body)) => body.deserialize::<Value>().map_err(|e| json!(e.to_string())),
        Ok(InvokeResponse::Err(error)) => Err(error.0),
        Err(_) => Err(json!("the command did not answer")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(headers: &[(&str, &str)]) -> Request {
        Request { headers: headers.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn only_our_own_loopback_page_is_listened_to() {
        let ok = request(&[("host", "127.0.0.1:5000"), ("origin", "http://127.0.0.1:5000")]);
        assert!(from_our_page(&ok, 5000));
        assert!(from_our_page(&request(&[("host", "127.0.0.1:5000")]), 5000));
        assert!(!from_our_page(&request(&[("host", "evil.example:5000")]), 5000), "rebinding");
        assert!(!from_our_page(&request(&[("host", "127.0.0.1:5000"), ("origin", "https://evil.example")]), 5000));
        assert!(!from_our_page(&request(&[("host", "127.0.0.1:5000"), ("origin", "null")]), 5000));
        assert!(!from_our_page(&request(&[]), 5000));
    }

    #[test]
    fn the_token_must_match_exactly() {
        assert!(has_token(&request(&[("x-coucou-token", "abc")]), "abc"));
        for wrong in ["abd", "ab", "abcd", ""] {
            assert!(!has_token(&request(&[("x-coucou-token", wrong)]), "abc"), "{wrong}");
        }
        assert!(!has_token(&request(&[]), "abc"));
        assert_eq!(new_token().unwrap().len(), 64);
        assert_ne!(new_token(), new_token());
    }

    #[test]
    fn only_listed_commands_run() {
        for command in ["approval_decision", "herdr_panes", "chat_send", "open_settings_window"] {
            assert!(allowed(command), "{command}");
        }
        for command in [
            "secret_set", "secret_clear", "hooks_apply", "agent_hooks_apply", "status_line_apply",
            "quit_app", "update_install", "herdr_close", "herdr_start",
            "lab_projects_set", "whatsapp_send", "phone_link_set_enabled",
            "flow_paste_again", "set_island_rect", "focus_window", "plugin:shell|execute", "",
        ] {
            assert!(!allowed(command), "{command}");
        }
    }

    #[test]
    fn a_page_can_change_the_islands_settings_and_nothing_else() {
        let current = json!({ "soundEnabled": true, "soundVolume": 0.12, "mochiOutfit": "auto",
            "autoCloseInterval": 15.0, "autostart": false, "screen": "primary", "phoneRelayUrl": "" });
        let wanted = json!({ "soundEnabled": false, "soundVolume": 0.5, "mochiOutfit": "witchHat",
            "autoCloseInterval": 30, "autostart": true, "screen": "other", "phoneRelayUrl": "https://x.example",
            "extra": 1 });
        assert_eq!(island_settings(current.clone(), &wanted),
            json!({ "soundEnabled": false, "soundVolume": 0.5, "mochiOutfit": "witchHat",
                "autoCloseInterval": 30, "autostart": false, "screen": "primary", "phoneRelayUrl": "" }));
        for junk in [json!({ "soundEnabled": "no", "soundVolume": 9.0, "autoCloseInterval": 0, "mochiOutfit": 5 }),
            Value::Null, json!([1])] {
            assert_eq!(island_settings(current.clone(), &junk), current, "{junk}");
        }
    }

    #[test]
    fn only_the_built_page_is_served() {
        assert_eq!(asset_path("/"), Some("index.html"));
        assert_eq!(asset_path("/assets/island.js"), Some("assets/island.js"));
        for path in ["/settings.html", "/assets/../x", "/assets/%2e%2e/x", "/etc/passwd", "assets/x", "/assets\\x"] {
            assert_eq!(asset_path(path), None, "{path}");
        }
    }

    #[test]
    fn a_page_starts_from_now_and_then_gets_what_follows() {
        let queue = Queue::default();
        queue.push("hook", json!(1));
        let (seq, old) = queue.after(None, Duration::ZERO);
        assert!(old.is_empty(), "nothing from before the page loaded");
        queue.push("approval-expired", json!("a"));
        let (next, new) = queue.after(Some(seq), Duration::ZERO);
        assert_eq!(new, vec![json!({ "event": "approval-expired", "payload": "a" })]);
        assert!(queue.after(Some(next), Duration::from_millis(5)).1.is_empty());
    }

    #[test]
    fn a_page_counts_as_connected_only_while_it_polls() {
        let start = Instant::now();
        let mut presence = Presence::default();
        assert!(!presence.attached(start), "nothing has connected");
        presence.began(start);
        assert!(presence.attached(start + Duration::from_secs(24)), "a long poll is open");
        presence.ended(start + Duration::from_secs(25));
        assert!(presence.attached(start + Duration::from_secs(27)), "between two polls");
        assert!(!presence.attached(start + Duration::from_secs(31)), "it stopped polling");
        presence.ended(start + Duration::from_secs(40));
    }

    #[test]
    fn requests_are_read_with_a_bounded_body() {
        let raw = "POST /invoke?x=1 HTTP/1.1\r\nHost: h\r\nContent-Length: 2\r\n\r\n{}";
        let (request, body) = read_request(&mut BufReader::new(raw.as_bytes())).unwrap();
        assert_eq!((request.method.as_str(), request.path.as_str(), request.query.as_str(), body), ("POST", "/invoke", "x=1", b"{}".to_vec()));
        let huge = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read_request(&mut BufReader::new(huge.as_bytes())).is_none());
    }
}
