//! `org.coucou.Sessions1` (kde/dbus/org.coucou.Sessions1.xml): reads come from
//! the registry, actions go to herdr — the socket API locally, the command line
//! for a remote machine (spike 2 §4). Signals are the registry's changes.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};
use zbus::object_server::SignalEmitter;

use super::cli::Cli;
use super::client::{Client, Error as HerdrError};
use super::link::LOCAL;
use super::variant;
use crate::registry::{Registry, Update};

/// The contract's errors (kde/dbus/CONTRACT.md). The message is for the caller,
/// never for the daemon's log.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
    Stale(String),
}

impl From<HerdrError> for Failure {
    fn from(error: HerdrError) -> Self {
        match error {
            HerdrError::Herdr {
                ref code,
                ref message,
            } => match code.as_str() {
                "pane_not_found" | "agent_not_found" | "not_found" => {
                    Failure::NotFound(message.clone())
                }
                "invalid_request" | "invalid_key" | "unknown_key" => {
                    Failure::Invalid(message.clone())
                }
                _ => Failure::Unavailable(error.to_string()),
            },
            other => Failure::Unavailable(other.to_string()),
        }
    }
}

pub struct Sessions {
    registry: Arc<Registry>,
    client: Client,
    cli: Cli,
}

impl Sessions {
    pub fn new(registry: Arc<Registry>, client: Client, cli: Cli) -> Self {
        Sessions {
            registry,
            client,
            cli,
        }
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        Ok(self.client.call(method, params).await?)
    }

    fn target(&self, session: &str) -> Result<(String, String), Failure> {
        let session = self
            .registry
            .get(session)
            .ok_or_else(|| Failure::NotFound("no such session".into()))?;
        let pane = session
            .pane
            .ok_or_else(|| Failure::Invalid("the session has no herdr pane".into()))?;
        Ok((session.machine, pane.id))
    }

    async fn local_send_text(&self, pane: &str, text: &str) -> Result<(), Failure> {
        self.call("pane.send_text", json!({"pane_id": pane, "text": text}))
            .await?;
        Ok(())
    }

    /// `pane.send_keys` validates every key before writing any byte; the daemon
    /// only ever sends the contract's short list.
    async fn local_send_keys(&self, pane: &str, keys: &[String]) -> Result<(), Failure> {
        self.call("pane.send_keys", json!({"pane_id": pane, "keys": keys}))
            .await?;
        Ok(())
    }

    async fn remote(&self, machine: &str, args: &[String]) -> Result<String, Failure> {
        Ok(self.cli.machine_action(machine, args).await?)
    }

    /// The conversation from the harness's files, or `none()`.
    async fn from_files(&self, id: &str, session: &crate::registry::Session, limit: usize) -> Value {
        let (Some(native), Some(home)) = (session.native_id.clone(), std::env::var_os("HOME")) else {
            return crate::transcript::none();
        };
        let home = std::path::PathBuf::from(home);
        let local = session.machine == LOCAL;
        let cwd = session.cwd.clone();
        match (session.kind.as_str(), local) {
            ("claude", true) => tokio::task::spawn_blocking(move || {
                let roots = crate::transcript::roots(&home);
                match crate::transcript::find(&roots, &native) {
                    Some(path) => crate::transcript::read(&path, limit, cwd.as_deref()),
                    None => crate::transcript::none(),
                }
            })
            .await
            .unwrap_or_else(|_| crate::transcript::none()),
            ("claude", false) => {
                // The machine's ssh target is the one herdr itself uses.
                let target = match self.cli.machine_list().await {
                    Ok(profiles) => profiles
                        .into_iter()
                        .find(|profile| profile.label == session.machine && profile.enabled)
                        .map(|profile| profile.target),
                    Err(_) => None,
                };
                let Some(target) = target.filter(|target| !target.is_empty()) else {
                    return crate::transcript::none();
                };
                match crate::remote::claude_tail(&target, id, &native).await {
                    Some(text) => tokio::task::spawn_blocking(move || {
                        crate::transcript::read_text(&text, limit, cwd.as_deref())
                    })
                    .await
                    .unwrap_or_else(|_| crate::transcript::none()),
                    None => crate::transcript::none(),
                }
            }
            ("codex", true) => tokio::task::spawn_blocking(move || {
                match crate::codex::find(&home.join(".codex/sessions"), &native) {
                    Some(path) => crate::codex::read(&path, limit),
                    None => crate::transcript::none(),
                }
            })
            .await
            .unwrap_or_else(|_| crate::transcript::none()),
            ("opencode", true) => {
                // Its conversation is read from its screen; its task list from its database.
                let mut value = crate::transcript::none();
                if let Some(tasks) = crate::codex::opencode_tasks(&home, &native).await {
                    value["tasks"] = tasks;
                }
                value
            }
            _ => crate::transcript::none(),
        }
    }

    async fn screen_text(&self, session: &str, lines: u32) -> Result<String, Failure> {
        let (machine, pane) = self.target(session)?;
        let lines = lines.clamp(1, 2000);
        if machine == LOCAL {
            let result = self
                .call(
                    "pane.read",
                    json!({"pane_id": pane, "source": "recent", "lines": lines,
                           "strip_ansi": true}),
                )
                .await?;
            Ok(result
                .get("read")
                .and_then(|read| read.get("text"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string())
        } else {
            self.remote(
                &machine,
                &[
                    "pane".into(),
                    "read".into(),
                    pane,
                    "--source".into(),
                    "recent".into(),
                    "--lines".into(),
                    lines.to_string(),
                ],
            )
            .await
        }
    }
}

#[zbus::interface(name = "org.coucou.Sessions1")]
impl Sessions {
    async fn snapshot(&self) -> String {
        self.registry.snapshot().to_string()
    }

    async fn get(&self, session: String) -> Result<String, Failure> {
        let session = self
            .registry
            .get(&session)
            .ok_or_else(|| Failure::NotFound("no such session".into()))?;
        serde_json::to_string(&session)
            .map_err(|_| Failure::Unavailable("cannot serialise the session".into()))
    }

    /// The conversation and the session's parts (contract 1.2 to 1.5): from the
    /// harness's own files when they can be read (here, or over ssh for a
    /// Claude session on another machine), otherwise from its screen; what it
    /// is doing and its status lines always from the screen.
    async fn transcript(&self, session: String, limit: u32) -> Result<String, Failure> {
        let id = session;
        let session = self
            .registry
            .get(&id)
            .ok_or_else(|| Failure::NotFound("no such session".into()))?;
        let limit = limit.clamp(1, 400) as usize;
        let kind = session.kind.clone();
        let has_pane = session.pane.is_some();
        // Its files and its screen at the same time: on another machine each takes a while.
        let (mut value, screen) = tokio::join!(self.from_files(&id, &session, limit), async {
            if has_pane {
                self.screen_text(&id, 160).await.ok()
            } else {
                None
            }
        });
        {
            if let Some(text) = screen {
                let view = crate::screen::parse(&kind, &text);
                // The user's own status line can carry Claude's plan when the
                // status-line relay is not installed (usage/mod.rs).
                crate::usage::note_screen_status(&view.status).await;
                if value["source"] == "none" && !view.items.is_empty() {
                    let skip = view.items.len().saturating_sub(limit);
                    value["source"] = json!("screen");
                    value["items"] = json!(view.items[skip..]);
                }
                // The harness's own task panel, when it shows one, is the truth.
                if !view.tasks.is_null() {
                    value["tasks"] = view.tasks;
                }
                value["activity"] = view.activity;
                value["status"] = view.status;
                value["draft"] = json!(view.draft);
            }
        }
        // What its files say about the context, when its screen does not.
        if let Some(pct) = value.get("contextPct").cloned() {
            if value["status"].get("contextPct").is_none() {
                if !value["status"].is_object() {
                    value["status"] = json!({});
                }
                value["status"]["contextPct"] = pct;
            }
        }
        remember_tasks(&self.registry, &id, value.get("tasks"));
        Ok(value.to_string())
    }

    async fn read_screen(&self, session: String, lines: u32) -> Result<String, Failure> {
        self.screen_text(&session, lines).await
    }

    async fn focus(&self, session: String) -> Result<(), Failure> {
        let (machine, pane) = self.target(&session)?;
        if machine == LOCAL {
            self.call("pane.focus", json!({"pane_id": pane})).await?;
        } else {
            // `pane focus` on the command line is directional only; the agent
            // surface takes the pane id and focuses it (every herdr session
            // has an agent).
            self.remote(&machine, &["agent".into(), "focus".into(), pane])
                .await?;
        }
        Ok(())
    }

    async fn reply(
        &self,
        session: String,
        text: String,
        submit: bool,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<(), Failure> {
        if !crate::caller::allowed(&header, "Sessions1").await {
            return Err(Failure::Refused("caller is not a Coucou UI".into()));
        }
        let (machine, pane) = self.target(&session)?;
        if machine == LOCAL {
            self.local_send_text(&pane, &text).await?;
            if submit {
                self.local_send_keys(&pane, &["enter".to_string()]).await?;
            }
        } else {
            self.remote(
                &machine,
                &["pane".into(), "send-text".into(), pane.clone(), text],
            )
            .await?;
            if submit {
                self.remote(
                    &machine,
                    &["pane".into(), "send-keys".into(), pane, "enter".into()],
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn send_keys(
        &self,
        session: String,
        keys: Vec<String>,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<(), Failure> {
        if !crate::caller::allowed(&header, "Sessions1").await {
            return Err(Failure::Refused("caller is not a Coucou UI".into()));
        }
        let keys = allowed_keys(&keys)?;
        let (machine, pane) = self.target(&session)?;
        if machine == LOCAL {
            self.local_send_keys(&pane, &keys).await?;
        } else {
            let mut args = vec!["pane".to_string(), "send-keys".to_string(), pane];
            args.extend(keys);
            self.remote(&machine, &args).await?;
        }
        Ok(())
    }

    async fn drop_files(
        &self,
        session: String,
        paths: Vec<String>,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<(), Failure> {
        if !crate::caller::allowed(&header, "Sessions1").await {
            return Err(Failure::Refused("caller is not a Coucou UI".into()));
        }
        if paths.is_empty() {
            return Err(Failure::Invalid("no files".into()));
        }
        // Pasted into the prompt, not submitted: the user still presses Enter.
        let text = format!("{} ", paths.join(" "));
        let (machine, pane) = self.target(&session)?;
        if machine == LOCAL {
            self.local_send_text(&pane, &text).await?;
        } else {
            self.remote(&machine, &["pane".into(), "send-text".into(), pane, text])
                .await?;
        }
        Ok(())
    }

    async fn launch(
        &self,
        request: String,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Failure> {
        if !crate::caller::allowed(&header, "Sessions1").await {
            return Err(Failure::Refused("caller is not a Coucou UI".into()));
        }
        let request: LaunchRequest = serde_json::from_str(&request)
            .map_err(|_| Failure::Invalid("launch request is not JSON".into()))?;
        // The harness's own command (a wrapper such as fcc-claude is not what
        // herdr would start for its kind), from the registry.
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let harnesses = crate::harnesses::registry::Registry::load(&home, &home.join(".config/coucou/harnesses.toml"));
        let entry = harnesses
            .get(&request.harness)
            .ok_or_else(|| Failure::Invalid("unknown harness".into()))?;
        let mut command: Vec<String> = entry.launch.clone();
        if command.is_empty() {
            return Err(Failure::Invalid("this harness has no launch command".into()));
        }
        if let Some(model) = request.model.as_deref().map(str::trim).filter(|model| !model.is_empty()) {
            if !valid_model(model) {
                return Err(Failure::Invalid("that is not a model name".into()));
            }
            if matches!(entry.kind.as_str(), "claude" | "codex" | "opencode") {
                command.push("--model".into());
                command.push(model.to_string());
            }
        }
        let line = command.iter().map(|word| shell_quote(word)).collect::<Vec<_>>().join(" ");

        let machine = request.machine.as_deref().filter(|machine| *machine != LOCAL).map(str::to_string);
        let cwd = request.cwd.clone().filter(|cwd| cwd.starts_with('/') || cwd.starts_with('~'));
        let far = machine.as_deref();

        // A pane to run it in: beside the panes of the space that was chosen,
        // or the first pane of a new space named after the folder.
        let pane = match request.workspace.as_deref().filter(|workspace| !workspace.is_empty()) {
            Some(workspace) => {
                let panes = self.cli.action_json(far, &["pane", "list", "--workspace", workspace]).await?;
                let first = panes
                    .pointer("/result/panes/0/pane_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Failure::NotFound("that space has no pane".into()))?
                    .to_string();
                let mut args = vec!["pane", "split", first.as_str(), "--direction", "right", "--no-focus"];
                if let Some(cwd) = cwd.as_deref() {
                    args.extend(["--cwd", cwd]);
                }
                let split = self.cli.action_json(far, &args).await?;
                split
                    .pointer("/result/pane/pane_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Failure::Unavailable("herdr did not return the new pane".into()))?
                    .to_string()
            }
            None => {
                let label = space_label(request.name.as_deref(), cwd.as_deref());
                let mut args = vec!["workspace", "create", "--label", label.as_str(), "--no-focus"];
                if let Some(cwd) = cwd.as_deref() {
                    args.extend(["--cwd", cwd]);
                }
                let made = self.cli.action_json(far, &args).await?;
                made.pointer("/result/root_pane/pane_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Failure::Unavailable("herdr did not return the new space".into()))?
                    .to_string()
            }
        };

        self.cli.action_json(far, &["pane", "run", pane.as_str(), line.as_str()]).await?;

        // The first prompt goes in once herdr sees the agent ready in that pane.
        // The launch itself has succeeded by now; a prompt that cannot be
        // delivered leaves a session the user can type into.
        if let Some(prompt) = request.prompt.filter(|prompt| !prompt.trim().is_empty()) {
            let cli = self.cli.clone();
            tokio::spawn(async move {
                let far = machine.as_deref();
                for _ in 0..30 {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    let Ok(list) = cli.action_json(far, &["agent", "list"]).await else {
                        continue;
                    };
                    let ready = list
                        .pointer("/result/agents")
                        .and_then(Value::as_array)
                        .is_some_and(|agents| {
                            agents.iter().any(|agent| {
                                agent["pane_id"].as_str() == Some(pane.as_str())
                                    && matches!(agent["agent_status"].as_str(), Some("idle") | Some("done"))
                            })
                        });
                    if ready {
                        let _ = cli.action_json(far, &["agent", "prompt", pane.as_str(), prompt.as_str()]).await;
                        return;
                    }
                }
            });
        }
        // The native session id is only known once herdr detects the session;
        // the contract allows "" until then.
        Ok(String::new())
    }

    async fn resume(
        &self,
        _history_id: String,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Failure> {
        if !crate::caller::allowed(&header, "Sessions1").await {
            return Err(Failure::Refused("caller is not a Coucou UI".into()));
        }
        Err(Failure::Unavailable(
            "history and resume arrive in a later phase".into(),
        ))
    }

    async fn history(&self, _query: String, _limit: u32) -> Result<String, Failure> {
        Err(Failure::Unavailable(
            "history and resume arrive in a later phase".into(),
        ))
    }

    async fn mark_seen(&self, session: String) -> Result<(), Failure> {
        if self.registry.get(&session).is_none() {
            return Err(Failure::NotFound("no such session".into()));
        }
        self.registry.apply(Update::Edit(
            session,
            Box::new(|session| session.seen = true),
        ));
        Ok(())
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, session: &str, json: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn removed(emitter: &SignalEmitter<'_>, session: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn topology_changed(emitter: &SignalEmitter<'_>, revision: u64) -> zbus::Result<()>;
}

/// Every caller is accepted until the coordinator wires the real check
/// (CONTRACT.md, Caller check: /proc/<pid>/exe of the bus connection's pid must
/// be plasmashell or Coucou's own binary).
///
/// TODO(coordinator): implement the allow-list here; all sensitive methods
/// already route through this one function.

/// The contract's key list: up down left right enter esc tab y n 1-9.
fn allowed_keys(keys: &[String]) -> Result<Vec<String>, Failure> {
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let key = key.trim().to_ascii_lowercase();
        if is_allowed_key(&key) {
            out.push(key);
        } else {
            return Err(Failure::Invalid("key is not in the allowed list".into()));
        }
    }
    if out.is_empty() {
        return Err(Failure::Invalid("no keys".into()));
    }
    Ok(out)
}

fn is_allowed_key(key: &str) -> bool {
    matches!(
        key,
        "up" | "down" | "left" | "right" | "enter" | "esc" | "tab" | "y" | "n"
    ) || (key.len() == 1 && matches!(key.as_bytes()[0], b'1'..=b'9'))
}

/// A herdr agent name: `[a-z][a-z0-9_-]{0,31}`, unique among live agents. The
/// launch name is used when it fits; otherwise one is derived from the harness.
fn agent_name(hint: Option<&str>, harness: &str) -> String {
    if let Some(name) = hint.and_then(sanitize_name) {
        return name;
    }
    let base = sanitize_name(harness).unwrap_or_else(|| "coucou".into());
    let suffix = unique_suffix();
    let room = 31usize.saturating_sub(suffix.len() + 1);
    let mut base: String = base.chars().take(room).collect();
    if base.is_empty() {
        base.push('c');
    }
    format!("{base}-{suffix}")
}

fn sanitize_name(raw: &str) -> Option<String> {
    let mut name = String::new();
    for character in raw.chars() {
        let character = character.to_ascii_lowercase();
        if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
            name.push(character);
        }
    }
    if name.is_empty() {
        return None;
    }
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        name.insert(0, 'a');
    }
    name.truncate(32);
    Some(name)
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos())
        .unwrap_or(0);
    format!("{:06x}", (nanos ^ std::process::id()) & 0xff_ffff)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchRequest {
    harness: String,
    #[serde(default)]
    machine: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    workspace: Option<String>,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    name: Option<String>,
    /// Passed to the harness as `--model` (Claude Code and its wrappers, Codex, OpenCode).
    #[serde(default)]
    model: Option<String>,
}

fn valid_model(model: &str) -> bool {
    model.len() <= 100 && model.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-' | '[' | ']'))
}

/// A word made safe for the shell the pane runs.
fn shell_quote(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-' | '=' | '~')) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// A new space's name: what was asked for, else the folder's own name.
fn space_label(hint: Option<&str>, cwd: Option<&str>) -> String {
    let raw = hint
        .filter(|hint| !hint.trim().is_empty())
        .or_else(|| cwd.and_then(|cwd| cwd.trim_end_matches('/').rsplit('/').next()).filter(|name| !name.is_empty()))
        .unwrap_or("COUCOU");
    let label: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).take(32).collect();
    if label.is_empty() { "COUCOU".into() } else { label.to_uppercase() }
}

/// Forwards registry changes as the interface's signals. A lagged subscriber
/// gets a topology change instead, which makes UIs take a fresh snapshot.
pub fn forward_signals(registry: Arc<Registry>, connection: zbus::Connection) {
    tokio::spawn(async move {
        let Ok(emitter) = SignalEmitter::new(&connection, crate::OBJECT_PATH) else {
            eprintln!("coucoud: sessions signals disabled: bad object path");
            return;
        };
        let mut changes = registry.subscribe();
        loop {
            match changes.recv().await {
                Ok(crate::registry::Change::Changed(id, value)) => {
                    let json = value.to_string();
                    let _ = Sessions::changed(&emitter, &id, &json).await;
                }
                Ok(crate::registry::Change::Removed(id)) => {
                    let _ = Sessions::removed(&emitter, &id).await;
                }
                Ok(crate::registry::Change::Topology(revision)) => {
                    let _ = Sessions::topology_changed(&emitter, revision).await;
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(dropped)) => {
                    eprintln!("coucoud: session signals fell behind by {dropped}");
                    let _ = Sessions::topology_changed(&emitter, 0).await;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_contract_keys_are_accepted() {
        for key in [
            "up", "down", "left", "right", "enter", "esc", "tab", "y", "n", "1", "9",
        ] {
            assert!(is_allowed_key(key), "{key}");
        }
        for key in ["", "ctrl+c", "space", "0", "shift", "a", "escape"] {
            assert!(!is_allowed_key(key), "{key}");
        }
        let keys = allowed_keys(&["ESC".into(), "Enter".into(), "2".into()]).expect("allowed");
        assert_eq!(keys, vec!["esc".to_string(), "enter".into(), "2".into()]);
        assert!(allowed_keys(&["ctrl+c".into()]).is_err());
        assert!(allowed_keys(&[]).is_err());
    }

    #[test]
    fn launch_words_are_safe() {
        assert_eq!(shell_quote("fcc-claude"), "fcc-claude");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert!(valid_model("claude-opus-5-5[1m]"));
        assert!(valid_model("provider/deepseek-v4.1"));
        assert!(!valid_model("x; rm -rf ~"));
        assert_eq!(space_label(None, Some("/data/projects/veci-bath/")), "VECI-BATH");
        assert_eq!(space_label(Some("My Space!"), None), "MYSPACE");
        assert_eq!(space_label(None, None), "COUCOU");
    }

    #[test]
    fn agent_names_fit_herdrs_rule() {
        assert_eq!(agent_name(Some("reviewer"), "claude"), "reviewer");
        assert_eq!(agent_name(Some("Reviewer 2"), "claude"), "reviewer2");
        assert_eq!(agent_name(Some("2fast"), "claude"), "a2fast");
        assert_eq!(agent_name(Some(""), "claude").len() <= 32, true);
        let generated = agent_name(None, "fcc-claude");
        assert!(generated.starts_with("fcc-claude-"));
        assert!(generated.len() <= 32);
        assert!(generated.starts_with(|c: char| c.is_ascii_lowercase()));
        let long = agent_name(None, "a-very-long-harness-identifier-that-keeps-going");
        assert!(long.len() <= 32);
    }

    #[test]
    fn launch_requests_parse_into_the_contract_shape() {
        let request: LaunchRequest = serde_json::from_str(
            r#"{"harness":"fcc-claude","machine":"local","cwd":"/tmp/work",
                "workspace":"w1","worktree":null,"prompt":"Run the tests","name":null}"#,
        )
        .expect("contract example");
        assert_eq!(request.harness, "fcc-claude");
        assert_eq!(request.machine.as_deref(), Some("local"));
        assert_eq!(request.workspace.as_deref(), Some("w1"));
        assert_eq!(variant::kind_of(&request.harness), "claude");
        assert!(serde_json::from_str::<LaunchRequest>("not json").is_err());
    }

    #[test]
    fn herdr_errors_map_to_the_contracts_error_names() {
        let not_found: Failure = HerdrError::Herdr {
            code: "pane_not_found".into(),
            message: "x".into(),
        }
        .into();
        assert!(matches!(not_found, Failure::NotFound(_)));
        let invalid: Failure = HerdrError::Herdr {
            code: "invalid_request".into(),
            message: "x".into(),
        }
        .into();
        assert!(matches!(invalid, Failure::Invalid(_)));
        let down: Failure = HerdrError::Closed.into();
        assert!(matches!(down, Failure::Unavailable(_)));
    }
}


/// The task list in short, kept on the session so a list of sessions can show
/// progress without reading every conversation.
fn remember_tasks(registry: &Arc<Registry>, id: &str, tasks: Option<&Value>) {
    let short = tasks.filter(|tasks| tasks["total"].as_u64().unwrap_or(0) > 0).map(|tasks| {
        let active = tasks["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["status"] == "active"))
            .and_then(|item| item["text"].as_str())
            .unwrap_or("");
        json!({ "done": tasks["done"], "total": tasks["total"], "active": active })
    });
    if registry.get(id).is_some_and(|session| session.tasks == short) {
        return;
    }
    registry.apply(Update::Edit(id.to_string(), Box::new(move |session| session.tasks = short)));
}

/// Now and then, look at the screens of the sessions that are at work and keep
/// their task progress: all of this machine's, a few of the others'.
pub async fn sweep(registry: Arc<Registry>, client: Client, cli: Cli) {
    let mut round: u64 = 0;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(if round == 0 { 12 } else { 30 })).await;
        round += 1;
        let mut far = 0;
        // The ones at work first: they are the ones whose list moves.
        let mut sessions = registry.sessions();
        sessions.sort_by_key(|session| !matches!(session.state, crate::registry::State::Working | crate::registry::State::Blocked));
        for session in sessions {
            let Some(pane) = session.pane.as_ref() else {
                continue;
            };
            if session.kind != "claude" || matches!(session.state, crate::registry::State::Gone) {
                continue;
            }
            let text = if session.machine == LOCAL {
                client
                    .call("pane.read", json!({"pane_id": pane.id, "source": "recent", "lines": 60, "strip_ansi": true}))
                    .await
                    .ok()
                    .and_then(|result| result.pointer("/read/text").and_then(Value::as_str).map(str::to_string))
            } else {
                // Another machine costs a command each: every third round, the first few.
                if round % 3 != 1 || far >= 12 {
                    continue;
                }
                far += 1;
                let args = ["pane", "read", pane.id.as_str(), "--source", "recent", "--lines", "60"].map(String::from);
                cli.machine_action(&session.machine, &args).await.ok()
            };
            if let Some(text) = text {
                let view = crate::screen::parse(&session.kind, &text);
                // The same reading as the session page: a status line is live.
                crate::usage::note_screen_status(&view.status).await;
                // A screen that shows no panel says nothing about the tasks: keep what is known.
                if !view.tasks.is_null() {
                    remember_tasks(&registry, &session.id, Some(&view.tasks));
                }
            }
        }
    }
}
