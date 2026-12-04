//! Chat: `org.coucou.Chat1` (CONTRACT.md 1.1, ChatModel and ChatHistory).
//!
//! The conversation state is ours; the wire formats and the provider calls are
//! upstream's (`coucou-core`'s `chat.rs`, `claude.rs`, `claude_code.rs`,
//! `cli_relay.rs`, `openai_compat.rs`, `local_chat.rs`). A turn is resolved to
//! one [`models::Route`] when it is accepted, appended to the conversation at
//! once, and run in its own task: `Send` returns the turn id before any network
//! or CLI work starts, and `Delta`/`Done`/`Failed` follow.
//!
//! One turn at a time per conversation. A second `Send` is refused with
//! `Unavailable` instead of queueing: the UI's send button is the queue, and a
//! hidden second answer arriving later is worse than a clear refusal.
//!
//! Conversation text is kept in memory and in `~/.local/share/coucou/kde-chat/`
//! (0600, `store.rs`), never in the log. Errors name a turn id or a reason and
//! nothing the user typed.

pub mod attach;
pub mod harness;
pub mod iface;
pub mod models;
pub mod provider;
pub mod store;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::json;
use tokio::sync::{mpsc, watch};
use zbus::object_server::SignalEmitter;

use coucou_core::chat::Chat as UpstreamChat;
use coucou_core::settings::Settings;

use crate::harnesses::Registry;
use models::{ChatModel, Route};
use provider::{Backend, Environment, Outgoing};
use store::{Store, Turn};

/// A UI message is a question, not a document; past this it is a mistake.
pub const MAX_TEXT: usize = 400_000;
/// One answer, in memory and on disk. Upstream's local chat caps itself at
/// 4 MB; a runaway CLI answer is stopped here.
pub const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// Conversations kept in memory. History reads a file without caching it, and
/// Send evicts the least recently used idle conversation.
const MAX_CONVERSATIONS: usize = 64;
/// Signals kept for a test to read (and for a developer looking at a debug
/// build). Deltas are small; Done repeats the answer once.
const MAX_SIGNALS: usize = 256;
/// The persona is a paragraph a person wrote, not a document.
pub const MAX_PERSONA: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A provider or conversation this daemon does not know.
    NotFound(String),
    Invalid(String),
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Delta { turn: String, text: String },
    Done { turn: String, json: String },
    Failed { turn: String, error: String },
}

struct Active {
    /// The assistant turn id the signals carry.
    turn: String,
    /// Dropping this tells the turn task to stop; that is what Stop and Reset
    /// do, and the task cannot then emit a second terminal signal.
    #[allow(dead_code)]
    cancel: watch::Sender<bool>,
}

struct Conversation {
    chat: Arc<UpstreamChat>,
    turns: Vec<Turn>,
    active: Option<Active>,
    last_used: u64,
    /// The ChatModel id the last turn of this conversation used, so
    /// `Regenerate` re-asks with the same model. Absent for a conversation
    /// loaded from disk, whose turns record only the provider's model name.
    model: Option<String>,
}

impl Conversation {
    fn new() -> Conversation {
        Conversation {
            chat: Arc::new(UpstreamChat::default()),
            turns: Vec::new(),
            active: None,
            last_used: 0,
            model: None,
        }
    }
}

#[derive(Default)]
struct Inner {
    conversations: BTreeMap<String, Conversation>,
    used: u64,
    recorded: Vec<Signal>,
}

impl Inner {
    fn evict(&mut self) {
        while self.conversations.len() > MAX_CONVERSATIONS {
            let victim = self
                .conversations
                .iter()
                .filter(|(_, state)| state.active.is_none())
                .min_by_key(|(_, state)| state.last_used)
                .map(|(id, _)| id.clone());
            match victim {
                Some(id) => {
                    self.conversations.remove(&id);
                }
                // Every conversation is mid-turn: keeping one extra is better
                // than cancelling a turn for bookkeeping.
                None => break,
            }
        }
    }
}

pub struct Chat {
    backend: Arc<dyn Backend>,
    env: Arc<dyn Environment>,
    store: Arc<Store>,
    home: PathBuf,
    registry_path: PathBuf,
    /// Absent in tests: the conversation and its signals are the same code
    /// path, only the bus emission is skipped.
    emitter: Option<SignalEmitter<'static>>,
    inner: Mutex<Inner>,
    counter: AtomicU64,
}

impl Chat {
    pub fn new(
        backend: Arc<dyn Backend>,
        env: Arc<dyn Environment>,
        store: Arc<Store>,
        home: PathBuf,
        registry_path: PathBuf,
        emitter: Option<SignalEmitter<'static>>,
    ) -> Chat {
        Chat { backend, env, store, home, registry_path, emitter, inner: Mutex::new(Inner::default()), counter: AtomicU64::new(1) }
    }

    /// The registry, re-read on every call so an edit needs no restart. A
    /// broken user file is logged without its path and the shipped entries
    /// stay in force.
    fn registry(&self) -> Registry {
        let registry = Registry::load(&self.home, &self.registry_path);
        if let Some(error) = &registry.error {
            eprintln!("chat: {}", error.replace('\n', " "));
        }
        registry
    }

    // ── What the bus reads ────────────────────────────────────────────────────

    pub async fn models(&self) -> Vec<ChatModel> {
        let settings = self.env.settings();
        let registry = self.registry();
        let current = self.effective_model(&settings, &registry);
        self.backend.models(self.env.as_ref(), &settings, &registry, &current).await
    }

    /// What one provider can run (contract 1.8): the models of `Models` for that
    /// provider, each `{ id, label, current }`. An unknown provider is
    /// `NotFound`, never an empty list: a caller must be able to tell a typo
    /// from a provider with nothing to offer.
    pub async fn models_of(&self, provider: &str) -> Result<Vec<models::ModelRow>, Failure> {
        if !models::known_provider(provider) {
            return Err(Failure::NotFound("no such chat provider".into()));
        }
        let settings = self.env.settings();
        let registry = self.registry();
        let current = self.effective_model(&settings, &registry);
        let rows = self
            .backend
            .models_of(self.env.as_ref(), &settings, &registry, &current, provider)
            .await;
        if rows.is_empty() {
            return Err(Failure::NotFound("that provider has no models here".into()));
        }
        Ok(rows)
    }

    /// The persona every provider is given, empty when unset.
    pub fn persona(&self) -> String {
        self.store.load_persona()
    }

    /// `SetPersona`: remembers a paragraph a provider is told before the
    /// conversation's first question. Control characters other than a line
    /// break and a tab are dropped (a persona is text, not a terminal stream),
    /// and the result is bounded so a mistaken paste cannot become a prompt.
    pub fn set_persona(&self, text: &str) -> Result<(), Failure> {
        if text.chars().count() > MAX_PERSONA {
            return Err(Failure::Invalid(format!("the persona is longer than {MAX_PERSONA} characters")));
        }
        let clean: String = text
            .chars()
            .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
            .collect();
        self.store
            .save_persona(clean.trim())
            .map_err(|error| Failure::Unavailable(format!("the persona could not be saved: {}", error.kind())))
    }

    /// The saved conversations, newest first (see `Store::list`).
    pub fn conversations(&self) -> String {
        serde_json::Value::Array(self.store.list()).to_string()
    }

    pub fn history(&self, conversation: &str) -> Result<String, Failure> {
        if !store::valid_conversation(conversation) {
            return Err(Failure::Invalid("conversation id is not valid".into()));
        }
        let settings = self.env.settings();
        let registry = self.registry();
        let current = self.effective_model(&settings, &registry);
        let cached = {
            let inner = self.lock();
            inner.conversations.get(conversation).map(|state| state.turns.clone())
        };
        let turns = match cached {
            Some(turns) => turns,
            // Reading a saved conversation does not put it in the cache: only a
            // Send (or a Reset) does, so browsing history cannot grow memory.
            None => {
                let loaded = self
                    .store
                    .load_turns(conversation)
                    .map_err(|error| Failure::Unavailable(format!("the conversation could not be read: {}", error.kind())))?;
                if let Some(turns) = &loaded {
                    self.bump_ids(turns);
                }
                loaded.unwrap_or_default()
            }
        };
        Ok(json!({ "conversation": conversation, "model": current, "turns": turns }).to_string())
    }

    fn effective_model(&self, settings: &Settings, registry: &Registry) -> String {
        if let Some(id) = self.store.load_model() {
            if models::resolve(&id, registry).is_some() {
                return id;
            }
        }
        models::default_model_id(settings, self.env.as_ref())
    }

    // ── One turn ──────────────────────────────────────────────────────────────

    pub async fn send(
        self: &Arc<Self>,
        conversation: &str,
        text: String,
        attachments: Vec<String>,
        model: &str,
    ) -> Result<String, Failure> {
        if !store::valid_conversation(conversation) {
            return Err(Failure::Invalid("conversation id is not valid".into()));
        }
        let attachments = attach::validate(&attachments).map_err(Failure::Invalid)?;
        if text.len() > MAX_TEXT {
            return Err(Failure::Invalid("the message is too long".into()));
        }
        if text.trim().is_empty() && attachments.is_empty() {
            return Err(Failure::Invalid("there is nothing to send".into()));
        }

        let settings = self.env.settings();
        let registry = self.registry();
        let chosen = if model.is_empty() {
            self.effective_model(&settings, &registry)
        } else {
            model.to_string()
        };
        let (_, route) = models::resolve(&chosen, &registry)
            .ok_or_else(|| Failure::Invalid(format!("unknown model {:?}", short(&chosen))))?;
        let model_name = underlying_model(&settings, &route, models::model_part(&chosen).unwrap_or("default"));
        let persona = self.store.load_persona();
        let paths: Vec<String> = attachments.iter().map(|attachment| attachment.path.clone()).collect();

        self.ensure(conversation)?;

        let (turn, first, cancel) = {
            let mut inner = self.lock();
            inner.used += 1;
            let used = inner.used;
            let state = inner
                .conversations
                .get_mut(conversation)
                .ok_or_else(|| Failure::Unavailable("the conversation could not be opened".into()))?;
            state.last_used = used;
            if state.active.is_some() {
                return Err(Failure::Unavailable("a turn is already running in this conversation".into()));
            }
            // Upstream's rule for attachments: a context rides on the first
            // turn of the provider's conversation only.
            let first = !state.turns.iter().any(|turn| turn.role == "assistant" && turn.done == Some(true));
            let user_turn = self.next_id();
            let answer_turn = self.next_id();
            state.turns.push(Turn::user(user_turn, text.clone(), paths));
            state.turns.push(Turn::assistant(answer_turn.clone(), model_name.clone()));
            let (cancel, cancel_rx) = watch::channel(false);
            state.active = Some(Active { turn: answer_turn.clone(), cancel });
            state.model = Some(chosen.clone());
            // The user's message is on disk before the provider is asked, so a
            // daemon crash mid-answer leaves the question, not silence. It is
            // written under the same lock that built it: a finishing turn and a
            // new Send can never write each other's snapshot.
            self.save(&inner, conversation);
            (answer_turn, first, cancel_rx)
        };

        let app = Arc::clone(self);
        let conversation = conversation.to_string();
        let workdir = self.store.runs_dir();
        let answer_turn = turn.clone();
        tokio::spawn(async move {
            app.drive(conversation, turn, route, settings, text, attachments, first, model_name, persona, workdir, cancel)
                .await;
        });
        Ok(answer_turn)
    }

    /// `Regenerate`: drop the last answer and ask the last question again, with
    /// the model this conversation is using. Refused while a turn is streaming,
    /// like `Send`, so two answers can never race into one conversation.
    ///
    /// The question stays in place: its text and attachments are read from the
    /// saved turn, so regenerating a restored conversation works the same way.
    pub async fn regenerate(self: &Arc<Self>, conversation: &str) -> Result<String, Failure> {
        if !store::valid_conversation(conversation) {
            return Err(Failure::Invalid("conversation id is not valid".into()));
        }
        self.ensure(conversation)?;
        let settings = self.env.settings();
        let registry = self.registry();
        let persona = self.store.load_persona();

        let (turn, route, model_name, text, attachments, first, cancel_rx) = {
            let mut inner = self.lock();
            inner.used += 1;
            let used = inner.used;
            let state = inner
                .conversations
                .get_mut(conversation)
                .ok_or_else(|| Failure::Unavailable("the conversation could not be opened".into()))?;
            state.last_used = used;
            if state.active.is_some() {
                return Err(Failure::Unavailable("a turn is already running in this conversation".into()));
            }
            let question = state
                .turns
                .iter()
                .rposition(|turn| turn.role == "user")
                .ok_or_else(|| Failure::Invalid("there is nothing to regenerate".into()))?;
            // Everything read and checked before the turns change: a refused
            // regenerate (a file that is gone, a model this build no longer
            // knows) must leave the answer where it was.
            let last = state.turns[question].clone();
            let text = last.text.clone();
            let attachments = attach::validate(&last.attachments).map_err(|error| {
                Failure::Invalid(format!("the files of that turn cannot be read again: {error}"))
            })?;
            let chosen = state.model.clone().unwrap_or_else(|| self.effective_model(&settings, &registry));
            let (_, route) = models::resolve(&chosen, &registry)
                .ok_or_else(|| Failure::Invalid(format!("unknown model {:?}", short(&chosen))))?;
            let model_name = underlying_model(&settings, &route, models::model_part(&chosen).unwrap_or("default"));
            // "First" is judged on the turns that stay: the answer about to be
            // dropped must not make the regenerated question look like a
            // continuation.
            let first = !state.turns[..=question]
                .iter()
                .any(|turn| turn.role == "assistant" && turn.done == Some(true));
            // The provider's own history must lose the dropped answer as well:
            // rebuild it from the turns that are still there.
            state.turns.truncate(question + 1);
            state.chat.reset();
            replay(&state.chat, &state.turns, &persona);
            let answer_turn = self.next_id();
            let (cancel, cancel_rx) = watch::channel(false);
            state.turns.push(Turn::assistant(answer_turn.clone(), model_name.clone()));
            state.active = Some(Active { turn: answer_turn.clone(), cancel });
            state.model = Some(chosen);
            self.save(&inner, conversation);
            (answer_turn, route, model_name, text, attachments, first, cancel_rx)
        };

        let app = Arc::clone(self);
        let conversation = conversation.to_string();
        let workdir = self.store.runs_dir();
        let answer_turn = turn.clone();
        tokio::spawn(async move {
            app.drive(conversation, turn, route, settings, text, attachments, first, model_name, persona, workdir, cancel_rx)
                .await;
        });
        Ok(answer_turn)
    }

    fn next_id(&self) -> String {
        format!("t-{}", self.counter.fetch_add(1, Ordering::Relaxed))
    }

    fn bump_ids(&self, turns: &[Turn]) {
        for turn in turns {
            if let Some(number) = turn.id.strip_prefix("t-").and_then(|number| number.parse::<u64>().ok()) {
                self.counter.fetch_max(number + 1, Ordering::Relaxed);
            }
        }
    }

    /// Loads a conversation from disk if it is not in memory; a no-op otherwise.
    fn ensure(&self, conversation: &str) -> Result<(), Failure> {
        if self.lock().conversations.contains_key(conversation) {
            return Ok(());
        }
        let loaded = self
            .store
            .load_turns(conversation)
            .map_err(|error| Failure::Unavailable(format!("the conversation could not be read: {}", error.kind())))?;
        let mut inner = self.lock();
        if inner.conversations.contains_key(conversation) {
            return Ok(());
        }
        let mut state = Conversation::new();
        if let Some(turns) = loaded {
            self.bump_ids(&turns);
            replay(&state.chat, &turns, &self.store.load_persona());
            state.turns = turns;
        }
        inner.used += 1;
        state.last_used = inner.used;
        inner.conversations.insert(conversation.to_string(), state);
        inner.evict();
        Ok(())
    }

    // ── The turn task ─────────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    async fn drive(
        self: Arc<Self>,
        conversation: String,
        turn: String,
        route: Route,
        settings: Settings,
        text: String,
        attachments: Vec<attach::Attachment>,
        first: bool,
        model: String,
        persona: String,
        workdir: PathBuf,
        mut cancel: watch::Receiver<bool>,
    ) {
        let chat = {
            let inner = self.lock();
            match inner.conversations.get(&conversation) {
                Some(state) => Arc::clone(&state.chat),
                None => return,
            }
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let (result, mut too_long) = {
            let outgoing = Outgoing {
                chat: &chat,
                settings: &settings,
                route: &route,
                text: &text,
                attachments: &attachments,
                first,
                model: &model,
                persona: &persona,
                workdir: &workdir,
                on_delta: Box::new(move |chunk| {
                    let _ = tx.send(chunk);
                }),
            };
            let future = self.backend.send(outgoing);
            tokio::pin!(future);
            let mut result = None;
            let mut too_long = false;
            let mut closed = false;
            loop {
                tokio::select! {
                    changed = cancel.changed() => {
                        if changed.is_err() || *cancel.borrow() {
                            return;
                        }
                    }
                    chunk = rx.recv(), if !closed => {
                        match chunk {
                            Some(chunk) => match self.append(&conversation, &turn, &chunk) {
                                Appended::Ok => {
                                    self.deliver(Signal::Delta { turn: turn.clone(), text: chunk }).await;
                                }
                                Appended::Gone => return,
                                Appended::TooLong => {
                                    too_long = true;
                                    break;
                                }
                            },
                            None => closed = true,
                        }
                    }
                    done = &mut future => {
                        result = Some(done);
                        break;
                    }
                }
            }
            (result, too_long)
        };

        // The callback may have queued its last chunks just before the future
        // finished; drain them so Delta order is the provider's order.
        if !too_long {
            while let Ok(chunk) = rx.try_recv() {
                match self.append(&conversation, &turn, &chunk) {
                    Appended::Ok => self.deliver(Signal::Delta { turn: turn.clone(), text: chunk }).await,
                    Appended::Gone => return,
                    Appended::TooLong => {
                        too_long = true;
                        break;
                    }
                }
            }
        }

        let outcome = match result {
            Some(Ok(answer)) => Ok(answer),
            Some(Err(error)) => Err(error),
            None if too_long => Err("the answer is too long".to_string()),
            // Cancelled: Stop or Reset already emitted the terminal signal.
            None => return,
        };
        self.finish(conversation, turn, model, outcome).await;
    }

    /// Appends one chunk. `Gone` means Stop or Reset ended the turn; the driver
    /// must not emit anything more.
    fn append(&self, conversation: &str, turn: &str, chunk: &str) -> Appended {
        let mut inner = self.lock();
        let Some(state) = inner.conversations.get_mut(conversation) else { return Appended::Gone };
        if !state.active.as_ref().is_some_and(|active| active.turn == turn) {
            return Appended::Gone;
        }
        let Some(assistant) = state.turns.iter_mut().rev().find(|entry| entry.id == turn) else {
            return Appended::Gone;
        };
        if assistant.text.len() + chunk.len() > MAX_ANSWER {
            return Appended::TooLong;
        }
        assistant.text.push_str(chunk);
        Appended::Ok
    }

    async fn finish(
        &self,
        conversation: String,
        turn: String,
        model: String,
        outcome: Result<String, String>,
    ) {
        let signal = {
            let mut inner = self.lock();
            let Some(state) = inner.conversations.get_mut(&conversation) else { return };
            if !state.active.as_ref().is_some_and(|active| active.turn == turn) {
                return;
            }
            state.active = None;
            let Some(assistant) = state.turns.iter_mut().rev().find(|entry| entry.id == turn) else {
                return;
            };
            let signal = match outcome {
                Ok(text) => {
                    assistant.text = text.clone();
                    assistant.done = Some(true);
                    Signal::Done {
                        turn: turn.clone(),
                        json: json!({ "turn": turn, "model": model, "text": text }).to_string(),
                    }
                }
                Err(error) => {
                    assistant.done = Some(false);
                    Signal::Failed { turn: turn.clone(), error }
                }
            };
            self.save(&inner, &conversation);
            signal
        };
        self.deliver(signal).await;
    }

    // ── Stop, Reset, SetModel ─────────────────────────────────────────────────

    /// Cancels a turn. Idempotent and silent about unknown ids: a UI may press
    /// stop after Done arrived, and that is not an error.
    pub async fn stop(&self, turn: &str) {
        let found = {
            let mut inner = self.lock();
            let mut found = None;
            for (id, state) in inner.conversations.iter_mut() {
                if state.active.as_ref().is_some_and(|active| active.turn == turn) {
                    state.active = None;
                    found = Some(id.clone());
                    break;
                }
            }
            if let Some(id) = &found {
                self.save(&inner, id);
            }
            found
        };
        if found.is_none() {
            eprintln!("chat: Stop for a turn that is not running");
            return;
        }
        self.deliver(Signal::Failed { turn: turn.to_string(), error: "stopped".to_string() }).await;
    }

    pub async fn reset(&self, conversation: &str) -> Result<(), Failure> {
        if !store::valid_conversation(conversation) {
            return Err(Failure::Invalid("conversation id is not valid".into()));
        }
        self.ensure(conversation)?;
        let cancelled = {
            let mut inner = self.lock();
            let state = inner
                .conversations
                .get_mut(conversation)
                .ok_or_else(|| Failure::Unavailable("the conversation could not be opened".into()))?;
            let cancelled = state.active.take().map(|active| active.turn);
            state.turns.clear();
            state.chat.reset();
            self.store
                .remove_turns(conversation)
                .map_err(|error| Failure::Unavailable(format!("the conversation could not be reset: {}", error.kind())))?;
            cancelled
        };
        if let Some(turn) = cancelled {
            self.deliver(Signal::Failed { turn, error: "reset".to_string() }).await;
        }
        Ok(())
    }

    pub fn set_model(&self, model: &str) -> Result<(), Failure> {
        let registry = self.registry();
        models::resolve(model, &registry)
            .ok_or_else(|| Failure::Invalid("unknown model".into()))?;
        self.store
            .save_model(model)
            .map_err(|error| Failure::Unavailable(format!("the model choice could not be saved: {}", error.kind())))
    }

    // ── Signals, persistence, plumbing ───────────────────────────────────────

    async fn deliver(&self, signal: Signal) {
        {
            let mut inner = self.lock();
            if inner.recorded.len() >= MAX_SIGNALS {
                inner.recorded.remove(0);
            }
            inner.recorded.push(signal.clone());
        }
        if let Some(emitter) = &self.emitter {
            iface::emit(emitter, &signal).await;
        }
    }

    #[cfg(test)]
    pub(crate) fn recorded(&self) -> Vec<Signal> {
        self.lock().recorded.clone()
    }

    fn save(&self, inner: &Inner, conversation: &str) {
        let Some(state) = inner.conversations.get(conversation) else { return };
        if let Err(error) = self.store.save_turns(conversation, &state.turns) {
            eprintln!("chat: a conversation could not be saved: {}", error.kind());
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

enum Appended {
    Ok,
    Gone,
    TooLong,
}

/// The model name a provider really uses, for `Done` and the stored turn.
/// `part` is the model the id named; `default` means the provider's own choice:
/// the user's model setting for an API, the model picked in Settings → Local
/// models for a server, and for a harness no `--model` at all (so "" is what
/// this build knows about it).
fn underlying_model(settings: &Settings, route: &Route, part: &str) -> String {
    let chosen = |provider: &str| {
        if part == "default" {
            coucou_core::chat::model_for(settings, provider)
        } else {
            part.to_string()
        }
    };
    match route {
        Route::Anthropic => chosen("anthropic"),
        Route::OpenAi(provider) => chosen(provider),
        // The CLI picks its own model, which upstream reports as "".
        Route::Subscription(_) => String::new(),
        Route::Local(provider) => chosen(provider),
        Route::Harness(_) => {
            if part == "default" {
                String::new()
            } else {
                part.to_string()
            }
        }
    }
}

/// Rebuilds upstream's provider history from a saved conversation: only pairs
/// that completed, so the model sees what it actually answered and a failed
/// turn is not silently attributed to it.
///
/// The persona is put on the first question, exactly as a fresh conversation
/// gets it. Without this, a restored conversation would lose it: the stored
/// turns hold only what the user typed, and a API provider's history is rebuilt
/// from them.
fn replay(chat: &UpstreamChat, turns: &[Turn], persona: &str) {
    let persona = persona.trim();
    let mut prefixed = false;
    let mut at = 0;
    while at + 1 < turns.len() {
        let user = &turns[at];
        let assistant = &turns[at + 1];
        if user.role == "user" && assistant.role == "assistant" && assistant.done == Some(true) {
            let question = if !prefixed && !persona.is_empty() {
                prefixed = true;
                format!("{persona}\n\n{}", user.text)
            } else {
                user.text.clone()
            };
            // "history" is not a provider: the next real `begin` converts these
            // plain turns into its own format.
            let turn = chat.begin("history");
            chat.commit(
                &turn,
                json!({ "role": "user", "content": question }),
                json!({ "role": "assistant", "content": assistant.text }),
                &question,
                &assistant.text,
            );
            at += 2;
        } else {
            at += 1;
        }
    }
}

/// At most 64 characters of an id a caller sent, for an error or a log line.
fn short(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(64).collect();
    if text.chars().count() > 64 {
        out.push('…');
    }
    out
}

/// The running chat, for other modules (voice sends a dictation as a turn).
static CURRENT: std::sync::OnceLock<Arc<Chat>> = std::sync::OnceLock::new();

pub fn current() -> Option<Arc<Chat>> {
    CURRENT.get().cloned()
}

/// Serves `org.coucou.Chat1` on the daemon's connection.
pub async fn start(conn: &zbus::Connection) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
    let chat = Arc::new(Chat::new(
        Arc::new(provider::Real),
        Arc::new(provider::RealEnvironment),
        Arc::new(Store::from_env()),
        coucou_core::platform::home_dir(),
        Registry::user_path(),
        Some(emitter),
    ));
    let _ = CURRENT.set(chat.clone());
    conn.object_server().at(crate::OBJECT_PATH, iface::Chat1::new(chat)).await?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_chat() -> Arc<Chat> {
    use provider::{Backend, Environment};
    let backend: Arc<dyn Backend> = Arc::new(provider::Fake::default());
    let env: Arc<dyn Environment> = Arc::new(provider::Fixed::default());
    Arc::new(Chat::new(
        backend,
        env,
        Arc::new(Store::memory()),
        PathBuf::from("/nonexistent"),
        PathBuf::from("/nonexistent/harnesses.toml"),
        None,
    ))
}
