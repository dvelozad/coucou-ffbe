//! Headless `core`: upstream's modules, included by path, on top of the shim.
//!
//! The module names below are the ones upstream's `lib.rs` declares, because
//! the modules refer to each other as `crate::log`, `crate::platform`,
//! `crate::settings`… Anything that lives in upstream's `lib.rs` and is used by
//! a module (`Shared`, `HUB_LABEL`, `island::WINDOW_LABEL`) is supplied here.
//!
//! Order of business, per the brief: tier A first, then B, then C. Modules not
//! yet reached are commented out so the crate compiles at every step.

#![allow(dead_code)]

use std::sync::Mutex;

// ── Tier A ────────────────────────────────────────────────────────────────────

#[path = "../../../../../windows/src-tauri/src/log.rs"]
pub mod log;

/// Not upstream's file: see `platform/README` in this folder. The plain
/// helpers of `platform/linux.rs` copied out, because the rest of that file is
/// GTK window code.
pub mod platform;

#[path = "../../../../../windows/src-tauri/src/settings.rs"]
pub mod settings;

/// Type-only copy of `shortcuts::Binding`/`Bindings` (upstream's file pulls in
/// tauri-plugin-global-shortcut, which is out of bounds here).
pub mod shortcuts;

#[path = "../../../../../windows/src-tauri/src/secrets.rs"]
pub mod secrets;

#[path = "../../../../../windows/src-tauri/src/config_file.rs"]
pub mod config_file;

#[path = "../../../../../windows/src-tauri/src/hooks.rs"]
pub mod hooks;

#[path = "../../../../../windows/src-tauri/src/agent_hooks.rs"]
pub mod agent_hooks;

#[path = "../../../../../windows/src-tauri/src/agents.rs"]
pub mod agents;

#[path = "../../../../../windows/src-tauri/src/agy_rules.rs"]
pub mod agy_rules;

#[path = "../../../../../windows/src-tauri/src/session_window.rs"]
pub mod session_window;

#[path = "../../../../../windows/src-tauri/src/codex_plan.rs"]
pub mod codex_plan;

#[path = "../../../../../windows/src-tauri/src/files.rs"]
pub mod files;

#[path = "../../../../../windows/src-tauri/src/net.rs"]
pub mod net;

#[path = "../../../../../windows/src-tauri/src/identity.rs"]
pub mod identity;

#[path = "../../../../../windows/src-tauri/src/i18n.rs"]
pub mod i18n;

// Tier A is not self-contained: `settings.rs` names a default model and a chat
// provider from the tier C chat stack, and `agents.rs` names the Antigravity
// hook timeout from tier B. They are pulled in here, so "tier A compiles"
// already exercises part of B and C.

#[path = "../../../../../windows/src-tauri/src/chat.rs"]
pub mod chat;

#[path = "../../../../../windows/src-tauri/src/claude.rs"]
pub mod claude;

/// Tiers B and C pulled in by `chat.rs`/`claude.rs`: they are one module graph,
/// not four independent ones.
#[path = "../../../../../windows/src-tauri/src/claude_code.rs"]
pub mod claude_code;

#[path = "../../../../../windows/src-tauri/src/cli_relay.rs"]
pub mod cli_relay;

#[path = "../../../../../windows/src-tauri/src/openai_compat.rs"]
pub mod openai_compat;

#[path = "../../../../../windows/src-tauri/src/local_chat.rs"]
pub mod local_chat;

/// `mail` (2,392 lines, Outlook and Windows-only) is a dropped module, but
/// `chat.rs` reads two things from it. Only its two pure leaves are included
/// and the one static is supplied: see `mail.rs`.
pub mod mail;

/// `flow` (dictation) is dropped too; `launch.rs` uses its clipboard paste.
/// `flow/paste.rs` is included by path: see `flow.rs`.
pub mod flow;

/// `whatsapp` is dropped; `calcom.rs` calls one pure date function from it.
pub mod whatsapp;

// ── Tier D ────────────────────────────────────────────────────────────────────

/// `phone_link/mod.rs` is included by path: its child modules resolve next to
/// it, in upstream's directory, so the whole folder comes along unedited.
#[path = "../../../../../windows/src-tauri/src/phone_link/mod.rs"]
pub mod phone_link;

/// `integrations::PAUSED`, the "pause all services" switch `codex_plan.rs`
//  reads (tier D, but not optional: codex_plan is tier A).
#[path = "../../../../../windows/src-tauri/src/integrations.rs"]
pub mod integrations;

/// Pollers `integrations.rs` names. Tier D, pulled in by tier A's transitive
/// graph.
#[path = "../../../../../windows/src-tauri/src/github.rs"]
pub mod github;

#[path = "../../../../../windows/src-tauri/src/calcom.rs"]
pub mod calcom;


// ── Tier B ────────────────────────────────────────────────────────────────────

#[path = "../../../../../windows/src-tauri/src/agy_approvals.rs"]
pub mod agy_approvals;

#[path = "../../../../../windows/src-tauri/src/pipe.rs"]
pub mod pipe;

#[path = "../../../../../windows/src-tauri/src/herdr.rs"]
pub mod herdr;

#[path = "../../../../../windows/src-tauri/src/recap.rs"]
pub mod recap;

#[path = "../../../../../windows/src-tauri/src/launch.rs"]
pub mod launch;

/// Not in the brief's tiers but in the survey's "light" list, and the daemon's
/// project register will want it: 162 lines, no dependencies.
#[path = "../../../../../windows/src-tauri/src/lab.rs"]
pub mod lab;

// ── Root items upstream's `lib.rs` provides ───────────────────────────────────

/// Label of the main "Coucou" window (upstream `lib.rs`).
pub const HUB_LABEL: &str = "settings";

/// The app's shared state, as upstream's `lib.rs` defines it minus the UI parts:
/// the settings behind a mutex. Upstream also holds island geometry (`Arc<PollGate>`);
/// nothing in tiers A–C reads it.
pub struct Shared {
    pub settings: Mutex<settings::Settings>,
}

#[cfg(test)]
mod headless;

/// Upstream's `island` module is 1,900 lines of window placement. The only item
/// the non-UI modules take from it is the window label they emit to.
pub mod island {
    /// Label the web island listens on (upstream `island.rs`).
    pub const WINDOW_LABEL: &str = "island";
}
