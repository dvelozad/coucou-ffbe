# The coucoud D-Bus contract, version 1.0

Every UI (Plasma widget, Coucou window, KRunner runner, `coucouctl`) talks to the
daemon only through this contract. It is **frozen** for Phase 1: a change is
either additive (new method, new optional JSON field: minor version) or a new
interface name (`…2`: major version).

- Bus: session bus. Name: `org.coucou.Daemon`. Object: `/org/coucou/Daemon`.
- Interfaces in this version: `org.coucou.Daemon1`, `org.coucou.Sessions1`,
  `org.coucou.Approvals1`, `org.coucou.Harnesses1` (XML files beside this one).
- Later phases add `Chat1`, `Storage1`, `Voice1`, `Services1`, `Lab1` under the
  same object, each frozen before its phase's UI work starts.
- Large or nested values travel as **JSON strings** (spike 3: simpler and faster
  in QML than typed D-Bus values). Every JSON object may gain fields; readers
  ignore fields they do not know.
- Errors are D-Bus errors named `org.coucou.Error.<Name>`: `NotFound`,
  `Refused` (caller check failed), `Invalid` (bad argument), `Unavailable`
  (herdr, Hex or the network is down), `Stale` (fingerprint or request no
  longer current).

## Caller check

Methods marked *Caller-checked* in the XML act on agents or other programs'
files. The daemon accepts them only from a caller whose executable
(`/proc/<pid>/exe` of the bus connection's pid) is in its allow-list:
`/usr/bin/plasmashell`, the installed `coucou-window` binary, and in
development `/usr/bin/plasmawindowed`. Never an interpreter (`qml`, `python3`,
shells). This separates the UI from command-line tools; it does not separate
Coucou's widget from other Plasma widgets (spike 3). Every caller-checked call
is logged with the caller and, for decisions, the click evidence.

## Identifiers

- **Session id**: `<machine>/<harness>/<native session id>`, for example
  `local/claude/0b1c…`. A session herdr sees before any hook has named it uses
  `<machine>/<harness>/pane:<pane id>` until its native id is known; the daemon
  then emits `Removed` for the provisional id and `Changed` for the real one.
- **Machine**: `local`, or a herdr machine label.
- **Request id**: opaque string, unique for the daemon's lifetime.

## Shapes

### SessionsSnapshot

```json
{
  "contract": "1.0",
  "revision": 42,
  "machines": [Machine],
  "projects": [Project],
  "sessions": [Session],
  "pending": [Request]
}
```

### Machine

```json
{ "id": "local", "label": "This computer", "reachable": true,
  "lastSeen": "2026-12-03T19:30:00Z", "remote": false,
  "workspaces": [ { "id": "w4", "label": "COUCOU", "focused": true,
                    "tabs": [ { "id": "w4:t1", "label": "main" } ] } ] }
```

### Session

```json
{
  "id": "local/claude/0b1c…",
  "machine": "local",
  "harness": "claude",            // registry id: claude, fcc-claude, codex, …
  "harnessLabel": "Claude Code",
  "kind": "claude",               // hook format / herdr agent kind
  "nativeId": "0b1c…",
  "pane": { "id": "w4:p1", "workspace": "w4", "tab": "w4:t1" },   // or null
  "project": "coucou",            // Project id, or null
  "title": "Port the island to QML",
  "cwd": "/home/…/coucou-ffbe",   // shown only in detail views
  "model": "claude-opus-5-5",     // when known
  "state": "working",             // idle | working | blocked | done | error | gone
  "blockedOn": "approval",        // approval | question | terminal | null
  "seen": false,                  // done and not yet looked at
  "startedAt": "2026-12-03T18:02:11Z",
  "lastActivity": "2026-12-03T19:29:58Z",
  "steps": [ { "at": "…", "kind": "tool", "text": "Edit src/main.rs" } ],   // last 20
  "diffs": [ { "id": 3, "file": "src/main.rs", "added": 12, "removed": 3 } ],
  "usage": { "contextPct": 34, "planPct": 61, "resetsAt": "…" },             // or null
  "unit": "u100046107",           // Camp unit sprite directory, or null
  "sources": ["hook", "herdr"]    // which feeds know it: hook, herdr, transcript, remote
}
```

### Request

```json
{
  "id": "r-17",
  "session": "local/claude/0b1c…",
  "kind": "permission",           // permission | question
  "tool": "Bash",
  "command": "cargo test -p core",   // what is being authorised, verbatim
  "questions": [                     // kind == question only
    { "question": "Which branch?", "multiSelect": false,
      "options": [ { "label": "kde", "description": "…" } ] } ],
  "createdAt": "…",
  "expiresAt": "…",
  "canHandBack": true
}
```

### ClickEvidence

Sent with every `Decide` and `Answer`; logged, never acted on.

```json
{ "surface": "widget", "pointer": "mouse", "msSinceShown": 1840,
  "x": 412, "y": 88 }
```

`pointer` is `mouse`, `touch`, `pen` or `keyboard`. The UI must not call
`Decide` for a click that arrives within 600 ms of the card appearing.

### LaunchRequest

```json
{ "harness": "fcc-claude", "machine": "local", "project": "coucou",
  "cwd": "/home/…/coucou-ffbe", "workspace": "w4", "worktree": null,
  "prompt": "Run the tests and report", "name": null }
```

### HistoryPage

```json
{ "items": [ { "id": "claude:0b1c…", "harness": "claude", "title": "…",
               "cwd": "…", "project": "coucou", "updatedAt": "…",
               "turns": 38, "resumable": true } ],
  "more": false }
```

### Project

```json
{ "id": "coucou", "label": "Coucou", "folders": ["/home/…/coucou-ffbe"],
  "workspaceLabels": ["COUCOU", "FFBE-COUCOU"],
  "cloud": [ { "provider": "dropbox", "path": "Research/12_Tools/…" } ] }
```

### Harness

```json
{ "id": "fcc-claude", "kind": "claude", "label": "Claude (fcc)",
  "installed": true,                      // the command exists here
  "hooks": "missing",                     // installed | missing | outdated | unsupported
  "approvals": "full",                    // full | shell-only | status-only
  "configDir": "~/.claude-fcc",
  "otherHooks": ["Orca (status only)"] }   // other tools in the same slots
```

### HookPlan

```json
{ "harness": "codex", "fingerprint": "sha256:…",
  "files": [ { "path": "~/.codex/hooks.json", "exists": true,
               "backup": "~/.codex/hooks.json.coucou-2026-12-03T19-40-00",
               "diff": "--- a/…\n+++ b/…\n@@ …" } ],
  "keeps": ["Orca hook on PermissionRequest"] }
```

## Behaviour the contract promises

1. **Never block an agent.** No presenter alive, or no `Shown` within 800 ms:
   the request goes back to the agent's terminal and `Resolved(id, "terminal",
   "")` is emitted.
2. **One answer wins.** The first of `Decide`, `Answer`, `HandBack`, the
   terminal, or expiry resolves a request; every later call returns `false`.
   `Resolved` is emitted exactly once per request.
3. **Nothing approves without a click.** The daemon has no auto-approve path
   and no method that decides without a presenter token.
4. **Ordering.** For one session, `Changed` signals are emitted in order and
   each carries the full Session; a UI may drop intermediate ones.
   `TopologyChanged` means "take a new Snapshot".
5. **Restart.** A UI that sees the name `org.coucou.Daemon` reappear takes a
   new Snapshot and registers its presenter again.
6. **Privacy.** Terminal text (`ReadScreen`) and environment values are never
   logged or persisted by the daemon.
