//! The seam to upstream's chat stack: one trait for building the model list and
//! running a turn, a real implementation over `coucou-core`, and the fixed
//! doubles the tests use.
//!
//! Routing is here, not in the D-Bus adapter: `Send` resolves a ChatModel id to
//! a [`Route`] once, and the provider modules (`claude.rs`, `openai_compat.rs`,
//! `cli_relay.rs`, `local_chat.rs`, or the harness print mode) do the talking.
//! Nothing in this file writes the user's settings; upstream's settings are
//! read through [`Environment`] and its keyring is only ever asked "present".

use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::time::Duration;

use coucou_core::settings::Settings;

use crate::chat::models::{self, Availability, ChatModel, LocalState, Route};
use crate::chat::{attach, harness};
use crate::harnesses::Registry;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the daemon may know about the user's setup without reading a secret.
pub trait Environment: Send + Sync {
    fn settings(&self) -> Settings;
    /// Whether the keyring holds `key`; the value is never read.
    fn key_present(&self, key: &str) -> bool;
    /// Whether a subscription provider's own terminal tool is installed.
    fn cli_installed(&self, provider: &str) -> bool;
    /// Whether a harness entry's launch command exists.
    fn harness_installed(&self, launch: &[String]) -> bool;
}

pub struct RealEnvironment;

impl Environment for RealEnvironment {
    fn settings(&self) -> Settings {
        coucou_core::settings::load()
    }

    fn key_present(&self, key: &str) -> bool {
        coucou_core::secrets::present(key)
    }

    fn cli_installed(&self, provider: &str) -> bool {
        coucou_core::cli_relay::installed(provider).is_some()
    }

    fn harness_installed(&self, launch: &[String]) -> bool {
        launch
            .first()
            .is_some_and(|binary| !coucou_core::platform::cli_candidates(binary).is_empty())
    }
}

/// One turn handed to a backend.
pub struct Outgoing<'a> {
    pub chat: &'a coucou_core::chat::Chat,
    pub settings: &'a Settings,
    pub route: &'a Route,
    /// The user's text, without attachment lines: each backend adds what its
    /// provider takes.
    pub text: &'a str,
    pub attachments: &'a [attach::Attachment],
    /// Upstream's rule: context rides along on the first turn only.
    pub first: bool,
    /// The underlying model name (claude-opus-5, gpt-4o, "" for a CLI's own).
    pub model: &'a str,
    pub workdir: &'a Path,
    /// Incremental text, in order. A provider that cannot stream calls it once
    /// with the whole answer.
    pub on_delta: Box<dyn FnMut(String) + Send + 'a>,
}

pub trait Backend: Send + Sync {
    fn models<'a>(
        &'a self,
        env: &'a dyn Environment,
        settings: &'a Settings,
        registry: &'a Registry,
        current: &'a str,
    ) -> BoxFuture<'a, Vec<ChatModel>>;

    fn send<'a>(&'a self, outgoing: Outgoing<'a>) -> BoxFuture<'a, Result<String, String>>;
}

/// The availability of everything the catalogue lists, from the injected
/// environment plus a probe of the model servers.
pub fn availability(
    env: &dyn Environment,
    registry: &Registry,
    local: BTreeMap<String, LocalState>,
) -> Availability {
    let mut availability = Availability { local, ..Availability::default() };
    for (_, _, key) in models::API {
        if env.key_present(key) {
            availability.keys.insert(key.to_string());
        }
    }
    for provider in models::SUBSCRIPTIONS {
        if env.cli_installed(provider) {
            availability.providers.insert(provider.to_string());
        }
    }
    for id in models::HARNESSES {
        if let Some(entry) = registry.entries.iter().find(|entry| entry.id == id) {
            if env.harness_installed(&entry.launch) {
                availability.harnesses.insert(id.to_string());
            }
        }
    }
    availability
}

pub struct Real;

impl Backend for Real {
    fn models<'a>(
        &'a self,
        env: &'a dyn Environment,
        settings: &'a Settings,
        registry: &'a Registry,
        current: &'a str,
    ) -> BoxFuture<'a, Vec<ChatModel>> {
        Box::pin(async move {
            let local = probe_local(settings).await;
            models::catalogue(&availability(env, registry, local), registry, current)
        })
    }

    fn send<'a>(&'a self, outgoing: Outgoing<'a>) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(run(outgoing))
    }
}

/// A model server is reachable when its own `/v1/models` answers. Two seconds
/// is enough for a server on this machine or the local network, and a server
/// that is down must not make `Models` wait for three timeouts in a row.
async fn probe_local(settings: &Settings) -> BTreeMap<String, LocalState> {
    let (ollama, lmstudio, custom) = tokio::join!(
        probe_server("ollama", settings.ollama_url.clone(), true),
        probe_server("lmstudio", settings.lmstudio_url.clone(), true),
        probe_server("custom", settings.custom_url.clone(), false),
    );
    BTreeMap::from([
        ("ollama".to_string(), ollama),
        ("lmstudio".to_string(), lmstudio),
        ("custom".to_string(), custom),
    ])
}

async fn probe_server(id: &'static str, typed: String, default_address: bool) -> LocalState {
    if typed.trim().is_empty() && !default_address {
        return LocalState::NotConnected;
    }
    match tokio::time::timeout(
        Duration::from_secs(2),
        coucou_core::local_chat::connect(id, &typed),
    )
    .await
    {
        Ok(Ok(_)) => LocalState::Reachable,
        _ => LocalState::Unreachable,
    }
}

async fn run(outgoing: Outgoing<'_>) -> Result<String, String> {
    let Outgoing { chat, settings, route, text, attachments, first, model, workdir, mut on_delta } = outgoing;
    match route {
        Route::Anthropic => {
            let (query, context) = attach::for_upstream(first, text, attachments);
            let reply = coucou_core::claude::send(chat, model, query, context).await?;
            on_delta(reply.text.clone());
            Ok(reply.text)
        }
        Route::OpenAi(provider) => {
            let provider = coucou_core::openai_compat::provider(provider)
                .ok_or_else(|| "unknown provider".to_string())?;
            let (query, context) = attach::for_upstream(first, text, attachments);
            let reply = coucou_core::openai_compat::send(chat, provider, model, query, context).await?;
            on_delta(reply.text.clone());
            Ok(reply.text)
        }
        Route::Subscription(provider) => {
            let (query, context) = attach::for_upstream(first, text, attachments);
            let reply = coucou_core::cli_relay::send(chat, provider, model, query, context).await?;
            on_delta(reply.text.clone());
            Ok(reply.text)
        }
        Route::Local(provider) => {
            let server = coucou_core::local_chat::server(settings, provider)
                .ok_or_else(|| "unknown local provider".to_string())?;
            let (query, context) = attach::for_upstream(first, text, attachments);
            // local_chat hands back the text visible so far, not a chunk. The
            // UI appends Delta text, so only the new suffix is sent; when the
            // filter retracts an open <think block we cannot retract on the
            // wire, and Done's text is the corrected answer.
            let mut last = String::new();
            let mut sink = on_delta;
            let reply = coucou_core::local_chat::send_with(
                chat,
                &server,
                model,
                query,
                context,
                move |visible| {
                    if let Some(suffix) = visible.strip_prefix(last.as_str()) {
                        if !suffix.is_empty() {
                            sink(suffix.to_string());
                            last = visible;
                        }
                    } else {
                        last = visible;
                    }
                },
            )
            .await?;
            Ok(reply.text)
        }
        Route::Harness(target) => {
            harness::run(target, chat, text, attachments, model, workdir, &mut *on_delta).await
        }
    }
}

// ── Doubles for the tests ─────────────────────────────────────────────────────

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct Fixed {
    pub settings: Settings,
    pub keys: BTreeSet<String>,
    pub providers: BTreeSet<String>,
    pub harnesses: BTreeSet<String>,
}

#[cfg(test)]
impl Environment for Fixed {
    fn settings(&self) -> Settings {
        self.settings.clone()
    }

    fn key_present(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    fn cli_installed(&self, provider: &str) -> bool {
        self.providers.contains(provider)
    }

    fn harness_installed(&self, launch: &[String]) -> bool {
        launch.first().is_some_and(|binary| self.harnesses.contains(binary))
    }
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub enum Reply {
    /// Incremental chunks, in order.
    Chunks(Vec<String>),
    /// An answer that arrives whole.
    Whole(String),
    Error(String),
    /// One chunk, then nothing until the turn is cancelled.
    Hang,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub text: String,
    pub first: bool,
    pub model: String,
}

#[cfg(test)]
pub struct Fake {
    pub reply: Reply,
    pub availability: Availability,
    pub seen: std::sync::Mutex<Vec<Seen>>,
}

#[cfg(test)]
impl Default for Fake {
    fn default() -> Self {
        Fake { reply: Reply::Whole(String::new()), availability: Availability::default(), seen: std::sync::Mutex::new(Vec::new()) }
    }
}

#[cfg(test)]
impl Fake {
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

#[cfg(test)]
impl Backend for Fake {
    fn models<'a>(
        &'a self,
        _env: &'a dyn Environment,
        _settings: &'a Settings,
        registry: &'a Registry,
        current: &'a str,
    ) -> BoxFuture<'a, Vec<ChatModel>> {
        Box::pin(async move { models::catalogue(&self.availability, registry, current) })
    }

    fn send<'a>(&'a self, outgoing: Outgoing<'a>) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let Outgoing { text, first, model, mut on_delta, .. } = outgoing;
            self.seen
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(Seen { text: text.to_string(), first, model: model.to_string() });
            match &self.reply {
                Reply::Whole(answer) => {
                    on_delta(answer.clone());
                    Ok(answer.clone())
                }
                Reply::Error(error) => Err(error.clone()),
                Reply::Chunks(chunks) => {
                    let mut answer = String::new();
                    for chunk in chunks {
                        tokio::task::yield_now().await;
                        on_delta(chunk.clone());
                        answer.push_str(chunk);
                    }
                    Ok(answer)
                }
                Reply::Hang => {
                    on_delta("partial".to_string());
                    std::future::pending::<()>().await;
                    unreachable!()
                }
            }
        })
    }
}
