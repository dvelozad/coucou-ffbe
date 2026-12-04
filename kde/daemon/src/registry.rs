//! The session registry: every session on every machine, merged from the hook
//! relay, herdr and transcripts (DESIGN.md 5.1). The JSON it produces is the
//! contract's Session and SessionsSnapshot (kde/dbus/CONTRACT.md).
//!
//! Feeds call `apply`; the bus layer reads `snapshot`/`get` and forwards the
//! `Change`s from `subscribe`. Nothing here talks to the outside world.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;

pub const MAX_STEPS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Idle,
    Working,
    Blocked,
    Done,
    Error,
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockedOn {
    Approval,
    Question,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaneRef {
    pub id: String,
    pub workspace: String,
    pub tab: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub at: String,
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub machine: String,
    pub harness: String,
    pub harness_label: String,
    pub kind: String,
    pub native_id: Option<String>,
    pub pane: Option<PaneRef>,
    pub project: Option<String>,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub model: Option<String>,
    pub state: State,
    pub blocked_on: Option<BlockedOn>,
    pub seen: bool,
    pub started_at: Option<String>,
    pub last_activity: Option<String>,
    pub steps: Vec<Step>,
    pub diffs: Vec<Value>,
    pub usage: Option<Value>,
    pub unit: Option<String>,
    pub sources: Vec<String>,
    /// The session's task list in short ({ done, total, active }), when it keeps one.
    #[serde(default)]
    pub tasks: Option<Value>,
}

impl Session {
    pub fn new(machine: &str, harness: &str, kind: &str, key: &str) -> Self {
        Session {
            id: session_id(machine, harness, key),
            machine: machine.into(),
            harness: harness.into(),
            harness_label: harness.into(),
            kind: kind.into(),
            native_id: None,
            pane: None,
            project: None,
            title: None,
            cwd: None,
            model: None,
            state: State::Idle,
            blocked_on: None,
            seen: true,
            started_at: None,
            last_activity: None,
            steps: Vec::new(),
            diffs: Vec::new(),
            usage: None,
            unit: None,
            sources: Vec::new(),
            tasks: None,
        }
    }

    pub fn add_source(&mut self, source: &str) {
        if !self.sources.iter().any(|s| s == source) {
            self.sources.push(source.into());
        }
    }

    pub fn push_step(&mut self, step: Step) {
        self.steps.push(step);
        if self.steps.len() > MAX_STEPS {
            let extra = self.steps.len() - MAX_STEPS;
            self.steps.drain(..extra);
        }
    }
}

/// `<machine>/<harness>/<key>`: the key is the native session id, or
/// `pane:<pane id>` until it is known (CONTRACT.md, Identifiers).
pub fn session_id(machine: &str, harness: &str, key: &str) -> String {
    format!("{machine}/{harness}/{key}")
}

/// Machines and their herdr workspaces, as the contract's Machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    pub id: String,
    pub label: String,
    pub reachable: bool,
    pub last_seen: Option<String>,
    pub remote: bool,
    pub workspaces: Vec<Value>,
}

/// An in-place change to one session.
pub type Edit = Box<dyn FnOnce(&mut Session) + Send>;

/// What a feed asks the registry to do.
pub enum Update {
    /// Insert or replace a session as a whole.
    Upsert(Session),
    /// Change an existing session in place; ignored if it does not exist.
    Edit(String, Edit),
    /// A provisional id (`pane:…`) became a native one: move it.
    Rename { from: String, to: String },
    Remove(String),
    /// Replace one machine's description (workspaces, reachability).
    Machine(Machine),
    /// The pending requests changed (owned by approvals): full list as JSON.
    Pending(Vec<Value>),
}

/// What the bus layer forwards as signals.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Changed(String, Value),
    Removed(String),
    Topology(u64),
}

pub struct Registry {
    inner: Mutex<Inner>,
    tx: broadcast::Sender<Change>,
}

#[derive(Default)]
struct Inner {
    revision: u64,
    sessions: BTreeMap<String, Session>,
    machines: BTreeMap<String, Machine>,
    pending: Vec<Value>,
}

impl Default for Registry {
    fn default() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Registry { inner: Mutex::default(), tx }
    }
}

impl Registry {
    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.tx.subscribe()
    }

    pub fn apply(&self, update: Update) {
        let mut changes = Vec::new();
        {
            let mut inner = self.inner.lock().unwrap();
            match update {
                Update::Upsert(mut session) => {
                    let id = session.id.clone();
                    // A feed that replaces a session knows nothing of its task
                    // list: what the daemon learnt from its screen is kept.
                    if session.tasks.is_none() {
                        session.tasks = inner.sessions.get(&id).and_then(|old| old.tasks.clone());
                    }
                    if inner.sessions.get(&id) != Some(&session) {
                        changes.push(Change::Changed(id.clone(), to_json(&session)));
                        inner.sessions.insert(id, session);
                    }
                }
                Update::Edit(id, edit) => {
                    if let Some(session) = inner.sessions.get_mut(&id) {
                        let before = session.clone();
                        edit(session);
                        if *session != before {
                            changes.push(Change::Changed(id, to_json(session)));
                        }
                    }
                }
                Update::Rename { from, to } => {
                    if let Some(mut session) = inner.sessions.remove(&from) {
                        session.id = to.clone();
                        changes.push(Change::Removed(from));
                        changes.push(Change::Changed(to.clone(), to_json(&session)));
                        inner.sessions.insert(to, session);
                    }
                }
                Update::Remove(id) => {
                    if inner.sessions.remove(&id).is_some() {
                        changes.push(Change::Removed(id));
                    }
                }
                Update::Machine(machine) => {
                    if inner.machines.get(&machine.id) != Some(&machine) {
                        inner.machines.insert(machine.id.clone(), machine);
                        inner.revision += 1;
                        changes.push(Change::Topology(inner.revision));
                    }
                }
                Update::Pending(list) => {
                    inner.pending = list;
                }
            }
        }
        for change in changes {
            let _ = self.tx.send(change);
        }
    }

    pub fn get(&self, id: &str) -> Option<Session> {
        self.inner.lock().unwrap().sessions.get(id).cloned()
    }

    /// Every session, for feeds that reconcile (for example herdr after a
    /// reconnect: anything it no longer sees is gone).
    pub fn sessions(&self) -> Vec<Session> {
        self.inner.lock().unwrap().sessions.values().cloned().collect()
    }

    /// The session in a given pane of a given machine, if any.
    pub fn by_pane(&self, machine: &str, pane: &str) -> Option<Session> {
        let inner = self.inner.lock().unwrap();
        inner
            .sessions
            .values()
            .find(|s| s.machine == machine && s.pane.as_ref().is_some_and(|p| p.id == pane))
            .cloned()
    }

    /// A SessionsSnapshot (CONTRACT.md).
    pub fn snapshot(&self) -> Value {
        let inner = self.inner.lock().unwrap();
        json!({
            "contract": crate::CONTRACT,
            "revision": inner.revision,
            "machines": inner.machines.values().collect::<Vec<_>>(),
            "projects": crate::storage::current().map(|s| serde_json::to_value(s.projects()).unwrap_or(Value::Null)).unwrap_or_else(|| json!([])),
            "sessions": inner.sessions.values().collect::<Vec<_>>(),
            "pending": inner.pending,
        })
    }
}

fn to_json(session: &Session) -> Value {
    serde_json::to_value(session).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_matches_the_contract_names() {
        let mut s = Session::new("local", "claude", "claude", "abc");
        s.state = State::Blocked;
        s.blocked_on = Some(BlockedOn::Approval);
        let v = to_json(&s);
        assert_eq!(v["id"], "local/claude/abc");
        assert_eq!(v["harnessLabel"], "claude");
        assert_eq!(v["state"], "blocked");
        assert_eq!(v["blockedOn"], "approval");
        assert!(v.get("lastActivity").is_some());
    }

    #[test]
    fn a_replaced_session_keeps_its_task_progress() {
        let r = Registry::default();
        let s = Session::new("local", "claude", "claude", "abc");
        r.apply(Update::Upsert(s.clone()));
        r.apply(Update::Edit(s.id.clone(), Box::new(|s| s.tasks = Some(serde_json::json!({"done": 1, "total": 3})))));
        r.apply(Update::Upsert(s.clone()));
        assert_eq!(r.get(&s.id).unwrap().tasks, Some(serde_json::json!({"done": 1, "total": 3})));
    }

    #[test]
    fn changes_are_signalled_once_and_only_when_something_changed() {
        let r = Registry::default();
        let mut rx = r.subscribe();
        let s = Session::new("local", "codex", "codex", "pane:w1:p1");
        r.apply(Update::Upsert(s.clone()));
        r.apply(Update::Upsert(s.clone()));
        assert!(matches!(rx.try_recv(), Ok(Change::Changed(..))));
        assert!(rx.try_recv().is_err(), "an identical upsert is not a change");
        r.apply(Update::Rename { from: s.id.clone(), to: session_id("local", "codex", "n1") });
        assert_eq!(rx.try_recv().unwrap(), Change::Removed(s.id.clone()));
        assert!(matches!(rx.try_recv(), Ok(Change::Changed(id, _)) if id == "local/codex/n1"));
        r.apply(Update::Edit("local/codex/n1".into(), Box::new(|s| s.state = State::Working)));
        assert!(matches!(rx.try_recv(), Ok(Change::Changed(_, v)) if v["state"] == "working"));
    }
}
