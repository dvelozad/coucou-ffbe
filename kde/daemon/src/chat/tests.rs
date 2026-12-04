//! The chat's own tests: a fake provider (no network, no CLI), a throwaway
//! home, and the signals recorded exactly as the bus would have received them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use super::models::{self, Availability, LocalState};
use super::provider::{Backend, Fake, Fixed, Reply};
use super::store::{self, Store, Turn};
use super::{Chat, Failure, Signal};
use crate::harnesses::Registry;

/// A throwaway home, 0700, removed on drop. No test touches the real one.
pub(crate) struct Temp {
    path: PathBuf,
}

impl Temp {
    pub(crate) fn new() -> Temp {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "coucou-chat-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("test dir");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        Temp { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn chat(reply: Reply, env: Fixed, temp: &Temp) -> (Arc<Chat>, Arc<Fake>) {
    chat_with(reply, Availability::default(), env, temp)
}

/// The same, with an availability the test decides (what a probe would find).
fn chat_with(
    reply: Reply,
    availability: Availability,
    env: Fixed,
    temp: &Temp,
) -> (Arc<Chat>, Arc<Fake>) {
    let fake = Arc::new(Fake { reply, availability, seen: Mutex::new(Vec::new()) });
    let backend: Arc<dyn Backend> = fake.clone();
    let chat = Arc::new(Chat::new(
        backend,
        Arc::new(env),
        Arc::new(Store::in_home(temp.path())),
        temp.path().to_path_buf(),
        temp.path().join(".config").join("coucou").join("harnesses.toml"),
        None,
    ));
    (chat, fake)
}

fn terminal_of(signal: &Signal) -> Option<&str> {
    match signal {
        Signal::Done { turn, .. } | Signal::Failed { turn, .. } => Some(turn),
        Signal::Delta { .. } => None,
    }
}

/// Waits for the turn's terminal signal, or fails the test.
async fn terminal(chat: &Arc<Chat>, turn: &str) -> Signal {
    for _ in 0..1000 {
        if let Some(signal) = chat
            .recorded()
            .into_iter()
            .find(|signal| terminal_of(signal) == Some(turn))
        {
            return signal;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no terminal signal for {turn}");
}

async fn first_delta(chat: &Arc<Chat>, turn: &str) {
    for _ in 0..1000 {
        if chat.recorded().iter().any(|signal| matches!(signal, Signal::Delta { turn: t, .. } if t == turn)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no delta for {turn}");
}

fn history_json(chat: &Arc<Chat>, conversation: &str) -> Value {
    serde_json::from_str(&chat.history(conversation).expect("history")).expect("JSON")
}

fn terminals(chat: &Arc<Chat>) -> usize {
    chat.recorded().iter().filter(|signal| terminal_of(signal).is_some()).count()
}

fn env() -> Fixed {
    Fixed::default()
}

// ── Streaming ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn deltas_arrive_in_order_and_only_then_done() {
    let temp = Temp::new();
    let (chat, _) = chat(
        Reply::Chunks(vec!["one ".into(), "two".into(), " three".into()]),
        env(),
        &temp,
    );
    let turn = chat.send("", "hi".into(), vec![], "").await.expect("a turn starts");
    assert!(
        chat.recorded().iter().all(|signal| terminal_of(signal).is_none()),
        "Send returned a turn id before the answer finished"
    );

    let terminal = terminal(&chat, &turn).await;
    let signals = chat.recorded();
    let deltas: Vec<String> = signals
        .iter()
        .filter_map(|signal| match signal {
            Signal::Delta { turn: t, text } if t == &turn => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, ["one ", "two", " three"]);
    let last_delta = signals.iter().rposition(|signal| matches!(signal, Signal::Delta { .. })).expect("deltas");
    let done_at = signals.iter().position(|signal| matches!(signal, Signal::Done { .. })).expect("done");
    assert!(done_at > last_delta, "Done must follow every Delta");

    let done = match terminal {
        Signal::Done { json, .. } => serde_json::from_str::<Value>(&json).expect("Done JSON"),
        other => panic!("expected Done, got {other:?}"),
    };
    assert_eq!(done["turn"], turn);
    assert_eq!(done["text"], "one two three");

    let history = history_json(&chat, "");
    assert_eq!(history["turns"][0]["role"], "user");
    assert_eq!(history["turns"][0]["text"], "hi");
    assert_eq!(history["turns"][1]["role"], "assistant");
    assert_eq!(history["turns"][1]["text"], "one two three");
    assert_eq!(history["turns"][1]["done"], true);
}

#[tokio::test]
async fn a_provider_error_becomes_failed_and_keeps_the_partial_answer() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Error("the provider is down".into()), env(), &temp);
    let turn = chat.send("", "hi".into(), vec![], "").await.expect("a turn starts");
    assert_eq!(
        terminal(&chat, &turn).await,
        Signal::Failed { turn: turn.clone(), error: "the provider is down".into() }
    );
    let history = history_json(&chat, "");
    assert_eq!(history["turns"][1]["done"], false);
}

// ── Stop and one turn at a time ──────────────────────────────────────────────

#[tokio::test]
async fn stop_ends_the_turn_once_and_keeps_what_arrived() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Hang, env(), &temp);
    let turn = chat.send("", "hi".into(), vec![], "").await.expect("a turn starts");
    first_delta(&chat, &turn).await;

    chat.stop(&turn).await;
    assert_eq!(
        terminal(&chat, &turn).await,
        Signal::Failed { turn: turn.clone(), error: "stopped".into() }
    );
    // A second Stop is harmless and must not produce a second terminal signal.
    chat.stop(&turn).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(terminals(&chat), 1);

    let history = history_json(&chat, "");
    assert_eq!(history["turns"][1]["text"], "partial");
    assert_eq!(history["turns"][1]["done"], false);
}

#[tokio::test]
async fn one_turn_at_a_time_per_conversation() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Hang, env(), &temp);
    let first = chat.send("", "one".into(), vec![], "").await.expect("the first turn starts");
    match chat.send("", "two".into(), vec![], "").await {
        Err(Failure::Unavailable(_)) => {}
        other => panic!("a second turn in the same conversation must be refused, got {other:?}"),
    }
    // Another conversation is not held up by the first.
    let other = chat.send("other", "three".into(), vec![], "").await.expect("another conversation starts");
    assert_ne!(first, other);

    chat.stop(&first).await;
    chat.stop(&other).await;
}

// ── Reset and the model choice ───────────────────────────────────────────────

#[tokio::test]
async fn reset_cancels_the_turn_and_forgets_the_conversation() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Hang, env(), &temp);
    let turn = chat.send("", "hi".into(), vec![], "").await.expect("a turn starts");
    first_delta(&chat, &turn).await;
    let file = temp.path().join(".local/share/coucou/kde-chat/main.json");
    assert!(file.exists(), "the user's turn is saved before the answer");

    chat.reset("").await.expect("reset");
    assert_eq!(
        terminal(&chat, &turn).await,
        Signal::Failed { turn: turn.clone(), error: "reset".into() }
    );
    assert_eq!(history_json(&chat, "")["turns"], Value::Array(Vec::new()));
    assert!(!file.exists(), "Reset removes the saved conversation");
    assert_eq!(terminals(&chat), 1);
}

#[tokio::test]
async fn the_model_choice_is_persisted_and_marked_current() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    chat.set_model("openrouter:default").expect("a known model");
    assert!(matches!(chat.set_model("nonsense"), Err(Failure::Invalid(_))));
    assert!(matches!(chat.set_model(""), Err(Failure::Invalid(_))));

    let models = chat.models().await;
    let current: Vec<&models::ChatModel> = models.iter().filter(|model| model.current).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].id, "openrouter:default");

    let path = temp.path().join(".config/coucou/chat.json");
    assert!(std::fs::read_to_string(&path).expect("chat.json").contains("openrouter:default"));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777, 0o600);
}

// ── Persistence ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_conversation_survives_a_restart_and_keeps_its_history() {
    let temp = Temp::new();
    let (first, _) = chat(Reply::Whole("hello".into()), env(), &temp);
    let turn = first.send("", "hi".into(), vec![], "").await.expect("a turn starts");
    assert!(matches!(terminal(&first, &turn).await, Signal::Done { .. }));

    let (second, fake) = chat(Reply::Whole("again".into()), env(), &temp);
    let history = history_json(&second, "");
    assert_eq!(history["turns"].as_array().map(Vec::len), Some(2));
    assert_eq!(history["turns"][1]["text"], "hello");
    assert_eq!(history["turns"][1]["done"], true);

    let turn = second.send("", "more".into(), vec![], "").await.expect("a turn starts");
    assert!(matches!(terminal(&second, &turn).await, Signal::Done { .. }));
    assert_eq!(fake.seen().len(), 1);
    assert!(!fake.seen()[0].first, "the replayed history makes the next turn a continuation");

    let history = history_json(&second, "");
    assert_eq!(history["turns"].as_array().map(Vec::len), Some(4));
}

#[test]
fn a_corrupt_conversation_is_ignored_and_a_missing_one_is_empty() {
    let temp = Temp::new();
    let store = Store::in_home(temp.path());
    assert_eq!(store.load_turns("").expect("none"), None);

    let dir = temp.path().join(".local/share/coucou/kde-chat");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("main.json"), "{ not json").expect("write");
    assert_eq!(store.load_turns("").expect("ignored"), None);
    assert_eq!(store.load_turns("").expect("second read"), None);
}

#[test]
fn the_turn_record_round_trips() {
    let temp = Temp::new();
    let store = Store::in_home(temp.path());
    let turns = vec![
        Turn::user("t-1".into(), "why?".into(), vec!["/tmp/a.png".into()]),
        Turn::assistant("t-2".into(), "because".into()),
    ];
    store.save_turns("", &turns).expect("save");
    assert_eq!(store.load_turns("").expect("load"), Some(turns));
    use std::os::unix::fs::PermissionsExt;
    let path = temp.path().join(".local/share/coucou/kde-chat/main.json");
    assert_eq!(std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777, 0o600);
    let dir = temp.path().join(".local/share/coucou/kde-chat");
    assert_eq!(std::fs::metadata(&dir).expect("metadata").permissions().mode() & 0o777, 0o700);
}

#[test]
fn conversation_ids_are_names_not_paths() {
    for good in ["", "main", "a-b_c.1", "Work"] {
        assert!(store::valid_conversation(good), "{good}");
    }
    for bad in [".hidden", "..", "a/b", "../x", "a b", "a\tb", &"x".repeat(65)] {
        assert!(!store::valid_conversation(bad), "{bad}");
    }
    assert!(store::valid_conversation(&"x".repeat(64)));
}

// ── Attachments ──────────────────────────────────────────────────────────────

#[test]
fn attachments_must_be_absolute_readable_regular_files_of_bounded_number_and_size() {
    let temp = Temp::new();
    let file = temp.path().join("plot.png");
    std::fs::write(&file, b"png").expect("write");
    let accepted = super::attach::validate(&[file.to_string_lossy().into_owned()]).expect("a regular file");
    assert_eq!(accepted.len(), 1);
    assert_eq!(accepted[0].name, "plot.png");

    let refused = [
        "relative.png".to_string(),
        temp.path().join("missing.png").to_string_lossy().into_owned(),
        temp.path().to_string_lossy().into_owned(),
        String::new(),
    ];
    for path in refused {
        assert!(super::attach::validate(&[path.clone()]).is_err(), "{path}");
    }

    let many: Vec<String> = (0..=super::attach::MAX_ATTACHMENTS)
        .map(|n| {
            let path = temp.path().join(format!("{n}.txt"));
            std::fs::write(&path, b"x").expect("write");
            path.to_string_lossy().into_owned()
        })
        .collect();
    assert!(super::attach::validate(&many).is_err());
    assert_eq!(
        super::attach::validate(&many[..super::attach::MAX_ATTACHMENTS])
            .expect("twenty files")
            .len(),
        super::attach::MAX_ATTACHMENTS
    );

    let big = temp.path().join("big.bin");
    std::fs::File::create(&big).expect("create").set_len(super::attach::MAX_BYTES + 1).expect("size");
    assert!(super::attach::validate(&[big.to_string_lossy().into_owned()]).is_err());

    // As root every file is readable, so the permission case cannot be built.
    if unsafe { libc::geteuid() } != 0 {
        let closed = temp.path().join("closed.txt");
        std::fs::write(&closed, b"x").expect("write");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        assert!(super::attach::validate(&[closed.to_string_lossy().into_owned()]).is_err());
    }
}

#[test]
fn a_context_rides_on_the_first_upstream_turn_and_the_rest_are_named() {
    let temp = Temp::new();
    let a = temp.path().join("a.png");
    let b = temp.path().join("b.pdf");
    std::fs::write(&a, b"a").expect("write");
    std::fs::write(&b, b"b").expect("write");
    let attachments = super::attach::validate(&[
        a.to_string_lossy().into_owned(),
        b.to_string_lossy().into_owned(),
    ])
    .expect("files");

    let (query, context) = super::attach::for_upstream(true, "what is this?", &attachments);
    assert_eq!(query, "file attached: b.pdf\n\nwhat is this?");
    assert!(matches!(context, Some(coucou_core::chat::ChatContext::File { .. })));

    let (query, context) = super::attach::for_upstream(false, "and now?", &attachments);
    assert_eq!(query, "file attached: a.png\nfile attached: b.pdf\n\nand now?");
    assert!(context.is_none());

    let prompt = super::attach::harness_prompt(&[], "look", &attachments);
    assert!(prompt.contains("File: a.png (read it at "));
    assert!(prompt.ends_with("look"));
    assert_eq!(super::attach::add_dirs(&attachments), vec![temp.path().to_path_buf()]);

    // An image or PDF travels as the context even when a text file came first.
    let text_file = temp.path().join("notes.txt");
    std::fs::write(&text_file, b"hello").expect("write");
    let mixed = super::attach::validate(&[
        text_file.to_string_lossy().into_owned(),
        a.to_string_lossy().into_owned(),
    ])
    .expect("files");
    let (query, context) = super::attach::for_upstream(true, "q", &mixed);
    assert_eq!(query, "file attached: notes.txt\n\nq");
    assert!(matches!(
        context,
        Some(coucou_core::chat::ChatContext::File { ref name, .. }) if name == "a.png"
    ));
}

#[tokio::test]
async fn send_refuses_bad_attachments_and_an_unknown_model() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    match chat.send("", "look".into(), vec!["relative.png".into()], "").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("a relative attachment must be refused, got {other:?}"),
    }
    match chat.send("", "hi".into(), vec![], "no-such:default").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("an unknown model must be refused, got {other:?}"),
    }
    match chat.send("", "   ".into(), vec![], "").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("an empty message must be refused, got {other:?}"),
    }
}

// ── The catalogue ────────────────────────────────────────────────────────────

fn registry() -> Registry {
    Registry::load(Path::new("/nonexistent"), Path::new("/nonexistent/harnesses.toml"))
}

#[test]
fn every_provider_is_listed_with_a_why_and_exactly_one_current() {
    let mut avail = Availability::default();
    avail.keys.insert("anthropic-api-key".into());
    avail.providers.insert("openai".into());
    avail.harnesses.insert("claude".into());
    avail.local.insert("ollama".into(), LocalState::Reachable);
    avail.local.insert("lmstudio".into(), LocalState::Unreachable);
    avail.local.insert("custom".into(), LocalState::NotConnected);

    let models = models::catalogue(&avail, &registry(), "claude-code:default");
    let ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "claude-code:default",
            "fcc-claude:default",
            "claude-omni:default",
            "anthropic:default",
            "openai:default",
            "openai:subscription",
            "google:default",
            "google:subscription",
            "openrouter:default",
            "cursor:subscription",
            "copilot:subscription",
            "ollama:default",
            "lmstudio:default",
            "custom:default",
        ]
    );
    for model in &models {
        assert_eq!(model.available, model.why.is_empty(), "{}: {model:?}", model.id);
        assert!(["api", "subscription", "local", "harness"].contains(&model.kind.as_str()));
    }

    let find = |id: &str| models.iter().find(|model| model.id == id).expect(id);
    assert!(find("claude-code:default").available);
    assert!(!find("fcc-claude:default").available);
    assert_eq!(find("fcc-claude:default").why, "not installed");
    assert!(find("anthropic:default").available);
    assert_eq!(find("openai:default").why, "no API key");
    assert!(find("openai:subscription").available);
    assert_eq!(find("google:subscription").why, "not installed");
    assert!(find("ollama:default").available);
    assert_eq!(find("lmstudio:default").why, "server unreachable");
    assert_eq!(find("custom:default").why, "not connected");
    assert_eq!(models.iter().filter(|model| model.current).count(), 1);

    // The shape the contract promises, field by field.
    let value = serde_json::to_value(&models).expect("JSON");
    for model in value.as_array().expect("array") {
        for key in ["id", "provider", "label", "kind", "available", "why", "current"] {
            assert!(model.get(key).is_some(), "{key} missing from {model}");
        }
    }
}

#[test]
fn the_default_model_follows_the_upstream_switch_and_key_presence() {
    let settings = coucou_core::settings::Settings::default();
    let no_keys = Fixed::default();
    assert_eq!(models::default_model_id(&settings, &no_keys), "claude-code:default");

    let mut with_key = Fixed::default();
    with_key.keys.insert("anthropic-api-key".into());
    assert_eq!(models::default_model_id(&settings, &with_key), "anthropic:default");

    let mut openai = coucou_core::settings::Settings::default();
    openai.chat_provider = "openai".into();
    openai.chat_subscriptions.insert("openai".into(), true);
    assert_eq!(models::default_model_id(&openai, &with_key), "openai:subscription");

    openai.chat_provider = "ollama".into();
    assert_eq!(models::default_model_id(&openai, &with_key), "ollama:default");
}

// ── Models within a provider (contract 1.8) ─────────────────────────────────

fn ids(rows: &[models::ModelRow]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

#[tokio::test]
async fn models_of_lists_a_harness_default_and_the_aliases_it_takes() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    let rows = chat.models_of("claude-code").await.expect("a harness");
    assert_eq!(
        ids(&rows),
        ["claude-code:default", "claude-code:opus", "claude-code:sonnet", "claude-code:haiku"]
    );
    assert_eq!(rows[0].label, "Default (the harness's own)");
    // No API key in this environment, so the default model is the harness and
    // its default row is the current one.
    assert_eq!(rows.iter().filter(|row| row.current).count(), 1);
    assert!(rows[0].current);

    // The contract's shape, field by field.
    let value = serde_json::to_value(&rows).expect("JSON");
    for row in value.as_array().expect("array") {
        let keys: Vec<&str> = row.as_object().expect("object").keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "label", "current"]);
    }
}

#[tokio::test]
async fn models_of_lists_what_each_kind_of_provider_can_run() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);

    let rows = chat.models_of("anthropic").await.expect("the API");
    let anthropic = ids(&rows);
    assert_eq!(anthropic[0], "anthropic:default");
    for id in ["anthropic:claude-opus-5", "anthropic:claude-sonnet-5", "anthropic:claude-haiku-4-5"] {
        assert!(anthropic.contains(&id), "{id} is not in {anthropic:?}");
    }

    // The API default and the CLI's own choice, nothing invented.
    assert_eq!(ids(&chat.models_of("openai").await.expect("openai")), ["openai:default", "openai:subscription"]);
    assert_eq!(ids(&chat.models_of("cursor").await.expect("cursor")), ["cursor:subscription"]);
    // A server that has not answered has nothing to list beyond its default.
    assert_eq!(ids(&chat.models_of("ollama").await.expect("ollama")), ["ollama:default"]);

    match chat.models_of("nonsense").await {
        Err(Failure::NotFound(_)) => {}
        other => panic!("an unknown provider must be NotFound, got {other:?}"),
    }
    match chat.models_of("").await {
        Err(Failure::NotFound(_)) => {}
        other => panic!("an empty provider must be NotFound, got {other:?}"),
    }
}

#[tokio::test]
async fn models_of_lists_the_models_the_server_reported() {
    let temp = Temp::new();
    let mut availability = Availability::default();
    availability.local.insert("ollama".into(), LocalState::Reachable);
    availability
        .local_models
        .insert("ollama".into(), vec!["llama3.2".into(), "qwen2.5:7b".into()]);
    let (chat, _) = chat_with(Reply::Whole("x".into()), availability, env(), &temp);
    assert_eq!(
        ids(&chat.models_of("ollama").await.expect("ollama")),
        ["ollama:default", "ollama:llama3.2", "ollama:qwen2.5:7b"]
    );
}

#[tokio::test]
async fn a_server_with_more_models_than_the_cap_still_shows_the_one_in_use() {
    let temp = Temp::new();
    let mut availability = Availability::default();
    availability.local.insert("ollama".into(), LocalState::Reachable);
    let models: Vec<String> = (0..models::MAX_MODELS_OF + 5).map(|n| format!("m{n}")).collect();
    availability.local_models.insert("ollama".into(), models.clone());
    let (chat, _) = chat_with(Reply::Whole("x".into()), availability, env(), &temp);
    // The last model is the chosen one, past the cap.
    chat.set_model(&format!("ollama:{}", models.last().expect("a model"))).expect("a model");
    let rows = chat.models_of("ollama").await.expect("ollama");
    assert!(rows.len() <= models::MAX_MODELS_OF + 1, "{} rows", rows.len());
    let current: Vec<&models::ModelRow> = rows.iter().filter(|row| row.current).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].id, format!("ollama:{}", models.last().expect("a model")));
}

#[test]
fn a_model_part_is_checked_by_its_characters_and_length() {
    for good in ["default", "claude-opus-5", "llama3.2:latest", "openai/gpt-4o", "claude-3-5-sonnet@20240620", "us.anthropic.claude[1m]"] {
        assert!(models::valid_model(good), "{good}");
    }
    for bad in ["", "has space", "quote\"", "semi;colon", "a\nb", "tab\there"] {
        assert!(!models::valid_model(bad), "{bad}");
    }
    assert!(models::valid_model(&"x".repeat(models::MAX_MODEL)));
    assert!(!models::valid_model(&"x".repeat(models::MAX_MODEL + 1)));
}

#[tokio::test]
async fn send_and_set_model_accept_a_model_inside_a_provider() {
    let temp = Temp::new();
    let (chat, fake) = chat(Reply::Whole("x".into()), env(), &temp);

    let turn = chat.send("", "hi".into(), vec![], "claude-code:opus").await.expect("a harness alias");
    assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));
    assert_eq!(fake.seen()[0].model, "opus", "the alias reaches the harness's --model");

    chat.set_model("anthropic:claude-haiku-4-5").expect("an API model");
    let turn = chat.send("", "again".into(), vec![], "").await.expect("the current model");
    assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));
    assert_eq!(fake.seen()[1].model, "claude-haiku-4-5");

    // The harness default asks for no model at all: the harness's own.
    let turn = chat.send("", "and again".into(), vec![], "claude-code:default").await.expect("the default");
    assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));
    assert_eq!(fake.seen()[2].model, "", "default means the harness picks");

    for bad in ["anthropic:", "anthropic:has space", "nonsense:default", "claude-code:quo\"te", "claude-code:semi;colon"] {
        assert!(
            matches!(chat.send("", "x".into(), vec![], bad).await, Err(Failure::Invalid(_))),
            "{bad} must be refused"
        );
        assert!(matches!(chat.set_model(bad), Err(Failure::Invalid(_))), "{bad} must be refused");
    }
}

#[tokio::test]
async fn the_catalogue_shows_a_model_choice_no_row_lists() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    chat.set_model("openai:gpt-5").expect("a model the table does not list");
    let models = chat.models().await;
    let current: Vec<&models::ChatModel> = models.iter().filter(|model| model.current).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].id, "openai:gpt-5");
    assert_eq!(current[0].kind, "api", "it takes its provider's kind");
}

// ── Regenerate (contract 1.8) ───────────────────────────────────────────────

#[tokio::test]
async fn regenerate_drops_the_last_answer_and_asks_the_same_question_again() {
    let temp = Temp::new();
    let (chat, fake) = chat(Reply::Whole("first answer".into()), env(), &temp);
    let first = chat.send("", "the question".into(), vec![], "").await.expect("a turn");
    assert!(matches!(terminal(&chat, &first).await, Signal::Done { .. }));

    let again = chat.regenerate("").await.expect("regenerate");
    assert_ne!(again, first);
    assert!(matches!(terminal(&chat, &again).await, Signal::Done { .. }));

    let history = history_json(&chat, "");
    let turns = history["turns"].as_array().expect("turns");
    assert_eq!(turns.len(), 2, "one question and the new answer");
    assert_eq!(turns[0]["text"], "the question");
    assert_eq!(turns[1]["id"], again.as_str());
    assert_eq!(turns[1]["text"], "first answer");
    assert_eq!(turns[1]["done"], true);

    // The provider was asked the same question twice; the second time the old
    // answer was gone from its own history, so the turn starts over.
    assert_eq!(fake.seen().len(), 2);
    assert_eq!(fake.seen()[1].text, "the question");
    assert!(fake.seen()[1].first);
}

#[tokio::test]
async fn regenerate_works_on_a_conversation_loaded_from_disk() {
    let temp = Temp::new();
    let (first, _) = chat(Reply::Whole("old".into()), env(), &temp);
    let turn = first.send("", "question".into(), vec![], "").await.expect("a turn");
    assert!(matches!(terminal(&first, &turn).await, Signal::Done { .. }));

    // A new daemon: the conversation comes back from its file, and the
    // regenerate must find the question there.
    let (second, fake) = chat(Reply::Whole("new".into()), env(), &temp);
    let again = second.regenerate("").await.expect("regenerate a restored conversation");
    assert!(matches!(terminal(&second, &again).await, Signal::Done { .. }));
    let history = history_json(&second, "");
    assert_eq!(history["turns"].as_array().map(Vec::len), Some(2));
    assert_eq!(history["turns"][0]["text"], "question");
    assert_eq!(history["turns"][1]["text"], "new");
    assert_eq!(fake.seen()[0].text, "question");
}

#[tokio::test]
async fn regenerate_uses_this_conversations_model_not_the_latest_choice() {
    let temp = Temp::new();
    let (chat, fake) = chat(Reply::Whole("a".into()), env(), &temp);
    let turn = chat.send("", "q".into(), vec![], "anthropic:haiku").await.expect("a turn");
    assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));
    chat.set_model("openrouter:default").expect("another model");
    let again = chat.regenerate("").await.expect("regenerate");
    assert!(matches!(terminal(&chat, &again).await, Signal::Done { .. }));
    assert_eq!(fake.seen()[1].model, "haiku", "the conversation's model, not the new choice");
}

#[tokio::test]
async fn regenerate_is_refused_while_streaming_and_without_a_question() {
    let temp = Temp::new();
    let (busy, _) = chat(Reply::Hang, env(), &temp);
    let turn = busy.send("", "hi".into(), vec![], "").await.expect("a turn");
    first_delta(&busy, &turn).await;
    match busy.regenerate("").await {
        Err(Failure::Unavailable(_)) => {}
        other => panic!("a streaming conversation must refuse Regenerate, got {other:?}"),
    }
    busy.stop(&turn).await;
    assert_eq!(terminals(&busy), 1);

    let empty = Temp::new();
    let (fresh, _) = chat(Reply::Whole("x".into()), env(), &empty);
    match fresh.regenerate("").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("nothing to regenerate must be Invalid, got {other:?}"),
    }
    match fresh.regenerate("bad/id").await {
        Err(Failure::Invalid(_)) => {}
        other => panic!("a bad conversation id must be Invalid, got {other:?}"),
    }
}

#[tokio::test]
async fn regenerate_refuses_when_the_questions_files_are_gone() {
    let temp = Temp::new();
    let file = temp.path().join("plot.png");
    std::fs::write(&file, b"png").expect("write");
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    let paths = vec![file.to_string_lossy().into_owned()];
    let turn = chat.send("", "look".into(), paths, "").await.expect("a turn");
    assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));

    std::fs::remove_file(&file).expect("remove");
    match chat.regenerate("").await {
        Err(Failure::Invalid(message)) => assert!(message.contains("cannot be read"), "{message}"),
        other => panic!("a missing attachment must be refused, got {other:?}"),
    }
    // The question is still there, with its answer: a refused regenerate
    // changes nothing.
    assert_eq!(history_json(&chat, "")["turns"].as_array().map(Vec::len), Some(2));
}

// ── Persona (contract 1.8) ──────────────────────────────────────────────────

#[tokio::test]
async fn the_persona_is_bounded_cleaned_saved_and_read_back() {
    let temp = Temp::new();
    let (chat, _) = chat(Reply::Whole("x".into()), env(), &temp);
    assert_eq!(chat.persona(), "");

    chat.set_persona("  Answer in French.\nBe brief.\u{7}  ").expect("a persona");
    let persona = "Answer in French.\nBe brief.";
    assert_eq!(chat.persona(), persona, "trimmed, and the control character is gone");

    // The model choice and the persona live in one file and must not clobber
    // each other.
    chat.set_model("openrouter:default").expect("a model");
    assert_eq!(chat.persona(), persona);
    let path = temp.path().join(".config/coucou/chat.json");
    let text = std::fs::read_to_string(&path).expect("chat.json");
    assert!(text.contains("openrouter:default"), "{text}");
    assert!(text.contains("Answer in French."), "{text}");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777, 0o600);

    match chat.set_persona(&"x".repeat(super::MAX_PERSONA + 1)) {
        Err(Failure::Invalid(_)) => {}
        other => panic!("an over-long persona must be Invalid, got {other:?}"),
    }
    assert_eq!(chat.persona(), persona, "a refused persona leaves the old one");
    // Exactly the limit is accepted.
    chat.set_persona(&"y".repeat(super::MAX_PERSONA)).expect("2000 characters");
    assert_eq!(chat.persona().chars().count(), super::MAX_PERSONA);
}

#[test]
fn a_persona_reaches_the_provider_on_the_first_question_only() {
    // The daemon hands every turn the persona and the `first` flag; the provider
    // path (`provider::with_persona`) puts it on the first question alone, and
    // `harness::system_prompt` puts it on the flag of every print-mode run.
    assert_eq!(super::provider::with_persona(true, "Be brief.", "why?".into()), "Be brief.\n\nwhy?");
    assert_eq!(super::provider::with_persona(false, "Be brief.", "why?".into()), "why?");
    assert_eq!(super::provider::with_persona(true, "  ", "why?".into()), "why?");
}

#[test]
fn a_restored_conversation_carries_the_persona_in_its_first_question() {
    // A provider's history is rebuilt from the stored turns, which hold only
    // what the user typed: without this the persona would be lost on restart.
    let mut answer = Turn::assistant("t-2".into(), "m".into());
    answer.text = "hello".into();
    answer.done = Some(true);
    let turns = vec![Turn::user("t-1".into(), "hi".into(), vec![]), answer];
    let upstream = coucou_core::chat::Chat::default();
    super::replay(&upstream, &turns, "Be brief.");
    let turn = upstream.begin("anthropic");
    assert_eq!(turn.history[0]["role"], "user");
    assert_eq!(turn.history[0]["content"], "Be brief.\n\nhi");
    assert_eq!(turn.history[1]["content"], "hello");
    assert!(!turn.first, "the replayed pair makes the next turn a continuation");
}

#[tokio::test]
async fn the_persona_is_handed_to_every_turn_with_its_first_flag() {
    let temp = Temp::new();
    let (chat, fake) = chat(Reply::Whole("x".into()), env(), &temp);
    chat.set_persona("Be brief.").expect("a persona");
    for text in ["one", "two"] {
        let turn = chat.send("", text.into(), vec![], "").await.expect("a turn");
        assert!(matches!(terminal(&chat, &turn).await, Signal::Done { .. }));
    }
    assert_eq!(fake.seen()[0].persona, "Be brief.");
    assert!(fake.seen()[0].first);
    assert_eq!(fake.seen()[1].persona, "Be brief.");
    assert!(!fake.seen()[1].first, "the provider path applies it on the first only");
}

// ── The live check (the coordinator decides whether to run it) ───────────────

#[tokio::test]
async fn live_claude_code_answers_ok() {
    if std::env::var("COUCOU_LIVE_CHAT").as_deref() != Ok("1") {
        return;
    }
    let temp = Temp::new();
    // The real home, so the harness registry and Claude Code's sign-in are the
    // user's; only the conversation is written to the throwaway directory.
    let chat = Arc::new(Chat::new(
        Arc::new(super::provider::Real),
        Arc::new(super::provider::RealEnvironment),
        Arc::new(Store::in_home(temp.path())),
        coucou_core::platform::home_dir(),
        Registry::user_path(),
        None,
    ));
    let turn = match chat.send("live", "reply with the word ok".into(), vec![], "claude-code:default").await {
        Ok(turn) => turn,
        Err(_) => {
            println!("live chat: ok came back: false");
            return;
        }
    };
    for _ in 0..900 {
        if let Some(signal) = chat
            .recorded()
            .into_iter()
            .find(|signal| terminal_of(signal) == Some(turn.as_str()))
        {
            let ok = match signal {
                Signal::Done { json, .. } => serde_json::from_str::<Value>(&json)
                    .ok()
                    .and_then(|value| value["text"].as_str().map(|text| text.to_lowercase().contains("ok")))
                    .unwrap_or(false),
                _ => false,
            };
            println!("live chat: ok came back: {ok}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!("live chat: ok came back: false");
}
