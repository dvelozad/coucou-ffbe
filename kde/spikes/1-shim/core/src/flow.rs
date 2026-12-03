//! `flow` (Flow dictation), reduced to what `launch.rs` uses.
//!
//! `launch.rs` calls `flow::paste::copy` / `flow::paste::paste` for
//! "copy this reply" and "paste it into the session". `paste.rs` needs
//! `super::os::send_paste` (X11 key injection) and `super::KeyEvent`.
//!
//! So three upstream files are included by path, untouched — `paste.rs`,
//! `os_linux.rs` (x11rb only, no gtk) and `logic.rs` (pure) — and one 12-line
//! enum is copied, because it lives in `flow/mod.rs`, which is the dictation
//! engine itself (the `Flow` struct, stores, cpal, sherpa-onnx).
//!
//! This is the clearest example in the spike of a *small* need with a *large*
//! transitive tail: one clipboard function reaches 700 lines of dictation.

/// COPIED from `flow/mod.rs` lines 42-58: the dictation thread's input. Only
/// `Down`/`Up`/`Other`/`Escape` are used by `os_linux.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Down,
    Up,
    /// Another key while the dictation key is held: a shortcut.
    Other,
    Escape,
    /// The pill's microphone: hands-free straight away.
    HandsFree,
    /// The pill's ✓: paste now.
    Finish,
    /// The pill's ✕.
    Cancel,
    Quit,
}

#[path = "../../../../../windows/src-tauri/src/flow/paste.rs"]
pub mod paste;

/// COPIED: upstream `flow/os_linux.rs` minus its Wayland branch (see os.rs).
#[cfg(target_os = "linux")]
pub mod os;

#[path = "../../../../../windows/src-tauri/src/flow/logic.rs"]
pub mod logic;

/// `display_name` and the app-style table it reads: `os_linux.rs` names the
/// window class it saw in X11's WM_CLASS.
#[path = "../../../../../windows/src-tauri/src/flow/text.rs"]
pub mod text;

#[path = "../../../../../windows/src-tauri/src/flow/store.rs"]
pub mod store;

/// COPIED from `flow/mod.rs` lines 82-93 (it reads the style table above).
/// A program's name as people know it: "outlook" → "Outlook".
pub fn display_name(stem: &str) -> String {
    let id = stem.to_lowercase();
    if let Some(s) = store::default_app_styles().into_iter().find(|s| s.id == id) {
        return s.name;
    }
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
