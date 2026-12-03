# Coucou, native on KDE: assessment and implementation design

Status: **approved 2026-12-03; Phase 0 passed; Phase 1 under way.** Supersedes
`docs/PLAN-KDE-NATIVE.md` (2026-11-30), which kept the web island inside a
widget. The request now is the opposite: take Coucou apart and rebuild it as a
KDE application.

Companion documents:
- `docs/kde/FEATURES.md`: the complete feature catalog (about 430 entries).
- Private working notes (not in git): the backend module map and the
  agent/herdr survey this design is based on.

Evidence labels: **[V]** read or measured directly, **[T]** reported by a
survey agent from source, not independently re-checked, **[A]** analysis,
**[H]** hypothesis that a spike must confirm, **[?]** unknown.

---

## 1. What is being decided

Whether to stop shipping Coucou's web UI on this desktop and rebuild the
product as: one headless daemon, a native Plasma widget, a native settings
window, and native glue to herdr, Hex, the agent harnesses, Mission Control and
cloud storage.

The scientific-workflow question behind it: *can one panel object give a
correct, per-session picture of every agent on every machine, and let a
decision (approve, answer, reply, launch, file a result) be made from it in one
step?* Today's build cannot, for structural reasons listed in section 2.

## 2. Assessment of the current code

### 2.1 Size and shape [T]

| Part | Lines | Role |
|---|---|---|
| `windows/src` (TypeScript) | 30,576 | The whole UI **and the session model** |
| `windows/src-tauri/src` (Rust) | 50,326 (about 15,700 are tests) | Hook server, installers, chat, integrations, dictation, phone link, window shell |
| `windows/hook` (Rust) | 1,970 | `coucou-hook`, the relay every agent calls. No UI dependency |
| `linux/plasma` (QML, this fork) | about 1,500 | The current widget |

Rust coupling to the web UI framework (Tauri):

| Rating | Lines | Share | Meaning |
|---|---|---|---|
| none | 25,386 | 50 % | Pure logic: reusable as is |
| light | 17,647 | 35 % | Uses the app handle only to emit events, read settings, spawn tasks |
| heavy | 7,293 | 15 % | Windows, webviews, tray, geometry: dropped in a native build |

### 2.2 Why the current KDE build is a wrapper [V][T]

1. **The UI runs twice.** The app creates four web views at start (island,
   settings, desktop Mochi, dictation pill), hidden, about 1.1 GB. The widget
   then shows the same web island again in its own web engine, about 290 MB.
2. **The session model lives in the web page.** Rust forwards each hook event
   raw. Sessions, the approval queue, diffs, plan usage and recap totals are
   built in TypeScript inside that page. Nothing native can ask "what sessions
   exist".
3. **One pill per agent kind, not per session.** Two Claude Code sessions
   overwrite each other. This is the opposite of how the work is done here.
4. **herdr is polled through its command line in three places** (island, hub
   page, widget) although herdr has a socket API with a one-call snapshot and
   an event subscription.
5. **Dictation loads a second speech model.** Coucou's Parakeet costs about
   1.3 GB in the main process while Hex already runs its own on the GPU.
6. **No agent hook is installed on this machine**, so every card seen so far
   came from a hand-made test.
7. **Stability.** The service has exited cleanly four times in three days,
   after 7 minutes to 14 hours, with nothing in its log. The release build
   aborts on any panic, which would drop open permission requests.

Measured cost today: about 2.4 GB resident (peaks to 2.7 GB) for the app, plus
the widget. Target for the rebuild is in section 9.

### 2.3 What is worth keeping [T][A]

- `coucou-hook` and the relay protocol (`pipe.rs`): small, tested, agent-facing.
- The hook installers for twelve agents (`hooks.rs`, `agents.rs`,
  `config_file.rs`): upstream maintains these as the agents change their
  formats. This is the most valuable thing to keep merging.
- Chat providers (`chat.rs`, `claude.rs`, `cli_relay.rs`, `openai_compat.rs`,
  `local_chat.rs`), service pollers (`integrations.rs`, `github.rs`,
  `calcom.rs`), recap, settings, secrets, the phone link core (already written
  against traits), the shortcut portal client.

### 2.4 What goes [A]

| Dropped | Lines | Replaced by |
|---|---|---|
| Web UI (`windows/src`) | 30,576 | Native QML |
| Window shell (`lib.rs`, `island.rs`, `desktop.rs`, `tray.rs`, `flow/pill.rs`, layer-shell FFI) | about 4,300 | Plasma widget, layer-shell QML window |
| `bridge.rs`, `kde.rs`, `theme/kde.ts` (this fork) | about 1,300 | Not needed: the UI is the desktop's own toolkit |
| Dictation, speech models, notetaker (`flow/`, `speech/`, `notes/`) | about 6,400 | Hex |
| `spotify.rs` | 2,106 | Plasma's own media (MPRIS), already used by the widget |
| `mail/` (Outlook, Windows-only in effect) | 2,392 | Mission Control mail |
| `update.rs` installer path | part of 1,024 | A notice that upstream has a release |

## 3. Options

| | A. Keep the wrapper (30 Nov plan) | B. Clean-room rewrite | **C. Native UI on a daemon that reuses upstream's Rust** |
|---|---|---|---|
| Native feel | Themed web page | Full | Full |
| Per-session model, herdr events, multi-machine | Needs deep edits to the web page | Yes | Yes |
| Upstream backend fixes (hook formats, providers) | Merge | Lost | Merge, files untouched |
| Upstream UI changes | Merge | Lost | Ported by choice |
| New code | Small | Largest | Large, but only the parts that never existed natively |
| Memory | about 2.4 GB | small | small |

**Recommendation: C.** Confidence: high on the direction, medium on the reuse
mechanism (section 5.2), which the first spike settles before anything is built
on it.

The cost to accept knowingly: after the switch, a feature upstream adds to its
web island does not arrive by merge. It is read in the changelog and rebuilt
natively if wanted. Backend changes still merge.

## 4. Target architecture

```
 agents (claude, fcc-claude, codex, opencode, agy, …)        herdr server(s)
        │ hook events, permission requests                       │ socket: snapshot + events
        ▼                                                        ▼
   coucou-hook ──unix socket──►  ┌──────────────── coucoud ─────────────────┐
                                 │ session registry   approvals   harnesses │
   Hex  ◄──── CLI/JSON ────────► │ chat   services   storage   lab   quota  │
   Dropbox, rclone ◄───────────► │ companion state   recap   settings       │
   Mission Control ◄── HTTP ───► └───────────────┬──────────────────────────┘
                                                 │ D-Bus (session bus)
        ┌──────────────┬───────────────┬─────────┴──────┬───────────────┐
        ▼              ▼               ▼                ▼               ▼
  Plasma widget   Coucou window   desktop companion   KRunner     Dolphin menus,
  (panel + popup) (Kirigami)      (layer-shell)       runner      notifications
```

One process owns the truth. Every surface is a thin view over D-Bus. No web
engine anywhere.

### 4.1 Components

| Component | Tech | Purpose |
|---|---|---|
| `coucoud` | Rust, systemd user service, D-Bus activated | Everything stateful |
| `coucou-hook` | Rust, unchanged plus two fields | Relay called by agents |
| `coucouctl` | Rust, thin D-Bus client | Debugging and scripting: `status`, `sessions`, `events`, `approve` is deliberately absent |
| Plasma widget `org.coucou.panel` | QML | Companion in the panel; the popup |
| Coucou window | Kirigami QML with a small host binary | Settings and the larger pages |
| Desktop companion | QML layer-shell window in the same host | The character leaving the panel |
| KRunner runner | D-Bus runner served by `coucoud` | Jump to a session, ask, launch |
| Service menus | `.desktop` files calling D-Bus | Dolphin: send to session, file to project, copy link |
| `coucou.notifyrc` | KNotifications config | Each alert type configurable in System Settings |

### 4.2 Which KDE service replaces which Coucou part

| Coucou | KDE-native replacement |
|---|---|
| Island (compact) | Widget in the panel: character, counts, one line of ticker |
| Island (expanded) | Widget popup, Plasma surface, real blur |
| Alerts opening the island | Popup opens and a KNotification fires (action: Open only) |
| Tray icon and menu | The widget and its context menu |
| Theme code | `Kirigami.Theme`: colours, fonts, radius, light/dark for free |
| Global shortcuts | Shortcut portal (existing client), listed in System Settings |
| Settings window | Kirigami pages (`FormCard`), same look as System Settings |
| Secrets | Secret Service (KWallet), unchanged |
| Spotify card | Plasma MPRIS model |
| File pickers | Portal file dialog |
| Desktop Mochi window | `org.kde.layershell` QML window |
| Phone alerts | KDE Connect notification mirroring (a phone is paired) |
| Dictation, notes | Hex (section 6.4) |
| Self-update | None; a notice with the merge procedure |

## 5. The daemon

### 5.1 Data model (the piece that does not exist today)

```
Machine      local | a herdr machine (label, reachable, last seen)
Workspace    herdr workspace (id, label, project?)
Pane         herdr pane (id, tab, cwd, title)
Harness      kind + variant, from the harness registry (5.4)
Project      name, folders, herdr workspace labels, cloud targets (6.5)
Session      key = (machine, harness variant, session id)
             pane?, project?, cwd, transcript path, title, model, route
             state: idle | working | blocked(approval | question) | done | error
             steps (ticker), diffs, started, last activity, usage?
Request      id, session, kind (permission | question), tool, command, shown, expires
```

A session is fed by up to four sources, merged by key:

| Source | Gives | For |
|---|---|---|
| Hook events (`coucou-hook`) | tools, prompts, permission requests, finish, errors | Agents with hooks |
| herdr events | pane structure, status, session id, transcript path | Every agent herdr detects, hooks or not |
| Transcript files (read-only, on demand) | title, model, token counts | Harnesses whose path is known |
| Remote herdr | the same, per machine | Sessions elsewhere |

Matching a hook session to a pane uses, in order: the pane id the relay already
forwards (unused today), herdr's `agent_session`, then process ancestry.

### 5.2 Reusing upstream's Rust without editing it [H]

The aim is that files under `windows/` stay byte-identical to upstream so
merges stay clean.

- A new crate `kde/core` includes upstream modules by path
  (`#[path = "../../windows/src-tauri/src/pipe.rs"] mod pipe;`).
- The 50 % with no UI dependency compile as they are.
- For the 35 % that use the app handle, `kde/shim` is a small crate named
  `tauri` inside this workspace only. It provides the handful of items those
  modules use (`AppHandle`, `Emitter`, `Manager`, `State`, `async_runtime`, a
  no-op `command` attribute) and routes `emit` into the daemon's own event bus.
- The 15 % that are windows and webviews are not included.

If the shim does not hold for a module, that module is copied into `kde/` and
maintained there, and the merge cost for it is accepted and written down. The
first spike measures how many modules that is.

### 5.3 Approvals

- Requests queue per session. Several can wait at once.
- A UI registers as a **presenter** on the bus. The daemon acknowledges a
  request to the relay only while a presenter is alive and has reported the
  card as shown. No presenter: the request is handed back to the terminal at
  once. Claude Code is never blocked.
- One answer wins. `Resolved(id, outcome, by)` goes to every surface, so a
  second card can no longer stay up.
- A notification carries **Open** only. Allow and Deny exist only on the card.
- Every decision is logged with its source surface, pointer type and delay
  since the card appeared.
- A daemon crash closes the relay's connection, which falls back to the
  terminal. The service restarts always, with a systemd watchdog. The daemon is
  built with unwinding panics and task-level isolation.

### 5.4 Harness registry

Harness variants are data in `~/.config/coucou/harnesses.toml`, not code:

```toml
[[harness]]
id = "fcc-claude"
kind = "claude"                       # hook format and installer to use
label = "Claude (fcc)"
detect = { env = { CLAUDE_CONFIG_DIR = "*/.claude-fcc" } }
config_dir = "~/.claude-fcc"          # where hooks are installed
launch = ["fcc-claude"]
resume = ["fcc-claude", "--resume", "{session}"]
transcripts = "~/.claude/projects"    # shared with claude on this machine
quota = "none"
```

Shipped entries: `claude`, `fcc-claude`, `claude-omni`, `codex`, `opencode`,
`agy`, `gemini`, and upstream's others. The registry drives detection, the
label and unit of a session, the hook installer target, the launch and resume
commands, and the quota source. Adding a harness or a variant is an edit to
this file.

Per harness on this machine [T]:

| Harness | Installed | Approvals possible | Hook installer | Notes |
|---|---|---|---|---|
| Claude Code | yes | yes, and questions | exists | A third-party permission hook already sits in the same slot |
| fcc-claude | yes | yes | **missing**: add via registry | Shares transcripts with Claude Code |
| claude-omni | not here | yes | missing | Unrecognised by today's code |
| Codex | yes | yes | exists | Same third-party hook present |
| OpenCode | yes | yes | exists (plugin) | herdr already reports its state |
| Antigravity (`agy`) | yes | shell commands only | exists, off by default | |
| Gemini CLI | not here | status only | exists | No herdr integration target |

### 5.5 herdr link

- Connect to herdr's socket; `session.snapshot` at start; `events.subscribe`
  for pane, tab, workspace and agent changes; reconnect with backoff; fall back
  to the command line only if the socket is absent.
- Remote machines: the same through `herdr --machine`, on their own timer so a
  slow link never delays the local list. Whether herdr's per-machine forwarding
  sockets carry events is a spike question [H].
- Actions: focus, reply, keys, read screen, start an agent, split, rename,
  close (confirmed in the UI), drop files as text into the pane.
- Launch becomes "pick a project, a harness, a machine, optionally a worktree,
  and a prompt": split, start, prompt. No new terminal window.
- Coucou reports back into herdr (`pane report-metadata`): for example "waiting
  for approval: Bash", so herdr's own sidebar shows it.
- The daemon checks herdr's protocol number and refuses politely on a mismatch.

### 5.6 D-Bus surface

Bus name `org.coucou.Daemon`. Interfaces, each versioned:

| Interface | Reads | Signals | Actions |
|---|---|---|---|
| `Sessions1` | `Snapshot` | `Changed`, `Removed` | `Focus`, `Reply`, `SendKeys`, `ReadScreen`, `Launch`, `Resume`, `Close`, `DropFiles` |
| `Approvals1` | `Pending` | `Requested`, `Resolved` | `RegisterPresenter`, `Shown`, `Decide`, `Answer`, `HandBack` |
| `Chat1` | `Models`, `History` | `Delta`, `Done` | `Send`, `SetModel`, `Reset` |
| `Harnesses1` | `List` | `Changed` | `PreviewInstall`, `ApplyInstall`, `Remove` |
| `Storage1` | `Status`, `Recent` | `JobProgress` | `FileTo`, `Upload`, `ShareLink` |
| `Voice1` | `Status`, `History`, `Meetings` | `StateChanged` | `Toggle`, `DictateTo`, `RecordMeeting`, `StopMeeting` |
| `Services1` | `List` | `Updated` | `Refresh`, `Open` |
| `Lab1` | `Mail`, `Agenda`, `Jobs`, `Deadlines` | `Updated` | `MarkRead`, `Capture`, `DeadlineDone`, `JobHold`, `JobCancel` |
| `Companion1` | `State`, `Units` | `Reaction` | `Poke`, `SetCompanion` |
| `Settings1` | `Get` | `Changed` | `Set` |
| `org.kde.krunner1` | | | KRunner queries |

Snapshots travel as versioned JSON strings; small values are typed.

**Security decision.** Any program running as the user can talk on the session
bus, and agents run shell commands as the user. So the sensitive group
(`Decide`, `Answer`, `ApplyInstall`, `Launch`, secrets) is accepted only from
callers whose executable is the Plasma shell or Coucou's own UI host, checked
through the bus. `coucouctl` has no approve command. This is defence in depth,
not a sandbox: a program that can drive the desktop can still click. Decisions
are logged so a wrong one is traceable.

## 6. Integration designs

### 6.1 Agents and harnesses (request 3)

- Per-session rows everywhere, with harness variant, model and route shown.
- Hook install for every registry entry through the existing safe writer:
  backup, merge, diff shown, confirm. Other tools' hooks in the same slot are
  preserved, and the interaction with the existing third-party permission hook
  is tested before anything is installed (spike 4).
- Sessions page: every transcript the harnesses keep, searchable, with
  **Resume** into a herdr pane.
- Quota and route awareness as "fuel gauges": Claude (status-line data), Codex
  (existing reader). Others (fcc gateways, OpenCode plan, Antigravity, shared
  API keys with rate limits) need a reader each; which of them expose usage is
  unknown [?] and is investigated per route before being promised.
- Chat can use any registry harness as a provider (`claude -p`, `fcc-claude
  -p`, `codex`, `agy`), plus API keys and OpenAI-compatible servers as today.

### 6.2 herdr (request 4)

Covered by 5.5. In the UI: Home groups sessions as machine, workspace, session,
the same tree herdr shows; a session's row is the single place for its state,
its waiting card, its screen tail, reply box and unit.

### 6.3 Mission Control

Reads: mail with highlights, agenda, cluster jobs, deadlines, party and units.
Writes, each from a click: mark read, capture, deadline done, job hold or
cancel (confirmed). Addresses come from settings, tried in order. Credentials
stay on the dashboard. Text from mail and calendar is shown as plain text.
Later, optionally, the dashboard reads sessions from `coucoud` instead of
running its own herdr wrapper, so there is one source.

### 6.4 Hex for everything voice (request 2) [V]

Hex 3.5.2 runs here as a service with a JSON command line.

| Coucou feature | With Hex |
|---|---|
| Flow dictation | Hex's own shortcut. Coucou's dictation key is removed |
| Dictation history, statistics | `hex history`, `hex history stats` |
| Dictionary | `hex vocabulary` |
| Snippets, styles, clean-up | Hex's Output steps and `hex commands` |
| Notetaker | `hex meetings` (list, show, search, record, stop) |
| "OK Coucou" wake phrase | Dropped. Replaced by a **voice ask** shortcut: Hex records and returns the transcript, Coucou's chat answers |
| Dictation pill window | The companion shows listening and transcribing |

New, because both ends are scriptable:
- **Dictate to a session**: record with Hex, send the text to a chosen herdr
  pane, whatever window has focus.
- Meeting transcript to a project: save into its cloud folder, or hand to an
  agent.
- A Voice page: history, vocabulary, meetings, with a button into Hex's own
  window for its settings.

Note: Hex's dictation shortcut and Coucou's chat shortcut are both
Ctrl+Alt+Space today. Coucou's moves.

### 6.5 Cloud storage (request 6) [V]

State of this machine: the Dropbox client runs and its command line gives sync
status and share links; Google Drive is the rclone remote `gdrive:`, mounted by
a user service onto an external drive, currently not mounted; `dbxcli` is not
installed here.

One `storage` module with providers behind one interface:

| Provider | Status | Put a file | Link | Notes |
|---|---|---|---|---|
| Dropbox client | `dropbox status`, `filestatus` | copy into the synced folder | `dropbox sharelink` | Primary here |
| rclone remote | mount state, `rclone about` | `rclone copyto` as a job with progress | `rclone link` | Google Drive, and any other remote |
| `dbxcli` | n/a | `dbxcli put` | n/a | For machines without the client |

Built on it:
- **Projects.** A project maps herdr workspace labels and working folders to
  its cloud folder (for example a numbered research folder). Stored in the
  existing project register.
- **Storage card** on Home: sync state, mount state, space left, last files.
- **Drop anywhere on the widget**, then choose: a session, the chat, "file to
  project", "upload to Drive", "copy link".
- **Recent results** per project: new files in its cloud folder, with open,
  reveal in Dolphin, copy link, send to a session.
- **Dolphin** context menu: the same actions on any file.
- Guardrails: nothing uploads without a click; large files and raw trajectory
  formats ask first; names that differ only by case are refused; nothing is
  ever deleted.

## 7. The native UI

### 7.1 Surfaces

- **Panel**: the companion (Moogle or a Camp unit), a state dot, a count, and
  optionally one line of what the focused session is doing.
- **Popup**, header like the original: Home, Chat, Drop, New session, then
  settings, sound, pin, close.
  - Home: a waiting card on top when there is one; sessions tree; mail that
    matters; today; storage; services.
  - A session opened: steps, diff viewer, screen tail, reply, answer keys,
    open in herdr.
- **Coucou window**: Sessions (history, resume), Harnesses and hooks, Chat
  models and keys, Services, Voice, Storage and projects, Mission Control,
  Companion and units, Shortcuts, Sounds, Recap, About.
- **Desktop companion**: the character on the desktop above windows, click
  through outside its body.

### 7.2 The character

The fork already draws a Camp sprite everywhere and the original Mochi's
outfits are not visible. The native companion is sprite-based: states,
reactions (poke, slap, dizzy, love), particles, badge, sleep after idle, the
original sounds. The wardrobe is the unit picker. Each session keeps its own
unit, assigned in the daemon so every surface agrees. Art is fetched at run
time from Mission Control and never shipped.

Mochi himself is drawn in code upstream. Porting that drawing to QML is
possible but is not in this plan unless asked for (decision 2).

### 7.3 Rules carried over from upstream

Never approve or send without an explicit click. Never block an agent. Never
overwrite another program's config without backup, diff and confirmation. No
telemetry. Secrets only in the keyring. English first; strings written so
translation can be added.

## 8. Feature disposition

The full list is `docs/kde/FEATURES.md`. Summary by area:

| Area (entries) | Rebuilt natively | Reused in daemon | Replaced by | Later | Dropped |
|---|---|---|---|---|---|
| Island: modes, header, 22 views, pills, ticker, diff (69) | Panel, popup, cards, diff, ticker, keys | diff and plan parsing ported to Rust | Notifications for alerts | | Three placeholder views, zoom and monitor handling |
| Character (60) | States, reactions, sounds, units, desktop companion | Unit assignment | Unit picker for the wardrobe | Eye tracking | Mochi's outfits and code-drawn body (decision 2) |
| Agent sessions (66) | Per-session rows, cards, launch, resume | Relay, installers, recap, plan usage | herdr for launch, focus, drop | Remote approvals | One-pill-per-kind model |
| Chat (19) | Chat view, model picker, attachments | All providers | | Stop, regenerate, copy (absent upstream too) | |
| Dictation, notes, voice (37) | Voice page | | Hex | | Coucou's speech stack, wake phrase |
| Mail (11) | Mail card and page | | Mission Control | Drafting | Outlook pages |
| Pills and services (65) | One generic service card | All pollers | Plasma media for Spotify | WhatsApp | |
| Phone link (10) | | Core kept compiling | KDE Connect for alerts | Android link, Botan | |
| Settings (22 pages, 42 keys) | Kirigami pages | Settings store | Widget config for widget-only options | | Windows and Mac-only settings |
| Shortcuts (9 global, 13 in-popup) | In-popup keys, including real Y/N on a focused card | Portal client | System Settings | | Dictation key |
| Misc | What's new for this build | | Merge notice for updates | | Tray, autostart plugin, bridge |
| New in this design | Sessions history, storage, projects, voice-to-session, KRunner, Dolphin menus, fuel gauges, multi-machine | | | | |

Mac-only upstream features (Memory, "Mochis" agents, room, Coucoudoro,
screenshots and others listed in the catalog) are out of scope; several have a
natural counterpart here later (Mochis as herdr-spawned agents).

## 9. Targets

| Measure | Today [V] | Target |
|---|---|---|
| Resident memory, all Coucou processes | about 2.4 GB plus 290 MB in the shell | daemon under 80 MB, widget under 40 MB added to the shell |
| Idle CPU | 0 to 30 % of a core | under 0.5 %, event-driven |
| Sessions shown | one per agent kind | every session on every reachable machine |
| Time from request to card | bounded by an 800 ms race | under 300 ms with the popup closed |
| Unexplained exits | four in three days | none in a week, restart on any exit |

## 10. Implementation plan

Each phase ends at a gate. A failed gate stops the phase and is reported.

### Phase 0. Spikes (small; decides whether the design stands)

| # | Question | Pass |
|---|---|---|
| 1 | Do upstream modules compile headless through the shim, and do their tests run? | Relay, installers, herdr, recap and chat stack build without GTK or WebKit; count of modules needing a copy is written down |
| 2 | Does herdr's event stream cover status changes, and do remote machines work through it? | A watcher logs every pane and status change for an hour with no polling; remote answer known either way |
| 3 | Can a pure-QML widget call and listen on D-Bus fast enough? | Snapshot of 50 sessions applied without visible lag; popup opens in under 150 ms |
| 4 | Full approval path, and coexistence with the permission hook already installed | Throwaway agent: card shows the real command, Deny and Allow work, no presenter means the terminal asks within a second, both hooks behave predictably |
| 5 | Hex round trip | Speech recorded by Hex lands as text in a chosen herdr pane |
| 6 | Layer-shell companion from QML | Character sits above windows, click-through outside its body |

### Phase 1. The daemon (large)

Contract first: the D-Bus interface files are written and frozen, and
`coucoud --mock` replays a recorded fixture so UI work can start at once.
Then: registry, relay server, approvals with presenters, herdr link, harness
registry and installers (including variants), `coucouctl`, service unit, logs.

Gate: with hooks installed for the five harnesses on this machine, `coucouctl
sessions` matches herdr for a working day, including two concurrent sessions of
one harness; a killed daemon never blocks an agent.

### Phase 2. Widget, and the switch (large)

Panel companion, Home, session detail, approval and question cards, reply and
keys, launch form, notifications, sounds.

Gate: a day of real work with only the native widget. Then the old widget, the
bridge and the Tauri service are removed from this machine. The wrapper is gone
at this point.

### Phase 3. Chat, drop and storage (medium)

Chat view with streaming and model picker; drop zones; storage providers,
projects, storage card, recent results, Dolphin menus.

Gate: a file dropped on the widget reaches, in turn, a session, the chat, a
project folder and Google Drive, each verified at its destination.

### Phase 4. Voice through Hex (small)

Voice page, voice ask, dictate to a session, meetings to a project. Coucou's
dictation key removed.

### Phase 5. Coucou window and the rest of the catalog (medium)

Kirigami pages, services cards, recap, unit picker, sessions history with
resume, KRunner runner, desktop companion, what's new.

Gate: the catalog checklist: every entry marked rebuilt, reused, replaced,
later or dropped, checked on screen.

### Phase 6. Mission Control writes and fuel gauges (medium)

### Phase 7. Remote machines and phone (medium, then ongoing)

Remote status, then remote approvals through a small forwarded relay per
machine; KDE Connect; later the Android link and WhatsApp. Fork edits under
`windows/` are reverted so that tree equals upstream, and the merge procedure
is rewritten for the new layout.

### Order and parallel work

0, then 1. After the contract is frozen in phase 1, phases 2 to 5 can be worked
in parallel by separate agents in herdr panes against the mock daemon, one
phase each, with this document as the brief and the gate as the acceptance
test. 6 and 7 follow 2.

### Repository layout

```
kde/
  dbus/        interface files (the contract)
  shim/        the stand-in crate for the UI framework
  core/        upstream modules included by path, plus the seam
  daemon/      coucoud: registry, links, storage, voice, lab, dbus
  ctl/         coucouctl
  widget/      org.coucou.panel (QML)
  app/         Coucou window and desktop companion (QML, small host)
  integration/ notifyrc, service menus, runner file, service unit, installer
windows/       upstream, untouched after phase 7
```

## 10a. Phase 0 results (2026-12-03): all six spikes pass

Reports in `kde/spikes/<n>-*/REPORT.md`; spikes 1 and 2 were re-checked by the
coordinator from the raw evidence.

| Spike | Result | What it changes in this design |
|---|---|---|
| 1 Shim | Upstream's relay, installers, herdr, recap, settings, secrets, chat stack, service pollers and phone link build headless with zero edits under `windows/`; 524 upstream tests pass; no GTK/WebKit linked. A 414-line `tauri` shim; 979 upstream lines copied (mostly the plain half of `platform/linux.rs`). | 5.2 confirmed. Global shortcuts (`portal.rs`, `shortcuts.rs`) cannot be reused and are written natively. CI against upstream `main` is required: a reused module can start naming a dropped one. `HUB_LABEL`, `WINDOW_LABEL`, `Shared` and `Bindings` are pinned copies, guarded by tests. The daemon uses upstream's paths (`~/.config/coucou`, `coucou.sock`), so it replaces the Tauri app on this machine rather than running beside it. |
| 2 herdr | 10 of 10 status changes over 42 min, about 7 KB/h, 0.01 % CPU, no polling. `pane.updated` alone reports none. herdr closes a connection after one request. Remote: `--machine … api snapshot` works (0.5–1.4 s); no remote events. | 5.5 revised: **two connections**, a permanent topology stream and a status stream (one `pane.agent_status_changed` per pane) rebuilt from a fresh snapshot when panes change, new before old. `unknown` plus `released` means the agent left; `done → idle` is "seen", not activity. Remote machines are a snapshot loop on their own timer. Variants come from `pane.process_info` argv and environment variable **names**; values are never stored. |
| 3 QML/D-Bus | 50 sessions at 10 Hz with no drops; 1–3 ms calls; 1.3 ms to a row; 1.6 % CPU; also works outside Plasma. | 5.6 confirmed, JSON snapshots preferred. Signals need the undocumented `dbus<Member>` property dispatch: one shared watcher file, re-tested on Plasma upgrades. The caller check cannot tell Coucou's widget from other widgets (all are `plasmashell`), and allowing an interpreter is a bypass: the Coucou window is a **dedicated binary**, never `qml`. |
| 4 Approvals | Deny and Allow through the upstream relay work next to the existing third-party hook; with no app the relay gives up in 2 ms. The relay already sends the herdr pane id. | 5.3 confirmed. The agent shows its own prompt while the hook waits; first answer wins, so "relay closed" clears every card. |
| 5 Hex | File transcription 0.6 s; text into a chosen pane in 2 ms without moving focus. | 6.4 confirmed: `hex dictation start` / `stop --print --json` then `herdr pane send-text`. |
| 6 Layer-shell | Above windows, no keyboard, walks at about 5 % of a core; 158 MB as its own process. | The desktop companion is a window of the Coucou window's process, not its own. |

## 11. What would change this plan

- Spike 1 shows most "light" modules cannot go through the shim: the daemon
  copies them instead, and upstream merges become a per-release review. The
  rest of the design stands.
- Spike 3 fails: models move into a small compiled QML plugin.
- Spike 4 shows two permission hooks cannot coexist: one of the two tools owns
  approvals, decided by the user.
- herdr changes its protocol: the link is the only module affected.
- Upstream moves its session model into Rust: reuse theirs.

## 12. Decisions (2026-12-03)

1. Option C and the phase order: **approved**. Phase 0 started.
2. The character: **sprites only**. The original code-drawn Mochi and his
   outfits are not ported.
3. The "OK Coucou" wake phrase is **dropped** for a voice-ask shortcut through
   Hex.
4. The third-party hook already in the permission slot: **coexist**. It only
   reports status and returns an empty reply outside its own app, so it never
   answers a request. Coucou's installer keeps other tools' entries as they
   are. Spike 4 confirms the behaviour before any install.
5. Remote approvals: **wanted** (phase 7).

Working method: Phase 0 spikes 1 to 3 are given to worker agents in herdr
panes, each confined to its own folder under `kde/spikes/` with a written
brief; spikes 4 to 6 touch agent hooks, the microphone and the screen and are
done by the coordinating session. Workers do not commit.
