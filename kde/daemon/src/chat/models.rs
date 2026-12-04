//! The chat's model catalogue (CONTRACT.md, ChatModel).
//!
//! Every provider upstream's chat stack knows, plus the harness entries whose
//! launch command has a print mode, as plain data. Availability is a set of
//! booleans gathered elsewhere: this file never touches the keyring, the
//! network or a process, so the same catalogue is produced by a test and by the
//! daemon. No key value reaches here — only "present".

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Serialize;

use coucou_core::settings::Settings;

use crate::chat::provider::Environment;
use crate::harnesses::Registry;

/// Registry entries run through Claude Code's print mode (`-p`). The brief
/// names exactly these three; no flag is guessed for any other harness.
pub const HARNESSES: [&str; 3] = ["claude", "fcc-claude", "claude-omni"];

/// Cloud providers that answer with an API key (`chat.rs`: claude.rs and
/// openai_compat.rs).
pub const API: [(&str, &str, &str); 4] = [
    ("anthropic", "Anthropic", "anthropic-api-key"),
    ("openai", "OpenAI", "openai-api-key"),
    ("google", "Google AI", "google-api-key"),
    ("openrouter", "OpenRouter", "openrouter-api-key"),
];

/// Providers whose own terminal tool answers through `cli_relay.rs`.
pub const SUBSCRIPTIONS: [&str; 4] = ["openai", "google", "cursor", "copilot"];

/// Model servers (`local_chat.rs`).
pub const LOCAL: [(&str, &str); 3] = [
    ("ollama", "Ollama"),
    ("lmstudio", "LM Studio"),
    ("custom", "OpenAI-compatible server"),
];

/// How reachable a model server was when the list was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalState {
    Reachable,
    Unreachable,
    NotConnected,
}

/// What is there now. Built by the real backend from the keyring (presence
/// only), PATH and a short probe; built by a test from fixed sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Availability {
    /// Key ids of the API providers whose key is present.
    pub keys: BTreeSet<String>,
    /// Subscription provider ids whose CLI is installed.
    pub providers: BTreeSet<String>,
    /// Harness registry ids whose launch command exists.
    pub harnesses: BTreeSet<String>,
    pub local: BTreeMap<String, LocalState>,
}

/// One row of `Models`. The field names are the contract's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatModel {
    pub id: String,
    pub provider: String,
    pub label: String,
    /// api | subscription | local | harness
    pub kind: String,
    pub available: bool,
    /// Empty when available; else "no API key", "not installed", "not connected"
    /// or "server unreachable".
    pub why: String,
    pub current: bool,
}

/// One harness entry, copied out of the read-only registry so this module owns
/// no reference into another package's private types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessTarget {
    pub id: String,
    pub label: String,
    pub launch: Vec<String>,
    pub dir: PathBuf,
}

/// Where one ChatModel id sends a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Anthropic,
    OpenAi(&'static str),
    Subscription(&'static str),
    Local(&'static str),
    Harness(HarnessTarget),
}

fn target(registry: &Registry, id: &str) -> Option<HarnessTarget> {
    let entry = registry.entries.iter().find(|entry| entry.id == id)?;
    Some(HarnessTarget {
        id: entry.id.clone(),
        label: entry.label.clone(),
        launch: entry.launch.clone(),
        dir: entry.dir.clone(),
    })
}

/// The model id and provider name of one harness entry. `claude` is the
/// contract's `claude-code` model; the variants keep their registry ids.
fn harness_names(entry_id: &str) -> (String, String) {
    if entry_id == "claude" {
        ("claude-code:default".to_string(), "claude-code".to_string())
    } else {
        (format!("{entry_id}:default"), entry_id.to_string())
    }
}

/// The route a persisted or chosen model id names, or None when this build does
/// not know it.
pub fn resolve(model: &str, registry: &Registry) -> Option<(String, Route)> {
    if model.is_empty() || model.len() > 128 {
        return None;
    }
    let (provider, variant) = model.split_once(':')?;
    let route = match (provider, variant) {
        ("anthropic", "default") => Route::Anthropic,
        ("openai", "default") => Route::OpenAi("openai"),
        ("google", "default") => Route::OpenAi("google"),
        ("openrouter", "default") => Route::OpenAi("openrouter"),
        ("openai", "subscription") => Route::Subscription("openai"),
        ("google", "subscription") => Route::Subscription("google"),
        ("cursor", "subscription") => Route::Subscription("cursor"),
        ("copilot", "subscription") => Route::Subscription("copilot"),
        ("ollama", "default") => Route::Local("ollama"),
        ("lmstudio", "default") => Route::Local("lmstudio"),
        ("custom", "default") => Route::Local("custom"),
        ("claude-code", "default") => Route::Harness(target(registry, "claude")?),
        ("fcc-claude", "default") => Route::Harness(target(registry, "fcc-claude")?),
        ("claude-omni", "default") => Route::Harness(target(registry, "claude-omni")?),
        _ => return None,
    };
    Some((model.to_string(), route))
}

fn api_key(provider: &str) -> Option<&'static str> {
    API.iter().find(|(id, _, _)| *id == provider).map(|(_, _, key)| *key)
}

fn installed_why(available: bool) -> String {
    if available { String::new() } else { "not installed".to_string() }
}

/// Every model, in a stable order, with at most one marked current.
pub fn catalogue(avail: &Availability, registry: &Registry, current: &str) -> Vec<ChatModel> {
    let mut out = Vec::with_capacity(14);

    for entry_id in HARNESSES {
        let Some(entry) = target(registry, entry_id) else { continue };
        let (id, provider) = harness_names(entry_id);
        let available = avail.harnesses.contains(entry_id);
        out.push(ChatModel {
            id,
            provider,
            label: format!("{} (your plan)", entry.label),
            kind: "harness".into(),
            available,
            why: installed_why(available),
            current: false,
        });
    }

    fn api_row(out: &mut Vec<ChatModel>, avail: &Availability, provider: &str, label: &str) {
        let available = api_key(provider).is_some_and(|key| avail.keys.contains(key));
        out.push(ChatModel {
            id: format!("{provider}:default"),
            provider: provider.to_string(),
            label: format!("{label} (API key)"),
            kind: "api".into(),
            available,
            why: if available { String::new() } else { "no API key".to_string() },
            current: false,
        });
    }

    fn subscription_row(out: &mut Vec<ChatModel>, avail: &Availability, provider: &str, label: &str) {
        let available = avail.providers.contains(provider);
        out.push(ChatModel {
            id: format!("{provider}:subscription"),
            provider: provider.to_string(),
            label: label.to_string(),
            kind: "subscription".into(),
            available,
            why: installed_why(available),
            current: false,
        });
    }

    api_row(&mut out, avail, "anthropic", "Anthropic");
    api_row(&mut out, avail, "openai", "OpenAI");
    subscription_row(&mut out, avail, "openai", "Codex CLI (your plan)");
    api_row(&mut out, avail, "google", "Google AI");
    subscription_row(&mut out, avail, "google", "Antigravity or Gemini CLI (your plan)");
    api_row(&mut out, avail, "openrouter", "OpenRouter");
    subscription_row(&mut out, avail, "cursor", "Cursor CLI (your plan)");
    subscription_row(&mut out, avail, "copilot", "GitHub Copilot CLI (your plan)");

    for (provider, label) in LOCAL {
        let state = avail.local.get(provider).copied().unwrap_or(LocalState::NotConnected);
        let (available, why) = match state {
            LocalState::Reachable => (true, String::new()),
            LocalState::Unreachable => (false, "server unreachable".to_string()),
            LocalState::NotConnected => (false, "not connected".to_string()),
        };
        out.push(ChatModel {
            id: format!("{provider}:default"),
            provider: provider.to_string(),
            label: label.to_string(),
            kind: "local".into(),
            available,
            why,
            current: false,
        });
    }

    // Exactly one current: the chosen model, else the first available one, else
    // the first row, so a UI always has something selected.
    let chosen = out.iter().position(|model| model.id == current);
    let index = chosen.or_else(|| out.iter().position(|model| model.available)).unwrap_or(0);
    if let Some(model) = out.get_mut(index) {
        model.current = true;
    }
    out
}

/// Which model id `Send(model: "")` should use when the user has not chosen one.
///
/// Mirrors upstream's `cli_relay::uses_subscription`: an explicit switch wins, a
/// subscription-only provider needs its CLI, and otherwise the provider is on
/// its subscription when no API key is present. Key presence comes from the
/// injected environment, so a test never reaches the keyring.
pub fn default_model_id(settings: &Settings, env: &dyn Environment) -> String {
    let provider = match settings.chat_provider.trim() {
        "" => "anthropic",
        other => other,
    };
    let subscription = |provider: &str| -> bool {
        if let Some(on) = settings.chat_subscriptions.get(provider) {
            return *on;
        }
        if coucou_core::cli_relay::subscription_only(provider) {
            return env.cli_installed(provider);
        }
        api_key(provider).is_some_and(|key| !env.key_present(key))
    };
    match provider {
        "anthropic" => {
            if subscription("anthropic") {
                "claude-code:default".to_string()
            } else {
                "anthropic:default".to_string()
            }
        }
        "openai" | "google" => {
            if subscription(provider) {
                format!("{provider}:subscription")
            } else {
                format!("{provider}:default")
            }
        }
        "cursor" | "copilot" => format!("{provider}:subscription"),
        "openrouter" => "openrouter:default".to_string(),
        "ollama" | "lmstudio" | "custom" => format!("{provider}:default"),
        _ => "anthropic:default".to_string(),
    }
}
