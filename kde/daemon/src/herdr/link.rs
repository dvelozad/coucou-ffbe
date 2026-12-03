//! The local herdr link and the remote snapshot loops (spike 2 §8).
//!
//! Two connections to the local server: A is the permanent topology stream,
//! B is the status stream, rebuilt from a fresh snapshot whenever panes appear
//! or close. Status changes for a pane are applied in place; a snapshot is the
//! only thing that creates or removes sessions, so hook-owned fields are never
//! clobbered by a reconnect.
//!
//! Remote machines have no event feed through the public surface (spike 2 §4),
//! so each enabled profile gets its own snapshot loop on its own timer.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::time::sleep;

use super::cli::Cli;
use super::client::{Client, Envelope, Error, Subscription};
use super::model::{Pane, ProcessInfo, Snapshot};
use super::{now_iso, now_iso_minute, variant};
use crate::registry::{session_id, BlockedOn, Machine, PaneRef, Registry, Session, State, Update};

/// The machine id of the local herdr server.
pub const LOCAL: &str = "local";
/// The only herdr protocol this link understands (spike 2, `snapshot.protocol`).
pub const PROTOCOL: u32 = 22;
/// A remote snapshot costs 0.5–1.4 s (spike 2 §4); 15 s is the design's timer.
pub const REMOTE_INTERVAL: Duration = Duration::from_secs(15);
const BACKOFF_START: Duration = Duration::from_millis(500);
const BACKOFF_MAX: Duration = Duration::from_secs(10);

/// Everything connection A watches. Status transitions are deliberately absent:
/// `pane.updated` does not report them (spike 2 §2.1).
const TOPOLOGY: &[&str] = &[
    "pane.created",
    "pane.closed",
    "pane.updated",
    "pane.focused",
    "pane.moved",
    "pane.exited",
    "pane.agent_detected",
    "tab.created",
    "tab.closed",
    "tab.renamed",
    "tab.moved",
    "tab.focused",
    "workspace.created",
    "workspace.updated",
    "workspace.renamed",
    "workspace.moved",
    "workspace.reordered",
    "workspace.closed",
    "workspace.focused",
    "layout.updated",
];

pub fn spawn(registry: Arc<Registry>, client: Client, cli: Cli) {
    tokio::spawn(local_forever(registry.clone(), client));
    tokio::spawn(remotes(registry, cli));
}

async fn local_forever(registry: Arc<Registry>, client: Client) {
    let mut backoff = BACKOFF_START;
    let mut last_machine: Option<Machine> = None;
    // A daemon that starts before herdr retries every ten seconds; saying so
    // each time would fill the journal with one line.
    let mut last_note: Option<String> = None;
    loop {
        match local_once(&registry, &client, &mut last_machine).await {
            Ok(()) => {
                backoff = BACKOFF_START;
                last_note = None;
            }
            Err(End::Refused(reason)) => {
                // Guessing after a protocol change would half-work; say why and
                // leave the rest of the daemon running.
                eprintln!("coucoud: herdr link disabled: {reason}");
                mark_unreachable(&registry, LOCAL, &mut last_machine);
                return;
            }
            Err(End::Backoff(error)) => {
                let note = error.to_string();
                if last_note.as_deref() != Some(note.as_str()) {
                    eprintln!("coucoud: herdr link: {note}; retrying in {backoff:?}");
                    last_note = Some(note);
                }
                mark_unreachable(&registry, LOCAL, &mut last_machine);
                sleep(backoff).await;
                backoff = grow(backoff);
            }
        }
    }
}

enum End {
    /// Try again after a backoff (socket gone, server restarting).
    Backoff(Error),
    /// Stop for good: the server speaks another protocol.
    Refused(String),
}

async fn local_once(
    registry: &Arc<Registry>,
    client: &Client,
    last_machine: &mut Option<Machine>,
) -> Result<(), End> {
    let snapshot = fetch(client).await.map_err(End::Backoff)?;
    match snapshot.protocol {
        Some(PROTOCOL) => {}
        Some(other) => {
            return Err(End::Refused(format!(
                "herdr speaks protocol {other}, this build speaks {PROTOCOL}"
            )))
        }
        None => return Err(End::Refused("herdr snapshot carries no protocol".into())),
    }

    *last_machine = Some(apply_snapshot(registry, LOCAL, &snapshot, Some(client)).await);

    let (wake, wake_rx) = mpsc::channel(8);
    let status = tokio::spawn(status_loop(
        registry.clone(),
        client.clone(),
        wake.clone(),
        wake_rx,
    ));
    // A is permanent: when it ends, the whole link is rebuilt.
    let topology = topology_loop(registry, client, wake.clone()).await;
    status.abort();
    topology.map_err(End::Backoff)
}

async fn fetch(client: &Client) -> Result<Snapshot, Error> {
    let snapshot = client.snapshot().await?;
    Snapshot::from_value(snapshot).map_err(|_| Error::Json)
}

fn grow(backoff: Duration) -> Duration {
    (backoff * 2).min(BACKOFF_MAX)
}

/// Connection A: one subscribe for the whole session's topology, never rebuilt
/// (spike 2 §8.1). Ends only on error, which restarts the link.
async fn topology_loop(
    registry: &Arc<Registry>,
    client: &Client,
    wake: mpsc::Sender<()>,
) -> Result<(), Error> {
    let subscriptions: Vec<Value> = TOPOLOGY.iter().map(|kind| json!({"type": kind})).collect();
    let mut subscription = client.subscribe(subscriptions).await?;
    loop {
        let envelope = subscription.next().await?;
        handle_topology(registry, &envelope, &wake);
    }
}

fn handle_topology(registry: &Registry, envelope: &Envelope, wake: &mpsc::Sender<()>) {
    match envelope.event.as_str() {
        // Titles and cwd change often; they are refreshed in place. A change of
        // agent (or its native session id) needs a snapshot.
        "pane.updated" => {
            let Some(pane) = envelope
                .data
                .get("pane")
                .and_then(|value| serde_json::from_value::<Pane>(value.clone()).ok())
            else {
                return;
            };
            if pane_needs_rebuild(registry, &pane) {
                let _ = wake.try_send(());
            } else {
                refresh_pane(registry, LOCAL, &pane);
            }
        }
        "pane.agent_detected" => {
            if envelope.released() {
                if let Some(pane) = envelope.pane_id() {
                    forget_pane(registry, LOCAL, pane);
                }
            } else {
                let _ = wake.try_send(());
            }
        }
        "pane.created"
        | "pane.closed"
        | "pane.exited"
        | "pane.moved"
        | "tab.created"
        | "tab.closed"
        | "tab.renamed"
        | "tab.moved"
        | "workspace.created"
        | "workspace.updated"
        | "workspace.renamed"
        | "workspace.moved"
        | "workspace.reordered"
        | "workspace.closed" => {
            let _ = wake.try_send(());
        }
        // Focus and layout do not change the session list.
        _ => {}
    }
}

fn pane_needs_rebuild(registry: &Registry, pane: &Pane) -> bool {
    let native = pane
        .agent_session
        .as_ref()
        .map(|session| session.value.clone());
    match registry.by_pane(LOCAL, &pane.pane_id) {
        Some(session) => match pane.agent.as_deref() {
            Some(agent) => {
                !session.kind.eq_ignore_ascii_case(agent)
                    || session.native_id.is_none() && native.is_some()
            }
            None => true,
        },
        None => pane.agent.is_some(),
    }
}

/// Connection B: one `pane.agent_status_changed` per pane, from a fresh
/// snapshot, rebuilt new-before-old (spike 2 §3, §8.2).
async fn status_loop(
    registry: Arc<Registry>,
    client: Client,
    wake: mpsc::Sender<()>,
    mut rebuild: mpsc::Receiver<()>,
) {
    let mut current: Option<Subscription> = None;
    let mut backoff = BACKOFF_START;

    loop {
        if current.is_none() {
            match open_status(&registry, &client).await {
                Ok(subscription) => {
                    current = Some(subscription);
                    backoff = BACKOFF_START;
                }
                Err(error) => {
                    eprintln!("coucoud: herdr status subscription: {error}");
                    sleep(backoff).await;
                    backoff = grow(backoff);
                    continue;
                }
            }
        }

        let action = match current.as_mut() {
            Some(subscription) => tokio::select! {
                request = rebuild.recv() => Wake::Rebuild(request.is_some()),
                event = subscription.next() => Wake::Event(event),
            },
            None => continue,
        };

        match action {
            // The topology connection is gone; its owner aborts this task.
            Wake::Rebuild(false) => return,
            Wake::Rebuild(true) => {
                // One rebuild covers every request that arrived meanwhile.
                while rebuild.try_recv().is_ok() {}
                match open_status(&registry, &client).await {
                    Ok(fresh) => {
                        if let Some(old) = current.replace(fresh) {
                            old.close().await;
                        }
                    }
                    // Keep watching the panes the old stream covers; the next
                    // topology event retries.
                    Err(error) => eprintln!("coucoud: herdr status rebuild: {error}"),
                }
            }
            Wake::Event(Ok(envelope)) => {
                if apply_status(&registry, &envelope) {
                    let _ = wake.try_send(());
                }
            }
            Wake::Event(Err(error)) => {
                eprintln!("coucoud: herdr status stream: {error}");
                if let Some(old) = current.take() {
                    old.close().await;
                }
                sleep(backoff).await;
                backoff = grow(backoff);
            }
        }
    }
}

enum Wake {
    Rebuild(bool),
    Event(Result<Envelope, Error>),
}

/// Snapshot, apply it, subscribe. `pane_not_found` means a pane closed between
/// the snapshot and the request; retry once against a newer snapshot (spike 2
/// §3).
async fn open_status(registry: &Arc<Registry>, client: &Client) -> Result<Subscription, Error> {
    let mut snapshot = fetch(client).await?;
    for attempt in 0..2 {
        apply_snapshot(registry, LOCAL, &snapshot, Some(client)).await;
        let subscriptions: Vec<Value> = snapshot
            .panes
            .iter()
            .map(|pane| json!({"type": "pane.agent_status_changed", "pane_id": pane.pane_id}))
            .collect();
        match client.subscribe(subscriptions).await {
            Ok(subscription) => return Ok(subscription),
            Err(error) if attempt == 0 && error.is_code("pane_not_found") => {
                snapshot = fetch(client).await?;
            }
            Err(error) => return Err(error),
        }
    }
    Err(Error::Shape("subscription"))
}

/// Apply one status transition in place. Returns true when the pane is unknown,
/// which means a rebuild will find an agent that appeared since the snapshot.
fn apply_status(registry: &Registry, envelope: &Envelope) -> bool {
    let (Some(pane_id), Some(status)) = (envelope.pane_id(), envelope.agent_status()) else {
        return false;
    };
    let Some(session) = registry.by_pane(LOCAL, pane_id) else {
        return true;
    };

    let now = now_iso();
    let status = status.to_string();
    let id = session.id;
    match status.as_str() {
        "working" => registry.apply(Update::Edit(
            id,
            Box::new(move |session| {
                session.state = State::Working;
                session.blocked_on = None;
                session.last_activity = Some(now);
            }),
        )),
        "blocked" => registry.apply(Update::Edit(
            id,
            Box::new(move |session| {
                session.state = State::Blocked;
                // A pending approval or question outranks herdr's generic
                // "blocked"; only fill in a blank.
                session.blocked_on = Some(match session.blocked_on {
                    Some(BlockedOn::Approval) => BlockedOn::Approval,
                    Some(BlockedOn::Question) => BlockedOn::Question,
                    _ => BlockedOn::Terminal,
                });
                session.last_activity = Some(now);
            }),
        )),
        "done" => registry.apply(Update::Edit(
            id,
            Box::new(move |session| {
                session.state = State::Done;
                session.blocked_on = None;
                session.seen = false;
                session.last_activity = Some(now);
            }),
        )),
        // `done -> idle` is the TUI marking a finished turn as seen, not new
        // activity (spike 2 §2.4).
        "idle" => registry.apply(Update::Edit(
            id,
            Box::new(move |session| {
                session.state = State::Idle;
                session.blocked_on = None;
                session.seen = true;
                session.last_activity = Some(now);
            }),
        )),
        "unknown" if envelope.released() => forget_pane(registry, LOCAL, pane_id),
        _ => {}
    }
    false
}

fn refresh_pane(registry: &Registry, machine: &str, pane: &Pane) {
    let Some(session) = registry.by_pane(machine, &pane.pane_id) else {
        return;
    };
    let id = session.id;
    let title = pane.title_text();
    let cwd = pane.effective_cwd();
    registry.apply(Update::Edit(
        id,
        Box::new(move |session| {
            if title.is_some() {
                session.title = title;
            }
            if cwd.is_some() {
                session.cwd = cwd;
            }
        }),
    ));
}

/// The agent left the pane. A hook-owned session stays (its relay may still be
/// finishing) but loses the herdr feed; a herdr-only session is gone.
fn forget_pane(registry: &Registry, machine: &str, pane_id: &str) {
    let Some(session) = registry.by_pane(machine, pane_id) else {
        return;
    };
    if session.sources.iter().any(|source| source == "hook") {
        let id = session.id;
        registry.apply(Update::Edit(
            id,
            Box::new(|session| {
                session.sources.retain(|source| source != "herdr");
                session.state = State::Gone;
                session.blocked_on = None;
            }),
        ));
    } else {
        registry.apply(Update::Remove(session.id));
    }
}

/// Map a whole snapshot into the registry: the machine's workspaces, one
/// session per pane that holds an agent, and the removal of what herdr no
/// longer sees. Returns the machine description that was applied.
pub async fn apply_snapshot(
    registry: &Registry,
    machine: &str,
    snapshot: &Snapshot,
    client: Option<&Client>,
) -> Machine {
    let description = machine_of(machine, snapshot);
    registry.apply(Update::Machine(description.clone()));

    let mut seen = HashSet::new();
    for pane in &snapshot.panes {
        let Some(agent) = pane.agent.as_deref().filter(|agent| !agent.is_empty()) else {
            continue;
        };
        let harness = classify_pane(client, pane, agent).await;
        upsert_pane(registry, machine, pane, &harness);
        seen.insert(pane.pane_id.clone());
    }
    reconcile(registry, machine, &seen);
    description
}

async fn classify_pane(client: Option<&Client>, pane: &Pane, agent: &str) -> variant::Harness {
    let fallback = variant::default_for(agent);
    let Some(client) = client else {
        return fallback;
    };
    if !variant::needs_probe(agent) {
        return fallback;
    }
    let processes = probe_processes(client, &pane.pane_id).await;
    variant::classify(agent, &processes)
}

async fn probe_processes(client: &Client, pane_id: &str) -> Vec<variant::ProcHint> {
    let Ok(result) = client
        .call("pane.process_info", json!({"pane_id": pane_id}))
        .await
    else {
        return Vec::new();
    };
    let Some(info) = result.get("process_info").cloned() else {
        return Vec::new();
    };
    let Ok(info) = serde_json::from_value::<ProcessInfo>(info) else {
        return Vec::new();
    };
    info.foreground_processes
        .iter()
        .map(|process| variant::ProcHint {
            pid: process.pid,
            argv0: process.argv0(),
        })
        .collect()
}

fn upsert_pane(registry: &Registry, machine: &str, pane: &Pane, harness: &variant::Harness) {
    let native = pane
        .agent_session
        .as_ref()
        .map(|session| session.value.clone())
        .filter(|value| !value.is_empty());
    let key = native
        .clone()
        .unwrap_or_else(|| format!("pane:{}", pane.pane_id));
    let desired = session_id(machine, &harness.id, &key);

    // A provisional `pane:<id>` key gives way to the native id, with the
    // contract's Removed/Changed pair (CONTRACT.md, Identifiers). A hook that
    // already created the native session wins over an old provisional one.
    let target = match registry.by_pane(machine, &pane.pane_id) {
        Some(existing) if existing.id != desired && native.is_some() => {
            if registry.get(&desired).is_some() {
                registry.apply(Update::Remove(existing.id.clone()));
            } else {
                registry.apply(Update::Rename {
                    from: existing.id.clone(),
                    to: desired.clone(),
                });
            }
            desired.clone()
        }
        Some(existing) => existing.id.clone(),
        None => desired.clone(),
    };

    let pane_ref = PaneRef {
        id: pane.pane_id.clone(),
        workspace: pane.workspace_id.clone(),
        tab: pane.tab_id.clone(),
    };
    let title = pane.title_text();
    let cwd = pane.effective_cwd();
    let (state, blocked) = status_state(pane.agent_status.as_deref());
    // herdr's `done` is unseen by definition; `idle` is the seen state.
    let seen = match pane.agent_status.as_deref() {
        Some("done") => Some(false),
        Some("idle") => Some(true),
        _ => None,
    };
    let now = now_iso();
    let harness = harness.clone();

    if registry.get(&target).is_some() {
        let harness = harness.clone();
        registry.apply(Update::Edit(
            target,
            Box::new(move |session| {
                session.harness = harness.id;
                session.harness_label = harness.label;
                session.kind = harness.kind;
                session.native_id = native;
                session.pane = Some(pane_ref);
                if title.is_some() {
                    session.title = title;
                }
                if cwd.is_some() {
                    session.cwd = cwd;
                }
                session.state = state;
                session.blocked_on = if state == State::Blocked
                    && matches!(
                        session.blocked_on,
                        Some(BlockedOn::Approval | BlockedOn::Question)
                    ) {
                    session.blocked_on
                } else {
                    blocked
                };
                if let Some(seen) = seen {
                    session.seen = seen;
                }
                if session.started_at.is_none() {
                    session.started_at = Some(now.clone());
                }
                if session.last_activity.is_none() {
                    session.last_activity = Some(now);
                }
                session.add_source("herdr");
            }),
        ));
    } else {
        let mut session = Session::new(machine, &harness.id, &harness.kind, &key);
        session.id = target;
        session.harness_label = harness.label;
        session.native_id = native;
        session.pane = Some(pane_ref);
        session.title = title;
        session.cwd = cwd;
        session.state = state;
        session.blocked_on = blocked;
        if let Some(seen) = seen {
            session.seen = seen;
        }
        session.started_at = Some(now.clone());
        session.last_activity = Some(now);
        session.add_source("herdr");
        registry.apply(Update::Upsert(session));
    }
}

fn status_state(status: Option<&str>) -> (State, Option<BlockedOn>) {
    match status {
        Some("working") => (State::Working, None),
        Some("blocked") => (State::Blocked, Some(BlockedOn::Terminal)),
        Some("done") => (State::Done, None),
        _ => (State::Idle, None),
    }
}

/// Sessions with the herdr source that the snapshot no longer places in an
/// agent pane. Hook-owned sessions stay; only the herdr feed is dropped.
fn reconcile(registry: &Registry, machine: &str, seen: &HashSet<String>) {
    for session in registry.sessions() {
        if session.machine != machine {
            continue;
        }
        if !session.sources.iter().any(|source| source == "herdr") {
            continue;
        }
        let still_there = session
            .pane
            .as_ref()
            .map(|pane| seen.contains(&pane.id))
            .unwrap_or(false);
        if still_there {
            continue;
        }
        if session.sources.iter().any(|source| source == "hook") {
            registry.apply(Update::Edit(
                session.id,
                Box::new(|session| {
                    session.sources.retain(|source| source != "herdr");
                }),
            ));
        } else {
            registry.apply(Update::Remove(session.id));
        }
    }
}

fn machine_of(machine: &str, snapshot: &Snapshot) -> Machine {
    let workspaces = snapshot
        .workspaces
        .iter()
        .map(|workspace| {
            let tabs: Vec<Value> = snapshot
                .tabs
                .iter()
                .filter(|tab| tab.workspace_id == workspace.workspace_id)
                .map(|tab| json!({"id": tab.tab_id, "label": tab.label}))
                .collect();
            json!({
                "id": workspace.workspace_id,
                "label": workspace.label,
                "focused": workspace.focused,
                "tabs": tabs,
            })
        })
        .collect();
    Machine {
        id: machine.to_string(),
        label: if machine == LOCAL {
            "This computer".to_string()
        } else {
            machine.to_string()
        },
        reachable: true,
        last_seen: Some(if machine == LOCAL {
            now_iso()
        } else {
            now_iso_minute()
        }),
        remote: machine != LOCAL,
        workspaces,
    }
}

fn mark_unreachable(registry: &Registry, id: &str, last: &mut Option<Machine>) {
    match last.as_mut() {
        // Keep the description (workspaces, lastSeen) so a later failure does
        // not replace it with an empty one; only the transition is a change.
        Some(machine) => {
            if machine.reachable {
                machine.reachable = false;
                registry.apply(Update::Machine(machine.clone()));
            }
        }
        None => registry.apply(Update::Machine(Machine {
            id: id.to_string(),
            label: if id == LOCAL {
                "This computer".to_string()
            } else {
                id.to_string()
            },
            reachable: false,
            last_seen: None,
            remote: id != LOCAL,
            workspaces: Vec::new(),
        })),
    }
}

async fn remotes(registry: Arc<Registry>, cli: Cli) {
    loop {
        match cli.machine_list().await {
            Ok(profiles) => {
                for profile in profiles.into_iter().filter(|profile| profile.enabled) {
                    tokio::spawn(remote_forever(registry.clone(), cli.clone(), profile.label));
                }
                return;
            }
            // herdr may simply not be running yet; the local link is retrying
            // for the same reason.
            Err(_) => sleep(Duration::from_secs(60)).await,
        }
    }
}

async fn remote_forever(registry: Arc<Registry>, cli: Cli, label: String) {
    let mut last: Option<Machine> = None;
    let mut reachable = true;
    loop {
        let started = Instant::now();
        match refresh_remote(&registry, &cli, &label, &mut last).await {
            Ok(()) => {
                if !reachable {
                    eprintln!("coucoud: herdr remote {label} reachable again");
                }
                reachable = true;
            }
            Err(error) => {
                if reachable {
                    eprintln!("coucoud: herdr remote {label}: {error}");
                }
                reachable = false;
                mark_unreachable(&registry, &label, &mut last);
            }
        }
        let elapsed = started.elapsed();
        if elapsed < REMOTE_INTERVAL {
            sleep(REMOTE_INTERVAL - elapsed).await;
        }
    }
}

async fn refresh_remote(
    registry: &Registry,
    cli: &Cli,
    label: &str,
    last: &mut Option<Machine>,
) -> Result<(), Error> {
    let value = cli.machine_snapshot(label).await?;
    let snapshot = Snapshot::from_value(value).map_err(|_| Error::Json)?;
    match snapshot.protocol {
        Some(PROTOCOL) => {}
        Some(other) => return Err(Error::Protocol(other)),
        None => return Err(Error::Shape("remote snapshot protocol")),
    }
    // Remote detection is herdr's label: `/proc` is on the other machine.
    *last = Some(apply_snapshot(registry, label, &snapshot, None).await);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Change;

    fn pane(id: &str, agent: &str, status: &str) -> Pane {
        Pane {
            pane_id: id.into(),
            workspace_id: "w1".into(),
            tab_id: "w1:t1".into(),
            agent: Some(agent.into()),
            agent_status: Some(status.into()),
            cwd: Some("/tmp/scratch".into()),
            terminal_title_stripped: Some("Scratch".into()),
            ..Pane::default()
        }
    }

    fn snapshot(panes: Vec<Pane>) -> Snapshot {
        Snapshot {
            version: Some("0.9.5".into()),
            protocol: Some(PROTOCOL),
            workspaces: vec![super::super::model::Workspace {
                workspace_id: "w1".into(),
                number: 1,
                label: "demo".into(),
                focused: true,
                pane_count: 1,
                tab_count: 1,
                active_tab_id: Some("w1:t1".into()),
            }],
            tabs: vec![super::super::model::Tab {
                tab_id: "w1:t1".into(),
                workspace_id: "w1".into(),
                number: 1,
                label: "main".into(),
                focused: true,
            }],
            panes,
        }
    }

    #[tokio::test]
    async fn agents_become_sessions_with_the_contract_fields() {
        let registry = Registry::default();
        let machine = apply_snapshot(
            &registry,
            LOCAL,
            &snapshot(vec![
                pane("w1:p1", "claude", "working"),
                pane("w1:p2", "codex", "done"),
            ]),
            None,
        )
        .await;

        let sessions = registry.sessions();
        assert_eq!(sessions.len(), 2);
        let claude = sessions
            .iter()
            .find(|session| session.harness == "claude")
            .expect("claude session");
        assert_eq!(claude.id, "local/claude/pane:w1:p1");
        assert_eq!(claude.state, State::Working);
        assert_eq!(claude.pane.as_ref().map(|p| p.id.as_str()), Some("w1:p1"));
        assert_eq!(claude.title.as_deref(), Some("Scratch"));
        assert_eq!(claude.cwd.as_deref(), Some("/tmp/scratch"));
        assert!(claude.sources.iter().any(|source| source == "herdr"));

        let codex = sessions
            .iter()
            .find(|session| session.harness == "codex")
            .expect("codex session");
        assert_eq!(codex.state, State::Done);
        assert!(!codex.seen, "a finished turn is unseen until looked at");

        assert_eq!(machine.id, LOCAL);
        assert!(machine.reachable);
        assert!(!machine.remote);
        assert_eq!(machine.workspaces[0]["label"], "demo");
        assert_eq!(machine.workspaces[0]["tabs"][0]["id"], "w1:t1");
    }

    #[tokio::test]
    async fn blocked_is_a_terminal_block_and_idle_is_seen() {
        let registry = Registry::default();
        apply_snapshot(
            &registry,
            LOCAL,
            &snapshot(vec![pane("w1:p1", "claude", "blocked")]),
            None,
        )
        .await;
        let session = &registry.sessions()[0];
        assert_eq!(session.state, State::Blocked);
        assert_eq!(session.blocked_on, Some(BlockedOn::Terminal));

        apply_snapshot(
            &registry,
            LOCAL,
            &snapshot(vec![pane("w1:p1", "claude", "idle")]),
            None,
        )
        .await;
        let session = &registry.sessions()[0];
        assert_eq!(session.state, State::Idle);
        assert_eq!(session.blocked_on, None);
        assert!(session.seen);
    }

    #[tokio::test]
    async fn a_native_id_moves_the_provisional_session() {
        let registry = Registry::default();
        let mut rx = registry.subscribe();
        apply_snapshot(
            &registry,
            LOCAL,
            &snapshot(vec![pane("w1:p1", "claude", "working")]),
            None,
        )
        .await;
        let provisional = "local/claude/pane:w1:p1";
        assert!(registry.get(provisional).is_some());

        let mut with_id = pane("w1:p1", "claude", "working");
        with_id.agent_session = Some(super::super::model::AgentSession {
            source: "herdr:claude".into(),
            agent: "claude".into(),
            kind: "id".into(),
            value: "native-1".into(),
        });
        apply_snapshot(&registry, LOCAL, &snapshot(vec![with_id]), None).await;

        assert!(
            registry.get(provisional).is_none(),
            "provisional id is removed"
        );
        let moved = registry
            .get("local/claude/native-1")
            .expect("renamed session");
        assert_eq!(moved.native_id.as_deref(), Some("native-1"));
        let mut removed = false;
        let mut changed = false;
        while let Ok(change) = rx.try_recv() {
            match change {
                Change::Removed(id) if id == provisional => removed = true,
                Change::Changed(id, _) if id == "local/claude/native-1" => changed = true,
                _ => {}
            }
        }
        assert!(removed && changed, "Rename emits Removed then Changed");
    }

    #[tokio::test]
    async fn a_hook_session_survives_herdr_losing_its_pane() {
        let registry = Registry::default();
        let mut session = Session::new("local", "claude", "claude", "hook-1");
        session.pane = Some(PaneRef {
            id: "w1:p1".into(),
            workspace: "w1".into(),
            tab: "w1:t1".into(),
        });
        session.add_source("hook");
        session.add_source("herdr");
        registry.apply(Update::Upsert(session));

        apply_snapshot(&registry, LOCAL, &snapshot(vec![]), None).await;

        let kept = registry
            .get("local/claude/hook-1")
            .expect("hook session kept");
        assert!(!kept.sources.iter().any(|source| source == "herdr"));
        assert!(kept.sources.iter().any(|source| source == "hook"));
    }

    #[tokio::test]
    async fn a_herdr_only_session_is_removed_when_its_pane_closes() {
        let registry = Registry::default();
        apply_snapshot(
            &registry,
            LOCAL,
            &snapshot(vec![pane("w1:p1", "claude", "working")]),
            None,
        )
        .await;
        assert_eq!(registry.sessions().len(), 1);
        apply_snapshot(&registry, LOCAL, &snapshot(vec![]), None).await;
        assert!(registry.sessions().is_empty());
    }

    #[test]
    fn status_changes_are_applied_in_place() {
        let registry = Registry::default();
        let mut session = Session::new("local", "claude", "claude", "pane:w1:p1");
        session.pane = Some(PaneRef {
            id: "w1:p1".into(),
            workspace: "w1".into(),
            tab: "w1:t1".into(),
        });
        session.add_source("herdr");
        registry.apply(Update::Upsert(session));

        let envelope = Envelope::parse(
            r#"{"event":"pane.agent_status_changed",
                "data":{"pane_id":"w1:p1","workspace_id":"w1","agent_status":"done"}}"#,
        )
        .expect("status frame");
        assert!(!apply_status(&registry, &envelope));
        let session = registry.get("local/claude/pane:w1:p1").expect("session");
        assert_eq!(session.state, State::Done);
        assert!(!session.seen);

        let idle = Envelope::parse(
            r#"{"event":"pane.agent_status_changed",
                "data":{"pane_id":"w1:p1","workspace_id":"w1","agent_status":"idle"}}"#,
        )
        .expect("status frame");
        apply_status(&registry, &idle);
        let session = registry.get("local/claude/pane:w1:p1").expect("session");
        assert_eq!(session.state, State::Idle);
        assert!(session.seen);
    }

    #[test]
    fn a_pending_approval_outranks_herdr_blocked() {
        let registry = Registry::default();
        let mut session = Session::new("local", "claude", "claude", "pane:w1:p1");
        session.pane = Some(PaneRef {
            id: "w1:p1".into(),
            workspace: "w1".into(),
            tab: "w1:t1".into(),
        });
        session.state = State::Blocked;
        session.blocked_on = Some(BlockedOn::Approval);
        session.add_source("herdr");
        registry.apply(Update::Upsert(session));
        let envelope = Envelope::parse(
            r#"{"event":"pane.agent_status_changed",
                "data":{"pane_id":"w1:p1","workspace_id":"w1","agent_status":"blocked"}}"#,
        )
        .expect("status frame");
        apply_status(&registry, &envelope);
        assert_eq!(
            registry
                .get("local/claude/pane:w1:p1")
                .and_then(|s| s.blocked_on),
            Some(BlockedOn::Approval)
        );
    }

    #[test]
    fn a_status_for_an_unknown_pane_asks_for_a_rebuild() {
        let registry = Registry::default();
        let envelope = Envelope::parse(
            r#"{"event":"pane.agent_status_changed",
                "data":{"pane_id":"w9:pZ","workspace_id":"w9","agent_status":"working"}}"#,
        )
        .expect("status frame");
        assert!(apply_status(&registry, &envelope));
    }

    #[test]
    fn a_released_agent_marks_a_hook_session_gone() {
        let registry = Registry::default();
        let mut session = Session::new("local", "claude", "claude", "pane:w1:p1");
        session.pane = Some(PaneRef {
            id: "w1:p1".into(),
            workspace: "w1".into(),
            tab: "w1:t1".into(),
        });
        session.add_source("hook");
        session.add_source("herdr");
        registry.apply(Update::Upsert(session));
        let envelope = Envelope::parse(
            r#"{"event":"pane_agent_detected",
                "data":{"type":"pane_agent_detected","pane_id":"w1:p1",
                        "workspace_id":"w1","released":true}}"#,
        )
        .expect("release frame");
        handle_topology(&registry, &envelope, &mpsc::channel(1).0);
        let session = registry.get("local/claude/pane:w1:p1").expect("kept");
        assert_eq!(session.state, State::Gone);
        assert!(!session.sources.iter().any(|source| source == "herdr"));
    }

    #[tokio::test]
    async fn a_remote_machine_keeps_its_workspaces_while_unreachable() {
        let registry = Registry::default();
        let mut last = Some(
            apply_snapshot(
                &registry,
                "REMOTE",
                &snapshot(vec![pane("w1:p1", "claude", "idle")]),
                None,
            )
            .await,
        );
        mark_unreachable(&registry, "REMOTE", &mut last);
        mark_unreachable(&registry, "REMOTE", &mut last);

        let snapshot = registry.snapshot();
        let machines = snapshot["machines"].as_array().expect("machines");
        let machine = machines
            .iter()
            .find(|m| m["id"] == "REMOTE")
            .expect("machine");
        assert_eq!(machine["reachable"], false);
        assert_eq!(machine["remote"], true);
        assert_eq!(machine["workspaces"][0]["label"], "demo");
        assert_eq!(
            registry.sessions().len(),
            1,
            "sessions are kept, not removed"
        );
    }

    #[test]
    fn daemon_backoff_doubles_up_to_ten_seconds() {
        assert_eq!(grow(BACKOFF_START), Duration::from_secs(1));
        assert_eq!(grow(Duration::from_secs(8)), BACKOFF_MAX);
        assert_eq!(grow(BACKOFF_MAX), BACKOFF_MAX);
    }

    /// Runs only with COUCOU_LIVE_HERDR=1 (rules: never claim a bus name, and
    /// no real herdr writes here). Prints counts, never ids or titles.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn live_herdr_reports_counts() {
        if std::env::var("COUCOU_LIVE_HERDR").ok().as_deref() != Some("1") {
            return;
        }
        let registry = Arc::new(Registry::default());
        let handle = tokio::spawn(local_forever(registry.clone(), Client::local()));
        tokio::time::sleep(Duration::from_secs(3)).await;
        handle.abort();
        let snapshot = registry.snapshot();
        let sessions = snapshot["sessions"].as_array().map_or(0, Vec::len);
        let machines = snapshot["machines"].as_array().map_or(0, Vec::len);
        println!("live herdr: {sessions} sessions, {machines} machines");
    }
}
