//! The parts of herdr's `session.snapshot` and event payloads the registry
//! needs (kde/spikes/2-herdr-events/schema.json, protocol 22). Unknown fields
//! are ignored and missing ones default, so a newer herdr keeps working for
//! everything that did not change shape.

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub version: Option<String>,
    pub protocol: Option<u32>,
    pub workspaces: Vec<Workspace>,
    pub tabs: Vec<Tab>,
    pub panes: Vec<Pane>,
}

impl Snapshot {
    pub fn from_value(value: Value) -> Result<Snapshot, serde_json::Error> {
        serde_json::from_value(value)
    }

    #[cfg(test)]
    pub fn pane_count_with_agent(&self) -> usize {
        self.panes.iter().filter(|p| p.agent.is_some()).count()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub workspace_id: String,
    pub number: u32,
    pub label: String,
    pub focused: bool,
    pub pane_count: u32,
    pub tab_count: u32,
    pub active_tab_id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Tab {
    pub tab_id: String,
    pub workspace_id: String,
    pub number: u32,
    pub label: String,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Pane {
    pub pane_id: String,
    pub terminal_id: Option<String>,
    pub workspace_id: String,
    pub tab_id: String,
    pub focused: bool,
    pub cwd: Option<String>,
    pub foreground_cwd: Option<String>,
    pub label: Option<String>,
    pub agent: Option<String>,
    pub agent_status: Option<String>,
    pub agent_session: Option<AgentSession>,
    pub revision: u64,
    pub title: Option<String>,
    pub terminal_title: Option<String>,
    pub terminal_title_stripped: Option<String>,
}

impl Pane {
    /// The working directory the agent was started in; herdr keeps the shell's
    /// `cwd` and the foreground process's apart.
    pub fn effective_cwd(&self) -> Option<String> {
        non_empty(&self.cwd).or_else(|| non_empty(&self.foreground_cwd))
    }

    /// The terminal title, unadorned: `terminal_title_stripped` drops the
    /// status glyph herdr's own detection uses.
    pub fn title_text(&self) -> Option<String> {
        non_empty(&self.terminal_title_stripped)
            .or_else(|| non_empty(&self.terminal_title))
            .or_else(|| non_empty(&self.title))
    }
}

/// `agent_session.value` is herdr's native session id (a transcript id or its
/// path); it is what the contract calls the session's native id.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AgentSession {
    pub source: String,
    pub agent: String,
    pub kind: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProcessInfo {
    pub pane_id: String,
    pub shell_pid: Option<u32>,
    pub foreground_process_group_id: Option<u32>,
    pub foreground_processes: Vec<Process>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub argv: Option<Vec<String>>,
    pub argv0: Option<String>,
    pub cmdline: Option<String>,
    pub cwd: Option<String>,
}

impl Process {
    /// `argv0` when herdr resolved it, else the first `argv` element.
    pub fn argv0(&self) -> Option<String> {
        non_empty(&self.argv0).or_else(|| {
            self.argv
                .as_ref()
                .and_then(|argv| argv.first().cloned())
                .and_then(|a| non_empty(&Some(a)))
        })
    }
}

fn non_empty(value: &Option<String>) -> Option<String> {
    value.as_ref().filter(|s| !s.is_empty()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimal_snapshot_keeps_its_panes_and_ignores_unknown_fields() {
        let snapshot = Snapshot::from_value(serde_json::json!({
            "version": "0.9.5",
            "protocol": 22,
            "workspaces": [{"workspace_id": "w1", "number": 1, "label": "demo",
                            "focused": true, "pane_count": 1, "tab_count": 1,
                            "active_tab_id": "w1:t1"}],
            "tabs": [{"tab_id": "w1:t1", "workspace_id": "w1", "number": 1,
                      "label": "main", "focused": true}],
            "panes": [{"pane_id": "w1:p1", "workspace_id": "w1", "tab_id": "w1:t1",
                       "terminal_id": "t", "focused": false, "agent_status": "idle",
                       "agent": "claude", "cwd": "/tmp/demo", "revision": 3,
                       "some_future_field": {"x": 1}}],
        }))
        .expect("synthetic snapshot");
        assert_eq!(snapshot.protocol, Some(22));
        assert_eq!(snapshot.workspaces.len(), 1);
        assert_eq!(snapshot.panes[0].agent.as_deref(), Some("claude"));
        assert_eq!(
            snapshot.panes[0].effective_cwd().as_deref(),
            Some("/tmp/demo")
        );
        assert_eq!(snapshot.pane_count_with_agent(), 1);
    }

    #[test]
    fn titles_prefer_the_stripped_form_and_never_empty_strings() {
        let pane = Pane {
            terminal_title: Some("✳ Working".into()),
            terminal_title_stripped: Some("Working".into()),
            ..Pane::default()
        };
        assert_eq!(pane.title_text().as_deref(), Some("Working"));
        let empty = Pane {
            terminal_title: Some("".into()),
            ..Pane::default()
        };
        assert_eq!(empty.title_text(), None);
    }
}
