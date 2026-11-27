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

/// Stage 1: what the island needs to start, to show herdr, and to answer a
/// permission card. Everything else is refused.
const ALLOWED: &[&str] = &[
    "boot", "kde_theme", "log_line",
    "herdr_panes", "herdr_agents", "herdr_workspaces", "herdr_screen",
    "herdr_focus", "herdr_send", "herdr_keys",
    "approval_ack", "approval_decline", "approval_decision", "approval_answer",
];

/// The app events passed on to the page.
const EVENTS: &[&str] = &["hook", "approval-expired"];

const MAX_BODY: usize = 256 * 1024;
const MAX_QUEUE: usize = 200;
const MAX_CLIENTS: usize = 24;
const POLL_WAIT: Duration = Duration::from_secs(25);
const CALL_WAIT: Duration = Duration::from_secs(30);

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
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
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
            let (seq, events) = state.queue.after(since, POLL_WAIT);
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
    match receive.recv_timeout(CALL_WAIT) {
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
        assert!(allowed("approval_decision") && allowed("herdr_panes"));
        for command in ["herdr_close", "herdr_start", "chat_send", "save_settings", "install_hooks", "open_url", "plugin:shell|execute", ""] {
            assert!(!allowed(command), "{command}");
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
    fn requests_are_read_with_a_bounded_body() {
        let raw = "POST /invoke?x=1 HTTP/1.1\r\nHost: h\r\nContent-Length: 2\r\n\r\n{}";
        let (request, body) = read_request(&mut BufReader::new(raw.as_bytes())).unwrap();
        assert_eq!((request.method.as_str(), request.path.as_str(), request.query.as_str(), body), ("POST", "/invoke", "x=1", b"{}".to_vec()));
        let huge = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read_request(&mut BufReader::new(huge.as_bytes())).is_none());
    }
}
