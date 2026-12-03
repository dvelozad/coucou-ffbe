//! `mail`, reduced to what the rest of the code reads from it.
//!
//! Upstream's `mail/` is 2,392 lines: Outlook (its `outlook.rs` is Windows-only
//! COM), the mail store, PDF splitting and triage. `chat.rs` reads exactly two
//! items: `mail::MAIL_TURN` (a switch) and `mail::plan::INSTRUCTIONS` (the
//! prompt suffix for a mail turn). Both are supplied here; the rest of the tree
//! is not built.
//!
//! `plan` and `triage` are included by path, untouched: `plan.rs` depends on
//! `triage.rs` only and neither touches Outlook.

use std::sync::atomic::AtomicBool;

/// From upstream `mail/mod.rs` line 44, unchanged.
pub static MAIL_TURN: AtomicBool = AtomicBool::new(false);

#[path = "../../../../../windows/src-tauri/src/mail/plan.rs"]
pub mod plan;

#[path = "../../../../../windows/src-tauri/src/mail/triage.rs"]
pub mod triage;
