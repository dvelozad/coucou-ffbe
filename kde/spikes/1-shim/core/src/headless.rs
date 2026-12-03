//! End-to-end checks of the shim, run as part of `cargo test`.
//!
//! These are the spike's own tests (not upstream's): they show that the parts a
//! headless daemon depends on actually work through the shim, not merely that
//! they compile.
//!
//! Both tests need a throwaway home: the harness runs them with `HOME`,
//! `XDG_*` pointed at a temporary directory and `$XDG_RUNTIME_DIR` mode 700.

use std::io::{Read, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Event, Manager, WebviewWindow};

use crate::{pipe, settings, Shared};

fn app() -> AppHandle {
    let app = AppHandle::new();
    app.manage(Shared { settings: Mutex::new(settings::Settings::default()) });
    app.manage(pipe::Pending(Default::default()));
    app
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if ready() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for {what}");
}

/// `pipe::start` (upstream, untouched) binds `$XDG_RUNTIME_DIR/coucou.sock`,
/// accepts a relay connection and emits the event to the island. Here the
/// island is the shim's event bus.
#[test]
fn a_hook_event_crosses_the_socket_and_reaches_the_bus() {
    let socket = crate::platform::relay_socket_path().expect(
        "XDG_RUNTIME_DIR must be a private directory: run the tests with the throwaway home",
    );
    let events = tauri::subscribe();
    pipe::start(app());

    wait_for("the relay socket", || socket.exists());
    let mut client = std::os::unix::net::UnixStream::connect(&socket).expect("connect");
    let line = r#"{"hook_event_name":"UserPromptSubmit","session_id":"spike-1","cwd":"/work","prompt":"hello"}"#;
    client.write_all(line.as_bytes()).unwrap();
    client.write_all(b"\n").unwrap();
    let _ = client.set_read_timeout(Some(Duration::from_secs(2)));

    let got: Event = wait_for_event(&events, "hook");
    assert_eq!(got.target, "island", "a web island is what upstream emits to");
    assert_eq!(got.payload["hook_event_name"], "UserPromptSubmit");
    assert_eq!(got.payload["session_id"], "spike-1");
    // The relay closes the connection after an event that needs no answer.
    let mut sink = [0u8; 8];
    let _ = client.read(&mut sink);
    let _ = std::fs::remove_file(&socket);
}

fn wait_for_event(rx: &std::sync::mpsc::Receiver<Event>, name: &str) -> Event {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) {
            if ev.event == name {
                return ev;
            }
        }
    }
    panic!("no `{name}` event reached the bus");
}

/// A `#[tauri::command]`, with its `WebviewWindow` guard, is an ordinary
/// function here: calling it with the wrong label is refused exactly as
/// upstream intends, and with the right label it saves and emits.
#[test]
fn a_commands_window_guard_still_bites_through_the_shim() {
    let app = app();
    let island = WebviewWindow::new(crate::island::WINDOW_LABEL);
    let hub = WebviewWindow::new(crate::HUB_LABEL);
    let events = tauri::subscribe();

    let refused = crate::agy_approvals::agy_approvals_set_enabled(
        app.clone(),
        island,
        app.state::<Shared>(),
        true,
    );
    assert!(refused.is_err(), "only the Coucou window may change this");

    let ok = crate::agy_approvals::agy_approvals_set_enabled(
        app.clone(),
        hub,
        app.state::<Shared>(),
        true,
    )
    .expect("the hub window may");
    assert!(ok.enabled);
    let ev = wait_for_event(&events, "settings-changed");
    assert_eq!(ev.payload["agyApprovalsEnabled"], true);
}
