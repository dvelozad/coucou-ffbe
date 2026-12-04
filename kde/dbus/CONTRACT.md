# The coucoud D-Bus contract, version 1.6

Every UI (Plasma widget, Coucou window, KRunner runner, `coucouctl`) talks to the
daemon only through this contract. It is **frozen** for Phase 1: a change is
either additive (new method, new optional JSON field: minor version) or a new
interface name (`…2`: major version).

- Bus: session bus. Name: `org.coucou.Daemon`. Object: `/org/coucou/Daemon`.
- Interfaces: `org.coucou.Daemon1`, `org.coucou.Sessions1`,
  `org.coucou.Approvals1`, `org.coucou.Harnesses1` (1.0); `org.coucou.Chat1`,
  `org.coucou.Storage1`, `org.coucou.Voice1` (added in 1.1, frozen 2026-12-04).
  XML files beside this one. `Services1` and `Lab1` come later.
- `ContractVersion` reports `1.1` once a daemon serves all seven. A UI checks
  the major number only, and treats a missing 1.1 interface as "not available
  yet" (`org.freedesktop.DBus.Error.UnknownInterface`).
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

## Added in 1.1: chat, storage, voice

### ChatModel

```json
{ "id": "claude-code:default", "provider": "claude-code", "label": "Claude Code (your plan)",
  "kind": "harness",            // api | subscription | local | harness
  "available": true,
  "why": "",                     // when not available: "no API key", "not installed"…
  "current": true }
```

Sources: upstream's chat stack (`chat.rs`, `claude.rs`, `claude_code.rs`,
`cli_relay.rs`, `openai_compat.rs`, `local_chat.rs`) plus the harness registry:
a harness with a non-interactive mode (`claude -p`, `fcc-claude -p`, `codex exec`,
`agy`) is a `harness` model.

### ChatHistory

```json
{ "conversation": "", "model": "claude-code:default",
  "turns": [ { "id": "t-3", "role": "user", "text": "…", "attachments": ["/…/plot.png"] },
             { "id": "t-4", "role": "assistant", "text": "…", "model": "…", "done": true } ] }
```

Chat text is the user's: the daemon keeps it in memory and in
`~/.local/share/coucou/kde-chat/`, never in its log.

### StorageStatus

```json
{ "providers": [
    { "id": "dropbox", "kind": "dropbox", "label": "Dropbox",
      "state": "uptodate",        // uptodate | syncing | paused | stopped | missing | error
      "detail": "Up to date", "root": "~/Dropbox" },
    { "id": "gdrive", "kind": "rclone", "label": "Google Drive", "remote": "gdrive:",
      "state": "unmounted",        // mounted | unmounted | error, plus the states above
      "mountPath": "/run/media/…/GoogleDrive", "free": 1234567, "total": 9876543 } ] }
```

Providers are discovered: the Dropbox client (`dropbox status`), each `rclone`
remote (`rclone listremotes`, with its mount from the user's systemd units or
`/proc/mounts`), and `dbxcli` when installed.

### Project (1.1 adds `cloud` details; same object as in Sessions1)

```json
{ "id": "hadress", "label": "H-AdResS",
  "folders": ["/home/…/runs/hadress"],
  "workspaceLabels": ["HADRESS"],
  "cloud": [ { "provider": "dropbox", "path": "Research/01_HAdResS" },
             { "provider": "gdrive", "path": "Shared/HAdResS" } ] }
```

Stored in `~/.config/coucou/projects.json` (the existing project register's
place). A project's first `cloud` entry is its default destination.

### RecentFile

```json
{ "path": "/home/…/Dropbox/Research/01_HAdResS/fig_rdf.png", "provider": "dropbox",
  "project": "hadress", "modified": "…", "size": 48213, "synced": true }
```

### TransferOptions

```json
{ "confirmLarge": false,       // needed for any file over 500 MB
  "confirmRaw": false,         // needed for trajectory and raw-output formats
  "overwrite": false }         // otherwise an existing name gets " (2)"
```

Rules every transfer follows: copy only, never move or delete; refuse a name
that differs from an existing one only by case (Dropbox would make conflict
copies); refuse without `confirmLarge` above 500 MB and without `confirmRaw` for
raw simulation output (`.xtc .trr .dcd .lammpstrj .nc .h5 .dump` and files
named `log.lammps`-style larger than 50 MB); report every file in `JobDone`.

### VoiceStatus

```json
{ "hex": "running",              // running | stopped | missing
  "state": "idle",               // idle | recording | transcribing
  "target": "",                  // where the current dictation goes
  "model": "Parakeet Unified English",
  "shortcut": "Ctrl+Alt+Space",
  "meeting": { "state": "idle", "title": null, "elapsedSeconds": null } }
```

### VoiceResult

```json
{ "ok": true, "target": "session:local/claude/…", "chars": 82,
  "delivered": "session",        // session | chat | pasted | none
  "error": null }                // "no-speech", "hex-not-running", …
```

The transcript text itself is returned only to the caller of
`StopDictation` when the target is `""` or `chat`; it is never put in a signal
or the log.

### Behaviour added in 1.1

7. **Nothing leaves the machine without a click.** `Send`, `FileTo`, `Upload`,
   `ShareLink` are caller-checked and only ever called from a user action.
8. **Copies, not moves.** Storage never deletes or moves a user file.
9. **Dictation into a session is not submitted.** The text is typed into the
   pane; the user presses Enter.

## Added in 1.2: the conversation

`Sessions1.Transcript(session, limit)` returns

```json
{ "source": "transcript",        // or "none": show the screen instead
  "items": [
    { "kind": "user", "at": "…", "text": "Run the tests" },
    { "kind": "assistant", "at": "…", "text": "Markdown the agent wrote" },
    { "kind": "tool", "at": "…", "tool": "Bash", "text": "cargo test",
      "result": "ok",              // running | ok | error
      "detail": ["first lines", "of the result"], "more": 12 },
    { "kind": "note", "at": "…", "text": "Conversation compacted" } ] }
```

The same object also carries what the session's screen says, for every harness
and machine that has a herdr pane:

```json
{ "source": "screen",             // items came from the screen, not from files
  "activity": { "text": "Compacting conversation… (5m 32s)", "kind": "working" },  // or null; kind: working | done
  "status": { "provider": "FCC LAB", "model": "deepseek-v4.1-flash",
              "contextPct": 27, "contextOf": "1M", "cachePct": 0, "cost": "$12.50",
              "quotaPct": 44, "quotaLabel": "7d", "mode": "bypass permissions", "agents": 1 },
  "draft": "what is typed in its input box" }
```

Every `status` field is optional: it holds what that harness's status lines
show. Screen layouts known: Claude Code (and its wrappers, with or without the
user's own status lines), Codex, OpenCode. A `user` item may carry `detail`
(a slash command's answer). A `tool` item with an empty `tool` is a call the
screen folded ("Ran 1 shell command").

What is left out is what the harness's own terminal leaves out: thinking, side
chains (sub-agents' inner turns), reminders, hook and command machinery. Read
from the harness's transcript files, read-only; Claude Code's format for now
(Claude Code and the wrappers sharing its files), local sessions only. A UI
that gets `UnknownMethod` (a 1.1 daemon) or `"none"` shows the screen tail.

## Added in 1.3: equations

`Daemon1.RenderMath(tex, display, color, scale)` typesets a formula with LaTeX
(`pdflatex`, amsmath) and returns `{ "ok": true, "path": "…/coucou/math/<key>.png",
"width": 58, "height": 20 }` (pixels) or `{ "ok": false, "error": "…" }`.
`scale` is pixels per TeX point of a 10 pt document, in hundredths: the picture
is drawn at the size it will be shown, never stretched. Pictures are cached by
formula, display mode, colour and scale. An inline formula is drawn with a
strut, so its picture is one text line tall and sits on the line when centred
on it. A UI shows the source when the answer is not ok (no LaTeX installed, or
a formula LaTeX refuses).

## Added in 1.4: a session's parts

What a harness shows as its own interface is given as parts of the
`Transcript` object, not as lines of text, so a UI draws them itself:

```json
{ "tasks": { "items": [ { "text": "Track B: acoustic background", "status": "active" } ],   // pending | active | done
             "done": 26, "total": 28, "more": 23 },        // `more`: finished ones not listed
  "agents": [ { "name": "Read the docs", "type": "Explore", "state": "done", "background": false } ] }   // running | done | error
```

and as items of their own kinds:

```json
{ "kind": "tool", "tool": "Edit", "text": "src/main.rs", "result": "ok",
  "diff": { "added": 2, "removed": 1, "created": false, "more": 0,
            "lines": [ { "sign": "-", "text": "    1" }, { "sign": "+", "text": "    2" } ] } }
{ "kind": "question", "questions": [ { "header": "Pick", "question": "Which?", "options": ["A", "B"] } ],
  "answer": "…", "result": "ok" }
{ "kind": "plan", "text": "Markdown of the plan", "result": "ok" }
```

Sources: Claude Code's transcript (TodoWrite, TaskCreate/TaskUpdate, Edit,
Write, MultiEdit, AskUserQuestion, ExitPlanMode, Agent) for a local session;
its screen's task panel for any session (it wins when shown), and
`status.shells` beside `status.agents`. The calls that only keep the task list
are not items. `tasks` is absent when the session has none.

## Added in 1.5: more sources, and progress on the session

- `Transcript` reads a **Claude session on another machine** from its own
  files, over ssh to the target of that machine's herdr profile (one fixed,
  read-only command that prints the tail of the session's file; answers kept
  10 s, an unreachable machine left alone 90 s).
- `Transcript` reads a local **Codex** session from its rollout file: the same
  items, its `update_plan` as `tasks`, `request_user_input` as a `question`,
  the context from its token counts.
- A local **OpenCode** session's `tasks` come from its database (`todo`), read
  only; its conversation still comes from its screen.
- `Session.tasks`: `{ "done": 26, "total": 28, "active": "Track B: …" }` or
  null. Kept by the daemon from the session's task panel (it looks at the
  screens of sessions now and then) and from any `Transcript` call, so a list
  of sessions can show progress.

## Added in 1.6: several conversations, a model for a launch

- `Chat1.Conversations()` lists the saved chat conversations, newest first:
  `[ { "id": "c-lz3k2", "title": "How it began", "turns": 6, "updatedAt": 1796400000 } ]`.
  A UI starts a new one by sending to an id of its own making (letters,
  digits, `-`, `_`, `.`; 64 at most); `Reset(id)` deletes one.
- `LaunchRequest` gains `"model"` (optional): given to the harness as
  `--model` (Claude Code and its wrappers, Codex, OpenCode). `Launch` runs the
  harness's own command from the registry, in a new pane of the chosen space
  or, with no space, in a new space named after the folder; and on another
  machine through herdr. The first prompt is typed once herdr sees the agent
  ready.
