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

/// The model part of a `<provider>:<model>` id: letters, digits and the
/// punctuation model ids actually use (`llama3.2:latest`, `openai/gpt-4o`,
/// `claude-3-5-sonnet@20240620`, `us.anthropic.claude[...]`). At most this many
/// characters.
pub const MAX_MODEL: usize = 100;
/// A picker, not a catalogue: a model server can list hundreds and 40 is more
/// than anyone scrolls in a chat header.
pub const MAX_MODELS_OF: usize = 40;

/// The provider prefixes `ModelsOf` accepts: the `provider` field of a ChatModel
/// row. `openai` and `google` each own two rows (API and subscription); their
/// models are listed together, with `:subscription` naming the CLI's own choice.
pub const PROVIDERS: [&str; 12] = [
    "claude-code",
    "fcc-claude",
    "claude-omni",
    "anthropic",
    "openai",
    "google",
    "openrouter",
    "cursor",
    "copilot",
    "ollama",
    "lmstudio",
    "custom",
];

/// Whether `provider` is one this build knows, so a caller's string never
/// becomes a lookup elsewhere.
pub fn known_provider(provider: &str) -> bool {
    PROVIDERS.contains(&provider)
}

/// A model part as the contract allows it: 1–100 characters, no control, no
/// whitespace, no quotes or slashes into a path.
pub fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.chars().count() <= MAX_MODEL
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-' | '[' | ']'))
}

/// The model part of an id, or None when the id is not `<provider>:<model>`.
pub fn model_part(id: &str) -> Option<&str> {
    id.split_once(':').map(|(_, model)| model)
}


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
    /// The models each reachable server listed, from the same probe.
    pub local_models: BTreeMap<String, Vec<String>>,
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
/// not know it. `<provider>:<model>`: the provider decides the route, the model
/// part is passed on (a harness takes it as `--model`, an API as its model).
/// `default` (and `subscription`) mean "the provider's own choice".
pub fn resolve(model: &str, registry: &Registry) -> Option<(String, Route)> {
    if model.is_empty() || model.len() > 128 {
        return None;
    }
    let (provider, variant) = model.split_once(':')?;
    if !valid_model(variant) {
        return None;
    }
    let subscription = variant == "subscription";
    let route = match provider {
        "anthropic" => Route::Anthropic,
        "openai" if subscription => Route::Subscription("openai"),
        "openai" => Route::OpenAi("openai"),
        "google" if subscription => Route::Subscription("google"),
        "google" => Route::OpenAi("google"),
        "openrouter" => Route::OpenAi("openrouter"),
        "cursor" if subscription => Route::Subscription("cursor"),
        "copilot" if subscription => Route::Subscription("copilot"),
        "ollama" => Route::Local("ollama"),
        "lmstudio" => Route::Local("lmstudio"),
        "custom" => Route::Local("custom"),
        "claude-code" => Route::Harness(target(registry, "claude")?),
        "fcc-claude" => Route::Harness(target(registry, "fcc-claude")?),
        "claude-omni" => Route::Harness(target(registry, "claude-omni")?),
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
    //
    // A chosen id no row lists (a model typed by hand, or one a server stopped
    // listing) still has to be the current one: marking a different row would
    // tell the UI it is running a model it is not. It is added with its
    // provider's own availability.
    if !out.iter().any(|model| model.id == current) {
        if let Some((_, route)) = resolve(current, registry) {
            let provider = current.split_once(':').map(|(provider, _)| provider).unwrap_or_default();
            let (kind, available, why) = match out.iter().find(|model| model.provider == provider) {
                Some(row) => (row.kind.clone(), row.available, row.why.clone()),
                None => (route_kind(&route).to_string(), false, "not installed".to_string()),
            };
            out.push(ChatModel {
                id: current.to_string(),
                provider: provider.to_string(),
                label: current.to_string(),
                kind,
                available,
                why,
                current: false,
            });
        }
    }
    let chosen = out.iter().position(|model| model.id == current);
    let index = chosen.or_else(|| out.iter().position(|model| model.available)).unwrap_or(0);
    if let Some(model) = out.get_mut(index) {
        model.current = true;
    }
    out
}

/// The contract's `kind` for a route, for a row that no provider table made.
fn route_kind(route: &Route) -> &'static str {
    match route {
        Route::Anthropic | Route::OpenAi(_) => "api",
        Route::Subscription(_) => "subscription",
        Route::Local(_) => "local",
        Route::Harness(_) => "harness",
    }
}

/// One row of `ModelsOf`: a model a provider can run, as the contract names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelRow {
    /// `<provider>:<model>` — the same shape `Models`, `Send` and `SetModel` use.
    pub id: String,
    pub label: String,
    pub current: bool,
}

/// What one provider can run, from what is knowable without a request nobody
/// makes otherwise (see `kde/work/chatx.REPORT.md`):
///
/// * a harness: its own default and the aliases Claude Code takes (`opus`,
///   `sonnet`, `haiku`);
/// * Anthropic: the default and the ids the Claude Code relay's picker lists,
///   which the API accepts unchanged;
/// * OpenAI and Google: the API default and the subscription's own choice (the
///   CLI picks its model); OpenRouter: its default;
/// * Cursor and Copilot: their CLI's own choice only;
/// * a model server: the default and the models its last probe listed.
///
/// A provider with nothing knowable still gets its default. The registry decides
/// whether a harness exists: an absent one lists nothing and the caller answers
/// `NotFound`.
pub fn models_of(
    availability: &Availability,
    registry: &Registry,
    settings: &Settings,
    current: &str,
    provider: &str,
) -> Vec<ModelRow> {
    let mut rows = Rows { provider, current, rows: Vec::with_capacity(4) };
    if let Some(entry) = harness_entry(provider) {
        if target(registry, entry).is_none() {
            return Vec::new();
        }
        rows.add("default", "Default (the harness's own)");
        for (alias, label) in [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")] {
            rows.add(alias, label);
        }
        return rows.rows;
    }
    match provider {
        "anthropic" => {
            rows.add("default", default_label(settings, "anthropic"));
            for model in coucou_core::claude_code::models() {
                rows.add(&model.id, model.label);
            }
        }
        "openai" | "google" => {
            rows.add("default", default_label(settings, provider));
            rows.add("subscription", cli_label(provider));
        }
        "openrouter" => rows.add("default", default_label(settings, "openrouter")),
        "cursor" | "copilot" => rows.add("subscription", cli_label(provider)),
        "ollama" | "lmstudio" | "custom" => {
            rows.add("default", default_label(settings, provider));
            for model in availability.local_models.get(provider).map(Vec::as_slice).unwrap_or_default() {
                rows.add(model, model.clone());
            }
        }
        _ => {}
    }
    rows.rows
}

/// The registry entry a harness provider prefix names, if it is a harness.
fn harness_entry(provider: &str) -> Option<&'static str> {
    match provider {
        "claude-code" => Some("claude"),
        "fcc-claude" => Some("fcc-claude"),
        "claude-omni" => Some("claude-omni"),
        _ => None,
    }
}

/// "Default", with the model it means when this build knows it.
fn default_label(settings: &Settings, provider: &str) -> String {
    let model = coucou_core::chat::model_for(settings, provider);
    if model.is_empty() { "Default".to_string() } else { format!("Default ({model})") }
}

/// The label upstream uses for "the model chosen in the tool".
fn cli_label(provider: &str) -> String {
    coucou_core::cli_relay::models(provider)
        .into_iter()
        .next()
        .map(|model| model.label)
        .unwrap_or_else(|| "Default".to_string())
}

/// The rows of one provider, each id built once and no duplicates.
struct Rows<'a> {
    provider: &'a str,
    current: &'a str,
    rows: Vec<ModelRow>,
}

impl Rows<'_> {
    fn add(&mut self, part: &str, label: impl Into<String>) {
        let id = format!("{}:{}", self.provider, part);
        if self.rows.iter().any(|row| row.id == id) {
            return;
        }
        let current = id == self.current;
        // A server with more models than the cap must still show the one in
        // use, or the list would say nothing is selected.
        if !current && self.rows.len() >= MAX_MODELS_OF {
            return;
        }
        self.rows.push(ModelRow { id, label: label.into(), current });
    }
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
