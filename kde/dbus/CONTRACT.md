# The coucoud D-Bus contract, version 1.9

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

## Added in 1.6: rules, typed answers and plans

All three are additive: `ContractVersion` reports `1.6`; a UI that checks only
the major number keeps working.

### Always allow

`Approvals1.DecideAlways(token, request, evidence) -> s` allows the request like
`Decide("allow")` and also records a **rule**, so the same request is allowed
later without a card. Its one out-argument is JSON in every case:

```json
{ "allowed": true, "rule": Rule or null, "why": "rule made" }
```

`allowed` is true whenever the click was accepted, even when no rule was made
(`rule` is then null and `why` says why), because that click allowed the request
itself. A refused call (caller check, token, card not shown, under 600 ms, already
resolved) answers `{ "allowed": false, "rule": null, "why": "…" }`; it never
raises.

```json
{ "id": "rule-3f9a1c2b4d5e", "harness": "claude", "tool": "Bash",
  "match": "cargo test", "cwd": "/home/…/coucou-ffbe",
  "createdAt": "2026-12-04T10:12:00Z" }
```

- `match` is the exact command for any tool but Bash; for Bash it is the
  command's first two words. A command whose first word is an interpreter or a
  wrapper (`bash`, `sh`, `python`, `perl`, `node`, `sudo`, `env`, `timeout`, …),
  or that starts with `VAR=value`, takes the whole command instead: a rule never
  covers "any script run by python".
- `cwd` is the project folder the request came from (the hook's `cwd`, trailing
  slash removed). All four of `harness`, `tool`, `match` and `cwd` must be equal
  for a rule to apply.
- **No rule is ever made** for a command that contains `rm`, `sudo`/`doas`/`su`,
  `curl`/`wget`/`ssh`, `git push`, `mkfs`, `dd`, a pipe, a redirection outside
  the project folder, or a compound command (`;`, `&&`, `||`, `&`, newlines,
  backticks, `$(…)`). The pipe and compound refusals are stricter than the
  minimum this section requires, because the rule's match is only the command's
  prefix: `cargo test | tee /etc/passwd` must not be reachable through a rule for
  `cargo test`.
- The checks run again on every matching request, not only when the rule is
  made: a rule for `cargo test` does not allow `cargo test; rm -rf x`.
- Rules are stored in `~/.config/coucou/allow-rules.json`, mode `0600`, written
  atomically (`{"version":1,"rules":[…]}`; a bare array is also read). A file
  that cannot be parsed is ignored and the daemon starts with no rules rather
  than refusing every agent.

`Approvals1.Rules() -> s` returns the rules as a JSON array of `Rule`.
`Approvals1.RemoveRule(id) -> b` forgets one (caller-checked); false for an
unknown id or a file that could not be written.

**A request a rule matches is decided by the daemon at once, with no presenter
and no card.** It is still announced first (`Requested`), and then
`Resolved(id, "rule", ruleId)` follows. This is the one exception to "nothing
approves without a click" (behaviour 3): the click was the rule's, made when the
rule was created, and every rule can be seen in `Rules()` and removed. The relay
is told `allow`, like any other allow.

### A typed answer

`Approvals1.AnswerText(token, request, text, evidence) -> b` answers a question
with the text the user typed in its "Other…" field. The text is bounded at 2,000
characters; control characters are removed and act as word separators
(`"kde\nworktree"` becomes `"kde worktree"`). The relay is handed the same shape
`Answer` produces, for a request that has one question:

```json
{ "answers": { "Which branch should I target?": "a branch nobody offered" } }
```

A request with several questions is answered with `Answer`, which carries every
question's answer; `AnswerText` refuses it (false) rather than answering
questions the user did not see. The text is never logged or signalled.

### A plan

When Claude Code's `PermissionRequest` is for `ExitPlanMode`, the Request is

```json
{ "id": "r-41", "session": "local/claude/…", "kind": "plan",
  "tool": "ExitPlanMode", "command": null,
  "plan": "## Plan\n\n1. …", "createdAt": "…", "expiresAt": "…",
  "canHandBack": true }
```

`plan` is `tool_input.plan`, verbatim up to 12,000 characters (cut with an
ellipsis), so a UI can show the plan with **Approve** / **Keep planning**.
`Decide` allows or denies exactly as for a permission request, and the session's
`blockedOn` is `approval`. A plan never becomes a rule: approving one is a
decision about that plan.

## Added in 1.6: plan usage

`Usage1.Snapshot()` returns how much of each AI plan the user has is spent:

```json
{ "plans": [
    { "id": "claude", "label": "Claude",
      "windows": [ { "label": "5h", "usedPct": 41, "resetsAt": "2026-12-04T19:00:00Z" },
                   { "label": "7d", "usedPct": 44, "resetsAt": "2026-12-09T08:00:00Z" } ],
      "source": "statusline", "asOf": "2026-12-04T14:02:10Z", "stale": false },
    { "id": "codex", "label": "Codex",
      "windows": [ { "label": "5h", "usedPct": 12.5, "resetsAt": "2026-12-04T21:30:00Z" } ],
      "source": "file", "asOf": "2026-12-04T14:01:55Z", "stale": false } ] }
```

- **A plan the user does not have is absent**, and so is one whose numbers
  cannot be read: no source, no entry. The daemon never sends 0 % for "no data"
  and never estimates a number.
- `usedPct` is 0–100. A source that reports more than 100 (a plan over its
  limit) is shown full.
- `label` is short enough for a pill: `5h`, `7d`; another window length would be
  `90m`, `1d`.
- `resetsAt` is when that window starts again (RFC 3339 UTC).
- **A window whose reset time has passed is left out**: the provider has reset
  it, so the last number is no longer a reading of now. When that leaves no
  window, the whole plan is absent — a stale week-old figure is never presented
  as the current one.
- `source` is `statusline` (Claude Code's status line, through
  `coucou-hook --statusline`) or `file` (Codex's own session files under
  `~/.codex/sessions`). The contract also names `api`; this version makes no
  network call for usage, so nothing produces it.
- `asOf` is when the provider produced the numbers — the status line's arrival,
  or the timestamp of the Codex session event — not when they were read back
  from the daemon's cache.
- `stale` is true when `asOf` is more than 15 minutes old: the numbers are the
  last known ones, and a UI can say so. It does not hide them.
- `Changed(json)` carries the whole snapshot, exactly as `Snapshot` would
  return it, and is emitted **at most once a minute**. A change that arrives
  inside the minute is not dropped: the next tick after the minute sends it. The
  first snapshot of a run is not a change; a UI asks for it with `Snapshot`.
- Nothing here starts a process or opens a credential. Claude's numbers are
  relayed by the hook; Codex's are in the file Codex itself writes. The daemon
  keeps the last Claude numbers in `~/.local/share/coucou/kde-usage.json`
  (0600) so a restart does not blank the gauge.

`ContractVersion` reports `1.6` once a daemon serves this interface. The
interface list at the top of this file is not amended in this section, because
sections are appended: the merge adds `org.coucou.Usage1` (1.6) there.

## Added in 1.7: Mission Control

`Lab1.Snapshot()` returns what the user's Mission Control dashboard last served:

```json
{ "reachable": true, "asOf": "2026-12-04T17:10:00Z",
  "mail": { "unread": 3, "items": [
      { "from": "Ada <ada@example.org>", "subject": "Re: run 4412", "at": "2026-12-04T14:13:27+00:00",
        "id": "4812", "account": "work" } ] },
  "calendar": { "items": [
      { "title": "Group meeting", "start": "2026-12-04T10:00", "end": "2026-12-04T11:00",
        "where": "Room 1", "allDay": false } ] },
  "jobs": { "items": [
      { "cluster": "otter", "name": "h-adress-nvt", "state": "running", "id": "88213",
        "since": "", "elapsed": "01:02:03" } ],
    "clusters": [ { "cluster": "otter", "ok": true, "running": 3, "pending": 12, "failed": 0 } ] },
  "goals": { "items": [
      { "title": "H-AdResS paper", "done": 55, "total": 100,
        "current": "data collected", "ideal": "submitted" } ] },
  "deadlines": { "items": [
      { "title": "Report 2", "due": "2026-12-10", "dueLabel": "in 6 d", "daysLeft": 6,
        "project": "H-AdResS" } ] } }
```

- **A section the dashboard does not serve is absent**, and so is one it serves
  but whose answer held no such list: an absent `jobs` is not a job list with
  zero rows, and a UI can tell.
- `reachable` is whether the **last poll** got an answer, so it goes false the
  first minute the dashboard is down. The last good sections stay in place and
  `asOf` says when they were fetched, so a UI can show them, greyed, with their
  age. `asOf` is `null` before the first answer.
- `mail.items` come from the dashboard's mailbox endpoint; when that endpoint
  fails but the dashboard's summary still carries rows, those are used instead
  and their `at` is `""` — the dashboard's own label is then in `when` (an extra
  field, present only in that case). `unread` is the dashboard's own count for
  the inbox. `unread` is `null` when the dashboard gave neither a count nor rows.
- `calendar.start`/`end` are the agenda day the dashboard names plus the event's
  clock ("2026-12-04T10:00"); a time it does not shape that way is passed
  through as it came. `allDay` is the dashboard's own flag.
- `jobs` is every cluster's jobs flattened. `state` is lowercased
  (`running`, `pending`, `failed`, `cancelled`, …); the list is ordered running,
  pending, failed, then the rest, because the dashboard lists more jobs than the
  40 the snapshot carries. `since` is empty: the dashboard reports how long a job
  has run, not when it started, and the daemon does not derive one. `elapsed` is
  that duration as the dashboard wrote it.
- `jobs.clusters` is the dashboard's own per-cluster summary (the line the old
  Plasma Today card showed): `ok` is whether the scheduler answered, and the
  three counts are what the dashboard reported — `null`, never 0, when it
  reported none. At most 8 clusters travel.
- `goals.done`/`total` are the dashboard's own percentage as a mark out of 100;
  `current` and `ideal` are the two free texts it gives beside it.
- `deadlines` is the list the Plasma Today card shows. `daysLeft` is negative
  when overdue and `null` when the dashboard does not say.
- `id` values are strings, whatever the dashboard used, so a UI has one type to
  handle.
- **Everything is untrusted plain text.** It comes from a service on this
  machine or in the tailnet, not from this repository. The daemon removes every
  control character, collapses whitespace runs and caps each string at 200
  characters (ids, addresses and times tighter), and at 40 items per section. A
  UI draws these strings as text, never as HTML or Markdown.
- **Polling is driven by attention.** A `Snapshot` call keeps the dashboard
  polled for five minutes, at most once a minute; after five minutes with no
  `Snapshot` the daemon stops asking, so an idle desktop makes no request.
  `Changed(json)` carries the whole snapshot, at most once a minute.
- The daemon only ever **GETs** the addresses `missionControl` names in
  `~/.config/coucou/kde.json` (loopback first, then any tailnet address), with a
  five-second budget, no proxy and **no redirects**: an answer from another host
  is not read. Nothing is sent to the dashboard that identifies the user beyond
  the request itself, and nothing from it is written to a file or a log.

`ContractVersion` reports `1.7` once a daemon serves this interface. The
interface list at the top of this file is not amended in this section, because
sections are appended: the merge adds `org.coucou.Lab1` (1.7) there.

## Added in 1.8: history and recap

`org.coucou.Recap1` serves what the daemon remembers of the work the agents
did, and a weekly recap. It is data for any UI: nothing here draws, and nothing
leaves the machine.

### The history file

The daemon appends one JSON object per event to
`~/.local/share/coucou/kde-history.jsonl` (0600; rotated to `<name>.1` once the
file would pass 5 MB, one old file kept). A line holds counts and names only:
never a prompt, a command, a path beyond the project's name, or any text an
agent wrote.

```json
{ "kind": "finish", "at": 1796400000, "harness": "claude",
  "machine": "local", "project": "coucou", "durationSecs": 3600 }
{ "kind": "error", "at": 1796400100, "harness": "codex",
  "machine": "local", "project": "side", "durationSecs": 120 }
{ "kind": "decision", "at": 1796400200, "outcome": "allow",
  "harness": "claude", "machine": "local", "project": "coucou" }
{ "kind": "question", "at": 1796400300, "outcome": "answered",
  "harness": "claude", "machine": "local", "project": "coucou" }
```

- `finish` is a working episode ending (`Done`, an interrupt, or the session
  disappearing); `error` is one ending on an error. `durationSecs` is how long
  it worked. A session silent for two hours is closed at its last event.
- `decision` is an approval resolved: `outcome` is `allow`, `deny`, `rule`,
  `terminal`, `expired` or `gone` (`Resolved`'s vocabulary). A `plan` request is
  a decision too.
- `question` is a question answered (`answered` only; a question that went back
  to the terminal is not an answer).
- `project` is the project register's id, else the working folder's last
  component. `machine` is the registry's machine id; a UI finds its label in
  the Sessions snapshot.

### Stats

`Recap1.Stats(range) -> s`, `range` one of `"today"`, `"week"`, `"month"`,
`"all"` (local midnight and Monday–Sunday weeks). An unknown range is
`org.coucou.Error.Invalid`. The object:

```json
{ "range": "week", "from": "2026-11-30", "to": "2026-12-04",
  "totals": { "sessions": 12, "errors": 1, "workedSeconds": 24840,
              "hoursWorked": 6.9,
              "approvals": { "allow": 9, "deny": 1, "rule": 2,
                             "terminal": 0, "expired": 0, "gone": 0 },
              "questions": 3 },
  "byHarness": [ { "harness": "claude", "sessions": 8, "errors": 0,
                   "workedSeconds": 18000 } ],
  "byMachine": [ { "machine": "local", "label": "This computer",
                   "sessions": 10, "errors": 1, "workedSeconds": 20000 } ],
  "byProject": [ { "project": "coucou", "sessions": 7, "errors": 0,
                   "workedSeconds": 15000 } ],
  "byDay": [ { "date": "2026-11-30", "sessions": 3, "errors": 0 } ],
  "busiestHour": 14,
  "longestSession": { "seconds": 7200, "harness": "claude",
                      "machine": "local", "project": "coucou" } }
```

- `sessions` counts finishes; `errors` counts errors; `workedSeconds` is the sum
  of both durations, and `hoursWorked` the same to one decimal.
- `approvals` counts every decision outcome; `questions` counts answered
  questions.
- `byHarness`, `byMachine` and `byProject` hold the finishes and errors of
  each key, busiest first (ties by name). A key with only approvals is absent.
  `byMachine` carries the machine's label.
- `byDay` is one bar per local day from `from` through `to`, zeros included, for
  a bar chart. For `all` the first day is the earliest event's.
- `busiestHour` is the local hour (0–23) with the most finishes and errors,
  the earliest on a tie; null when there are none. `longestSession` is the
  longest of them, null when there are none.
- `from` and `to` are local dates. `week` runs from Monday to today; `month`
  from the first to today; `today` is one day; `all` starts at its first event.

### Week

`Recap1.Week(offset) -> s`: the week `offset` weeks before the current one
(0 = this week; 0–520, else `org.coucou.Error.Invalid`). The whole Monday–Sunday
week is counted, so an offset of 0 includes its remaining days as zeros.

```json
{ "weekStart": "2026-11-23", "weekEnd": "2026-11-29", "offset": 1,
  "stats": { … the Stats object, range "week" … },
  "facts": [ "Most of the work was on PCKR258",
             "12 approvals, all allowed",
             "9 sessions, 6 h 48 min with agents" ] }
```

`facts` are two or three plain sentences chosen by rule, each a fixed template
with numbers — never generated text: the busiest machine when there were
sessions; the approvals when there were any ("all allowed", "all in the
terminal", or allowed/denied/terminal counts); and the session count with the
time worked. An empty week says only `"No activity this week."`.

`ContractVersion` reports `1.8` once a daemon serves this interface; the
interface list at the top of this file is amended by the merge, as sections are
appended.

## Added in 1.8: chat models, regenerate, persona

Additive: `ContractVersion` reports `1.8`, and a UI that only reads `Models`,
`Send` and `History` keeps working exactly as before.

### A model inside a provider

`Chat1.ModelsOf(provider)` returns the models one provider can run:

```json
[ { "id": "claude-code:default", "label": "Default (the harness's own)", "current": true },
  { "id": "claude-code:opus",    "label": "Opus", "current": false },
  { "id": "claude-code:sonnet",  "label": "Sonnet", "current": false },
  { "id": "claude-code:haiku",   "label": "Haiku", "current": false } ]
```

- `provider` is a `ChatModel`'s `provider` field (`claude-code`, `fcc-claude`,
  `claude-omni`, `anthropic`, `openai`, `google`, `openrouter`, `cursor`,
  `copilot`, `ollama`, `lmstudio`, `custom`). Another string is
  `org.coucou.Error.NotFound`, never an empty list: a UI must be able to tell a
  typo from a provider with nothing to offer.
- Every `id` is `<provider>:<model>` and is what `Send(model)` and `SetModel`
  take. The model part is 1–100 characters of letters, digits and `. _ : / @ -`
  `[ ]`; anything else is `org.coucou.Error.Invalid`.
- Where the list comes from, without a request the daemon does not already make:
  a harness lists its own default and the aliases Claude Code takes (`opus`,
  `sonnet`, `haiku`); Anthropic lists its default and the three ids the Claude
  Code picker already offers, which the API accepts unchanged; OpenAI and Google
  list the API default and `:subscription` (the CLI's own choice); OpenRouter
  its default; Cursor and Copilot `:subscription` only; a local server its
  default and the models its last probe listed. A provider with nothing
  knowable still lists its default.
- `default` means the provider's own choice: for a harness, no `--model` at all
  (the harness picks); for an API, the model in the user's settings; for a
  local server, the model picked in Settings → Local models. A named model is
  passed on: a harness gets `--model <model>`, an API or server its request's
  model.
- `current` marks the model in use. At most one row in a list carries it; none
  does when the conversation is on another provider.

### Regenerate

`Chat1.Regenerate(conversation) -> turn` drops the last assistant turn and
answers the last user turn again with the conversation's current model (the
model its last turn used, not whatever was chosen since). It returns the new
turn id at once and the answer streams as `Delta`, then `Done` or `Failed`, like
`Send`'s.

- The question stays where it was, with its files: they must still be readable,
  or the call is `org.coucou.Error.Invalid` and **nothing changes** (the answer
  stays).
- `org.coucou.Error.Unavailable` while a turn is streaming in that conversation.
- `org.coucou.Error.Invalid` when the conversation has no question to redo.
- Caller-checked, like `Send`.

### Persona

`Chat1.Persona() -> s` is the persona every provider is given, `""` when unset;
`Chat1.SetPersona(text)` remembers one (2000 characters at most, control
characters other than a line break and a tab dropped, surrounding whitespace
trimmed, the rest as typed). Caller-checked. It lives in
`~/.config/coucou/chat.json` beside the model choice, and is never logged and
never put in a signal.

It is given in the way each provider takes one:

- a **harness** gets it appended to the `--system-prompt` it runs with, on every
  print-mode run (each run is a new process);
- an **API, subscription or local** provider gets it on top of the first
  question of the conversation it keeps, because that is the one place this
  daemon can add a system-level instruction without editing upstream's request
  builder.

The persona is fixed when that history is built: a new conversation, a
`Regenerate`, or a restored conversation after a restart carry the persona in
force at that moment. Changing it does not rewrite a history a provider already
holds; the next conversation does.

## Added in 1.9: files offered from the desktop

`Daemon1.OfferFiles(paths)` holds local files for a UI's Drop page (from
`coucouctl drop`, the Dolphin "Send to Coucou" action): JSON
`{ "id": "drop-…", "files": [ { "path", "name", "size" } ] }`, announced by
`FilesOffered(json)`; `OfferedFiles()` returns the last one. Not
caller-checked: nothing is copied, moved or uploaded, the user still chooses
where on the Drop page.
