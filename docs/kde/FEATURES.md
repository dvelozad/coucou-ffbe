# Coucou (fork `coucou-ffbe`, branch `kde`): complete user-facing feature catalog

Reference material for the KDE-native rebuild. A list of what exists, not a design.

- Repository: this repository. Unless a path starts with `/`, `NotchBuddy/`, `docs/`, `linux/`, `android/`, `relay/`, `brain/` or `cloud/`, it is relative to `windows/` (`src/…` = TypeScript UI, `src-tauri/src/…` = Rust backend, `hook/…` = the `coucou-hook` relay).
- Versions in the tree: Mac app 0.8.0, Windows/Linux app 0.6.0 (+ this fork's commits: FFBE sprite, herdr, lab, KDE widget/bridge/theme).
- Status vocabulary used in every entry:
  - **Linux: yes** — implemented and reachable in the Linux build of `windows/`.
  - **Linux: partial** — works with a stated limitation (compositor, portal, missing piece).
  - **Windows-only** — code is in `windows/` but gated to Windows.
  - **Mac-only** — exists in `NotchBuddy/` (or `brain/`, `cloud/`) and has no implementation in `windows/`.
  - **UI-only / stub** — a control or view exists in `windows/src` but nothing (or a placeholder) is behind it.
  - **Fork** — added by this fork (not in upstream Coucou).
  - **Unsure** — said explicitly where the code did not settle it.
- Evidence: entries were written from the source files named in them (read 2026-12-03), plus `README.md`, `CHANGELOG.md`, `windows/README.md`, `docs/*.md`. Nothing here was run; "Linux: yes" means "the code path exists and is not gated away from Linux", not "tested on this machine".

Contents: 1 Island · 2 Character · 3 Agent sessions · 4 Chat · 5 Flow, Notetaker, voice · 6 Mail · 7 Pills and integrations · 8 Phone link · 9 Settings · 10 Shortcuts · 11 Misc · 12 Cross-cutting lists (Mac-only, UI-without-backend, fork additions)

---

## 1. The island

### 1.1 Window, placement, modes

| # | Feature | What the user sees / does | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 1.1.1 | Island window | A black shape glued to the top-centre of one screen, square top corners, rounded bottom corners (14 px compact, 22 px expanded), drawn inside a fixed transparent 720×320 always-on-top window that never takes focus unless a text field needs it. | `src/island/island.ts`, `src/core/layout.ts`, `src-tauri/src/island.rs`, `src-tauri/src/platform/linux.rs` | yes | Wayland: gtk-layer-shell overlay anchored top (KDE, COSMIC, Hyprland, Sway). GNOME: forced XWayland dock window. X11: always-on-top window. Env overrides `COUCOU_X11=0`, `COUCOU_DOCK=0`, `COUCOU_LAYER_SHELL=0`. |
| 1.1.2 | Click-through | Everything outside the island shape lets clicks through to what is underneath (14 px hit margin). | `island.ts` (`setIslandRect`), `src-tauri/src/island.rs` | yes | Linux: window input region kept equal to island rect. Windows: cursor poll + hit test. |
| 1.1.3 | Mode `hidden` (closed island) | Fully folded. Either nothing (a 240×6 px invisible wake strip at the top edge) or a small 24 px-high "closed island" that stays on screen and shows one thing (see 1.1.4). | `island.ts`, `src/core/closed.ts`, `src/island/fsm.ts` | yes | — |
| 1.1.4 | Closed-island content | Setting "Closed island shows": `mochi` (Mochi centred, Ø18, blinks/glances every 2.5–6 s), `time`, `datetime`, `claude` ("Claude 73%" + gauge-colour dot, falls back to time), `music` (♪ title · artist, falls back to time), `empty` (bare shape), `hidden` (nothing, top edge wakes it). Width 80–280 px follows the text. | `src/core/closed.ts`, `island.ts` (`updateClosed`, `scheduleClosedLife`) | yes | Claude plan relay for `claude`; Spotify/MPRIS for `music`. |
| 1.1.5 | Mode `compact` ("petit") | 288×32 strip: Mochi (Ø20) on the left, up to 4 other pills as mini markers on the right (2×2 grid, or one tagged row with workspace labels when herdr groups exist), optional clock in the middle, optional Claude plan % gauge. Appears on hover of the closed island, on a non-alert work event (`reveal`), or after the greeting. | `island.ts` (`syncDom`), `src/mochi/minibots.ts`, `src/mochi/units.ts`, `src/island/workspace-groups.ts` | yes | — |
| 1.1.6 | Mode `expanded` ("home") | 640 px wide, height per view (160 typical; 176 upload; 184 recap; 200 question with options; 240 mail placeholder; 248 what's-new; chat 240–300 growing 40 px per message). Header + one view + Mochi + glow. | `layout.ts` (`VIEW_LAYOUTS`, `islandSize`), `island.ts` | yes | — |
| 1.1.7 | Open/close rules (state machine) | States `hidden → petit → home`, plus `coucou` (launch greeting). Hover closed island → compact (+ `peek` sound). Click compact → open. Mouse leaves open island → folds to compact after the auto-close delay (default 15 s). Compact → hidden after 60 s without the pointer. Greeting → compact 0.6 s after it ends (10 s if hovered). Alerts force it open and pin it. | `src/island/fsm.ts` | yes | — |
| 1.1.8 | Open on hover | Optional: resting the pointer 0.5 s on the compact island opens it; it folds 0.6 s after the pointer leaves unless the user clicked inside. | `fsm.ts` (`openOnHover`), setting `openOnHover` | yes | — |
| 1.1.9 | Auto-close countdown bar | A thin bar (160 px → 0) at the bottom centre during the last min(10 s, 60 % of the delay) before the open island folds. | `island.ts` (`updateCountdown`) | yes | — |
| 1.1.10 | Pin ("keep the island open") | `Ctrl+P` toggles; a waiting approval/question, a text being typed in a card (WhatsApp reply, herdr draft) also hold it open. | `island.ts` (`setPinned`, `holdOpen`) | yes | — |
| 1.1.11 | Fold button ✕ / `Esc` | ✕ (header, right) folds to compact immediately; hidden while an approval waits. `Esc` in the island folds it, or folds a waiting card without answering. | `src/views/views.ts` (`buildHeader`), `island.ts` | yes | — |
| 1.1.12 | Spring animations | Width/height/radius, Mochi position and size animate together (spring on grow, curve on shrink); view content cross-fades. | `src/core/anim.ts`, `island.ts` | yes | — |
| 1.1.13 | Screen choice | Setting `screen`: `primary`, `cursor` (follow the mouse), or `at:<x>,<y>` (one display). Island repositions on monitor change (`screen-changed` event) and refits zoom per monitor scale. | `src-tauri/src/island.rs` (`list_monitors`), `src/main.ts`, settings General page | yes for the primary and a named display; `cursor` has **no Linux backend** (no global cursor position, so it resolves to the primary display) | Monitor enumeration; layer-shell output selection. |
| 1.1.14 | Pause | Tray → Pause: island forced hidden, drag-drop ignored, pollers told to stop (`set_paused`). Tray Open / most global shortcuts resume. | `src/main.ts`, `src-tauri/src/tray.rs` | yes | Tray. |
| 1.1.15 | Zero cost when hidden | Frame loop stops when nothing animates; the folded window shrinks to the closed island/wake strip; no cursor polling when closed. | `island.ts` (`frame`, `updateWindowCollapsed`) | yes | — |
| 1.1.16 | Island in a screen corner | Mac 0.5.7: island as a tile in any corner, pills on a quarter circle, magnet when dragging Mochi. | `NotchBuddy/` only | **Mac-only** | — |
| 1.1.17 | Notch geometry / bar on notch-less Macs | Real notch detection, 80 pt resting bar. The PC closed island (1.1.4) is the equivalent. | `NotchBuddy/` | Mac-only (equivalent exists) | — |

### 1.2 Header (expanded island)

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 1.2.1 | Tab: Overview (house) | Shows `overview` (or `empty`). | `views/views.ts` `buildHeader` | yes |
| 1.2.2 | Tab: Ask (bubble) | Opens the chat view `prompt`. | same | yes |
| 1.2.3 | Tab: Drop (+) | Opens the `upload` drop zone. | same | yes |
| 1.2.4 | Tab: New Claude Code session (terminal) | Opens the `launch` view. | same, `views/launch.ts` | yes |
| 1.2.5 | Plan pills (Claude, Codex) | Small "Claude 73%" / Codex pills before the gear, coloured green <50 %, orange ≤80 %, red above; click opens the plan card in place of the left overview card. Off by default. | `views/usage.ts`, `core/plan.ts` | yes (see 3) |
| 1.2.6 | Gear | Opens the in-island `settings` view (filled icon when active). | `buildHeader` | yes |
| 1.2.7 | Speaker | Mutes/unmutes sounds (icon changes), persisted. | same | yes |
| 1.2.8 | ✕ | Fold now. In the KDE widget host it closes the popup. | same | yes |
| 1.2.9 | Header hidden in `confused` view | Header fades out while Mochi is dizzy. | same | yes |

### 1.3 Views (the `IslandViewName` union, all 22)

| View id | What the user sees / does | Where | Linux |
|---|---|---|---|
| `overview` | Left card (322 px): for the focused pill either the session ticker, a diff, a plan card, or the integration's own card (generic / Spotify / WhatsApp / Mail / herdr). Right card: the other pills (see 1.4). ↗ button opens the focused pill's target (terminal/VS Code, n8n, Gitea, WhatsApp app, Spotify, or a fixed dashboard URL for Resend, Vercel, GitHub, Stripe, Notion, Cal.com). | `views/views.ts` `buildOverview`, `views/integrations.ts`, `views/ticker.ts` | yes |
| `empty` | "Nothing running right now." + **Ask Claude** button. Only when there are no tasks at all (in practice the main pill always exists). | `views.ts` `buildEmpty` | yes |
| `approval` | Amber card: "<pill> needs permission", the command / file path / URL being authorised (falls back to the tool name), **Deny** (hint "N") and **Allow** (hint "Y"); for Antigravity a third **Reply in terminal**. A ⌃ fold button keeps it waiting. Clicks in the first 600 ms after the card appears are ignored; in the KDE widget, Allow needs a real pointer click. No "Always allow" button in this build. The N/Y hints are labels only: no key handler for them was found in `windows/src`. | `views.ts` `buildApproval`, `island/hooks.ts` | yes |
| `question` | Cyan card: the question text, one button per option (description as tooltip), multi-select with **Done**, several questions in sequence ("is asking (1 of N)"), **Answer in terminal** link; grows to 200 px with options. A question that arrived only as a notification shows "Answer it in your terminal." No free-text "Other…" field here (the Mac has one). | `views.ts` `buildQuestion` | yes |
| `error` | Red card: who stopped (Claude Code / Agent / n8n), "Session stopped on an error." or "Workflow stopped.", last text step as detail; **Retry** (only returns to the default view) and **Open in n8n** (calls `openUrl("")`, i.e. does nothing). | `views.ts` `buildError` | yes (buttons are stubs) |
| `finished` | Green card: "<agent> finished" / "Claude Code finished", the final message (first paragraph, one line) or last step, **Open terminal** (or **Open Claude** for Claude Desktop) and **OK**. Shown ~5.2 s, then the pill resets or goes away. | `views.ts` `buildFinished`, `island/hooks.ts` | yes |
| `confused` | Pink card "Too many hits at once. / Give me a sec — back to work in three seconds." after three quick pokes; 3.3 s, then back to the previous view. | `views.ts` `buildConfused`, `island.ts` `handleDizzy` | yes |
| `upload` | Dashed drop zone "Drop your files here" with chips PDF · Images · Code · Docs; Mochi morphs into a box that follows the cursor; while a file hovers, a list "Or into a session" appears on the right. | `views/upload.ts`, `src/upload/canvas.ts`, `src/upload/sequence.ts`, `views/session-drop.ts` | yes |
| `uploading` | Progress bar with file name and %, Mochi rides the bar; `tick` sound every 10 %, chime at the end. Purely choreographed (2.4 s) while the file is copied into Coucou's inbox in the background. | same, `island.ts` `swallow`/`stepSequence`, `src-tauri/src/files.rs` | yes |
| `choose` | "<file> is ready. What do you want to do with it?" → **Ask a question** (opens chat with the file attached) / **Cancel**. No "Send by email" (Mac has it). | `views/upload.ts` `buildChoose` | yes |
| `mail` | Placeholder card "Sending by email isn't in this version." | `views.ts` `buildPlaceholder` | **stub** (Mac: To/Subject/Message form, Send) |
| `prompt` | The chat: context chip (dropped file), model chip → provider/model picker, Mail toggle (Windows), input, Send; grows with the conversation. See section 4. | `views/chat.ts` | yes |
| `searching` | Placeholder "Claude is searching…". | `views.ts` | **stub** (Mac: window-attach web search) |
| `result` | Placeholder "Result". | `views.ts` | **stub** (Mac: 3 result rows + buttons) |
| `note` | One short line (e.g. "Copied: paste it into the session's terminal.", a failed-drop error); closes itself after 2.4–4 s. | `views.ts` `buildNote` | yes |
| `settings` | In-island quick settings: Sound switch + volume slider (0–0.2), Auto-close 10 s / 15 s / 30 s, "Claude Code" badge (green when hooks installed), "API" badge (hard-coded red in this build), **Settings…** link to the Coucou window. | `views.ts` `buildSettings` | yes (API badge is a stub) |
| `greeting` | Launch animation on its own canvas: Mochi drops in, bounces, slides aside and waves, with the greeting sound. | `src/mochi/greeting.ts` | yes |
| `recap` | Weekly recap card and its share sub-view. See 3. | `views/recap.ts`, `src/recap/*` | yes |
| `wardrobe` | Outfit grid; hover previews on Mochi, click keeps. See 2. | `views/wardrobe.ts`, `src/mochi/wardrobe.ts` | yes |
| `update` | Update card: one-time consent question, "Coucou X is out" with buttons, download progress, errors. See 11. | `views/update.ts`, `island/update.ts` | yes (install = link only) |
| `whatsNew` | After an update: step 1 "You're on Coucou X" with 1–4 items; step 2 "Your Coucou so far" stats, Botan line, **Buy Mochi a coffee**. See 11. | `views/whatsnew.ts`, `src/whats-new/*` | yes |
| `launch` | New Claude Code session: project picker, prompt field, hint line. See 3. | `views/launch.ts`, `core/launch.ts`, `src-tauri/src/launch.rs` | yes |

Mac views with no counterpart at all in `windows/`: `.capture` (screenshot card), the Coucoudoro card, Mochi-result cards (Memory/Mochis), the Mac email compose form, window-attach result.

### 1.4 Pills in the overview, grouping, badges

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 1.4.1 | Focus pill | One pill is "in focus": the big Mochi takes its colour (integration pills) and the left card shows it. Clicking another pill focuses it (`blip` sound) and clears its badge. | `core/state.ts` (`focusId`, `setFocus`) | yes |
| 1.4.2 | Pill row | Up to 4 other pills (flat mode): rounded chips with a session chip or FFBE unit marker and a label; hover tints them in the pill colour. | `views.ts` `buildPill` | yes |
| 1.4.3 | Pill badges | `approval` (amber "!"), `finished` (green ✓), `error` (red ✕) dot on a pill that is not in front. | `views.ts`, `state.ts` `PillBadge` | yes |
| 1.4.4 | Main pill + declared pills | One always-on workspace pill (`mainPill`) plus at most 4 declared pills (`activeIntegrations`); undeclared agents get a transient pill for the life of their session, inserted after the main pill. Order: main, non-catalog agents, then catalog order. | `core/pills.ts`, `state.ts` | yes |
| 1.4.5 | Workspace groups (**Fork**) | With herdr workspaces, the pill area becomes grouped: one collapsible header per workspace (label, count, a "blocked" mark when a pane waits for an answer) and a "Services" group last; scroll with a fade when it overflows; collapse state kept for the session. | `island/workspace-groups.ts`, `views.ts` `buildGroupHeader`, `island/herdr-sync.ts` | yes (fork) |
| 1.4.6 | Compact strip markers | In compact mode each other pill is a small chip/unit; with herdr groups each first pill of a workspace carries its workspace tag and blocked marker (only when the clock and compact plan gauge are off). | `island.ts` `syncDom`, `workspace-groups.ts` (`pillTag`, `stripTasks`) | yes (fork) |
| 1.4.7 | Per-pill colour | A user colour per pill (`pillColors`, "#RRGGBB") overrides the catalog colour. | `core/pill-colors.ts`, settings Active pills | yes |
| 1.4.8 | Alerts from every pill | Optional: another pill finishing or failing opens the island on it for a moment, then the pill you had comes back. | `island/hooks.ts` (`showsAlert`, `restoreAlertFocus`), setting `alertsFromAllPills` | yes |
| 1.4.9 | Approval queue | Up to 5 requests wait in line; answering one promotes the next; the pill in front before the first card comes back at the end. | `state.ts` (`approvalQueue`, `beginApproval`, `endApproval`), `island/hooks.ts` | yes |

### 1.5 Ticker, diff, plan card (left card of the overview)

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 1.5.1 | Session ticker | Header line: colour dot, session name, kind ("Claude Code", "Cursor", "Codex", "Hermes", "Claude Desktop", "Agent"), step counter "n/N". Three rows scroll: completed (✓, dim), current (chevron + shimmer text), incoming; 380 ms per step, queued bursts (max 4 queued), 20 steps kept. | `views/ticker.ts`, `state.ts` `appendStep` | yes |
| 1.5.2 | Diff steps in the ticker | A file edit shows as file name + green `+N` / red `−M`; clicking it opens the diff. | `views/ticker.ts`, `core/diff.ts` | yes |
| 1.5.3 | Final message line | After Stop the current row becomes Claude's final message (static, no shimmer) until the next prompt. | `ticker.ts`, `island/hooks.ts` | yes |
| 1.5.4 | Diff viewer card | Replaces the ticker: file name, counts, the diff lines, **Back** (‹ or `Esc`), ↗ **Open in VS Code**; "Diff too large" / "No changes" states. Limits: 200 KB or 4 000 lines → counts only; 50 diffs per pill; forgotten 1 h after the last edit or at session end. Details in 3. | `views/diff.ts`, `core/diff.ts`, `state.ts` (`MAX_DIFFS_PER_PILL`, `DIFF_TTL_MS`) | yes (`code` CLI for ↗) |
| 1.5.5 | Plan card | Opened from a header plan pill or the compact gauge: 5-hour and weekly bars with reset countdowns (Claude) or Codex limits; Mochi takes the gauge colour; countdown refreshed every 30 s while open. | `views/usage.ts`, `core/plan.ts` | yes |
| 1.5.6 | Integration cards | Generic card (title, stat rows, detail lists, "not configured → open Settings"), plus dedicated cards: GitHub lists, Spotify, WhatsApp, Mail, herdr. See 7. | `views/integrations.ts`, `views/github.ts`, `views/spotify.ts`, `views/whatsapp.ts`, `views/mail.ts`, `views/herdr.ts` | see 7 |

### 1.6 Keyboard inside the island

See section 10.2 for the full table. The island only reads keys while it has keyboard focus: in the chat/launch views, in a card's text field, or after a global shortcut opened it (`takeKeyboard`).

### 1.7 File drop on the island

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 1.7.1 | Drag a file over the island | Island opens on `upload`; Mochi morphs into a box with a mouth that follows the file. Leaving for 0.8 s returns to the previous view. | `island.ts` `onDragDrop`, `upload/sequence.ts` | yes (Tauri drag events carry the position on Linux; `src-tauri/src/webview_drop.rs`) |
| 1.7.2 | Drop → swallow | File flies into Mochi (gulp, squeeze, chew), progress bar, then `choose`. File is copied into Coucou's private inbox (`ingest_file`); same-name files kept side by side; copies cleaned after 7 days (`KEEP_FOR` in `files.rs`); only a path delivered by a real drop in the last 120 s is accepted. | `island.ts` `swallow`, `src-tauri/src/files.rs` | yes |
| 1.7.3 | Ask a question about the file | Chat opens with the file as context chip; text files go inline, images/PDFs per provider (see 4). | `views/chat.ts` | yes |
| 1.7.4 | Drop into a session | Let go on a session listed on the right: island folds, that session's window comes forward and the path(s) are pasted into its prompt; if only copying was possible a note says "Copied: paste it into the session's terminal." | `views/session-drop.ts`, `core/launch.ts` (`dropTargets`), `src-tauri/src/launch.rs` (`drop_into_session`) | partial (window raise depends on desktop; paste via Flow's paste path — XTest on X11, RemoteDesktop portal on Wayland) |
| 1.7.5 | Send a dropped file by email | Mac only (Mail.app / Resend). | — | **Mac-only** |
| 1.7.6 | Drag Mochi onto a window to attach it as chat context | Mac only. The `PromptContext` type still has a `window` kind in `state.ts`; shortcut id `attachFrontWindow` is reserved (`ported: false`). | `core/state.ts`, `core/shortcuts.ts` | **Mac-only** (types reserved) |

---

## 2. The character

Three facts that change how everything below reads in this fork:

1. **The FFBE sprite replaces Mochi's body almost everywhere.** `characterSetting()` (`src/mochi/sprite.ts`) ignores its argument and always returns `"sprite"`; `BotEngine.draw()` (`src/mochi/engine.ts`) draws the sprite and returns whenever one is loaded. With a sprite loaded, Mochi's eyes, eye shapes, blink, gaze, blush, hands, the mouth/box morph and **outfits are not drawn**; only body motion (bounce, squash, tilt, roll), the badge and particles survive. Mochi is the fallback when the sprite source (Mission Control, `http://127.0.0.1:8811`) is unreachable.
2. `BotEngine.companion` is static, so the Spotify mini, the hub decor Mochis, the recap share image and the desktop Mochi draw the sprite too. Always-Mochi exceptions (own drawing code): the launch greeting, the file-drop sequence, the wardrobe icons.
3. Nothing in the character is `#[cfg(target_os)]`-gated. Linux differences come from `platform::CURSOR_POLL = false` (no global cursor) and `platform::desktop_mode()`.

### 2.1 States (`BotStateName` in `src/core/layout.ts`; `BOT_STATES` in `src/mochi/engine.ts`)

Shown state = `stateOverride ?? focusTask.state ?? "idle"`. All Linux: yes (Canvas 2D).

| State | Look (Mochi) | Entry animation | What sets it in `windows/` |
|---|---|---|---|
| `idle` | `#E6E9EE`, no tint, pill eyes, no badge | blink | default; 5.2 s after `Stop`; `Interrupt`; `SessionEnd`; herdr status other than working/blocked/done |
| `working` | blue `#3B9EFF`, "•••" badge | blink | `PreToolUse`, `PostToolUse`, `PostToolUseFailure`; herdr `working`; after an approval is answered |
| `thinking` | violet `#8B5CF6`, "•••" badge, looks up-right | blink | `UserPromptSubmit`; chat send (`stateOverride`) |
| `searching` | indigo `#6366F1`, "•••" badge, eyes scan left-right | blink | no literal assignment found in `windows/` (**unsure** whether anything sets it) |
| `approval` | amber `#F5A524`, wide eyes, "!" badge, hops in a loop | hop | permission card; herdr `blocked` |
| `question` | cyan `#22D3EE`, "?" badge, head tilted 0.17 rad | blink | question card; `Notification` ending in "?"; an `ask_question` tool |
| `error` | red `#F4505E`, flat eyes, red dot badge | horizontal shake | `StopFailure` |
| `finished` | green `#34D399`, happy arc eyes, green dot | full roll 950 ms + 5 sparks | `Stop`; herdr `done` |
| `ratelimit` | orange `#FB923C`, tired eyes, orange dot, sweat drops | 1 sweat drop | `Notification` containing "rate limit" / "limite d" |
| `sleeping` | grey-blue `#94A3B8`, closed eyes, breathing, rising "z" | blink | desktop Mochi only, plus hub decor (the island's Mochi never sleeps: `State.lastActivity` is written, never read) |
| `dizzy` | pink `#F472B6`, spiral eyes, head wobble | double roll 1.3 s | three pokes within 1.7 s |

- Eye shapes: `pill, wide, dot, line, flat, happy, closed, spiral, heart, star, tired, wink, cup`. Badges: `dots, bang, question, dot, arrow` (badge swap: shrink 90 ms, pop 280 ms). Particles: `heart, star, spark, sweat, z`.
- Glow behind Mochi (expanded island only): radial gradient in the state colour, 2.2× the body, opacity 0.65 (0.15 idle/sleeping, 0 dizzy) (`botGlowColor`, `botGlowOpacity`).
- Body colour overrides on the main character: plan-gauge colour while a plan card is open; update blue `#3B82F6` + white up-arrow badge while a new version waits (only when idle/sleeping, not paused, nothing pending); the focused integration pill's colour; else the default gradient + state tint.
- `STATE_SOUND` (state → sound table) is exported but referenced nowhere; sounds are played by the hook handlers (2.6).

### 2.2 Emotes and reactions

`BotEmoteName = love | surprised | proud | wink | yawn | happy | annoyed` (`triggerEmote(emote, duration = 1.8)`), all Linux: yes.

| Emote | Look | Triggers in `windows/` |
|---|---|---|
| `love` | heart eyes, blush, 4 hearts, small hop | pointer resting on Mochi 1.9 s; hub decor random |
| `surprised` | dot eyes, jump, eyes ×1.25 | update announced (+`peek`); desktop Mochi when an alert goes up; hub random |
| `proud` | spinning star eyes, 5 stars, head back | outfit chosen (+`pop`); hub random |
| `wink` | one eye an arc, tilt | hub decor only |
| `yawn` | tired then closed eyes, stretch, 2 "z" | **never triggered** in `windows/` |
| `happy` | arc eyes, blush | file swallowed; upload bar complete; file pasted into a session; session launched; dizzy recovery; unmute; WhatsApp message (+`pop`); desktop Mochi dropped / task finished on desktop; hub random |
| `annoyed` | slanted line eyes 0.8 s (+`annoyed` sound) | poke; "Go to alert" with nothing waiting (+`error`); mute; desktop shortcut where unsupported (+`error`) |

| # | Reaction | What | Where | Linux |
|---|---|---|---|---|
| 2.2.1 | Blink | Every 2.2–5.4 s, 22 % double blink; never while sleeping/dizzy; also on hover and on most state entries. | `engine.ts` | yes |
| 2.2.2 | Eyes follow the cursor | `tanh(dx/260)`, `tanh(dy/200)`, smoothed. | `island.ts` `lookX/lookY`, `mochi/desktop-logic.ts` `gaze` | **partial**: only while the pointer is over the island window (Wayland has no global cursor; `followPageCursor`). Windows polls the global cursor. |
| 2.2.3 | Closed-island life | With `closedIsland = "mochi"`: every 2.5–6 s a blink (55 %) or a glance; cursor not followed. | `island.ts` `scheduleClosedLife` | yes |
| 2.2.4 | Hover | Expanded island: blink, eyes ×1.08, `hover` sound. Still for 1.9 s → `love` + sound; 6 s cooldown; moving >40 px restarts. | `island.ts` `botHoverIn`, `scheduleLove` | yes |
| 2.2.5 | Poke / slap | Left click on Mochi in the expanded island: squash, `slap` then `annoyed` sounds, annoyed eyes. (A click in compact just opens the island.) | `island.ts` mousedown, `engine.slap()` | yes |
| 2.2.6 | Dizzy | 3 pokes within 1.7 s → `dizzy` state, `dizzy` sound, `confused` view for 3.3 s, then previous view + `happy`. Works on the desktop Mochi too (`desktop-mochi-dizzy`). | `island.ts` `handleDizzy` | yes |
| 2.2.7 | Drag out | Press on Mochi and move >3 px (`DRAG_THRESHOLD`) → picked up to the desktop (2.5). | `island.ts`, `island/desktop.ts` | yes except GNOME/Wayland |
| 2.2.8 | Sleep | Desktop Mochi only: no agent activity for 120 s and pointer ≥150 px away (Linux: not over him for 4 s); tray Pause forces it. | `mochi/desktop-logic.ts` (`SLEEP_TIMEOUT`, `SLEEP_MOUSE_DISTANCE`, `POINTER_MEMORY_MS`) | yes |
| 2.2.9 | Finished celebration | Roll + sparks; a happy jump on the desktop. | `engine.ts` | yes |
| 2.2.10 | Wave (`engine.greet()`) | Hands rise, right hand waves ~1.1 s, `greet` sound. | `engine.ts`; only caller is the hub decor | yes (island never calls it) |
| 2.2.11 | File-drop morph | Body morphs into a mailbox (550 ms), slot ajar while a file hovers, `gulp()` chew on drop, outfits fade during the morph. The drop canvas draws its own Mochi. | `engine.ts` (`animateMorph`, `gulp`), `src/upload/*` | yes |
| 2.2.12 | Dancing to music | 112 BPM sway/hop while Spotify plays on a declared pill; always in compact, expanded only on the Spotify card; desktop Mochi too (stays awake while dancing). | `src/core/spotify.ts` (`islandDances`, `DANCE_STATES`), `engine.setDancing` | yes (Spotify over MPRIS) |
| 2.2.13 | Sleepy after long hours | Mac 0.6.0 (`WorkStreak.swift`: sleepy after 2 h, very sleepy after 3 h, a break is 20 min). | `NotchBuddy/` only | **Mac-only** |
| 2.2.14 | "Mochi feels your Mac" | CPU ≥80 % → sweat/panic; thermal → flush; memory pressure → puffs up; battery <20 % heavy eyelids, <10 % asleep; plug in → happy; hover line "CPU 94 % · node, Chrome". | `NotchBuddy/` (SPEC §15) | **Mac-only** |
| 2.2.15 | Island Mochi sleeps after 10 idle minutes, yawns first | SPEC §7. | `NotchBuddy/` | **Mac-only** (yawn/sleep code exists in `engine.ts` but is never triggered on the island) |
| 2.2.16 | Peek wave on hover; grab reaction (floating Ø54 Mochi, Surprised + `pop`); annoyed purple halo | SPEC §3/§8. `windows/` plays `peek` only, with no wave; no grab emote. | `NotchBuddy/` | **Mac-only** |

### 2.3 Launch greeting

One variant only (no time-of-day, name or first-run condition); runs on every launch on its own 640×150 canvas with its own white Mochi (never the sprite). Timeline: warp streaks and island growth (0–0.55 s), body drops with golden halo and burst ring, landing squash, slide left, hands pop (1.30 s), left hand waves at 5 Hz (1.45–2.45 s), "content" eyes, blue activity badge (2.72 s), slide back, body tints blue (3.85–4.15 s), end at 4.6 s. Folds 0.6 s after the end; hovering holds it 10 s; leaving interrupts it (0.34 s collapse with four fixed mini squircles popping in). Sound `greeting`, faded on interrupt. Afterwards he flies to his desktop spot if he lives there; the Monday recap and What's new may open. *Where:* `src/mochi/greeting.ts`, `src/island/fsm.ts` (state `coucou`). *Linux:* yes.

### 2.4 Outfits and wardrobe

*Where:* `src/mochi/wardrobe.ts` (logic, seasons), `src/mochi/outfits.ts` (drawing, 1 784 lines), `src/views/wardrobe.ts` (view). Setting `mochiOutfit` (default `"auto"`). *Linux:* yes — **but in this fork the chosen outfit is not drawn while a sprite is loaded** (the wardrobe still saves it and its icons still show Mochi).

- No unlocking: all outfits are free to pick. An unknown stored value reads as `auto`.
- Selections in wardrobe order (22): `auto` "Auto (seasons)", `none` "None", `partyHat`, `beanie`, `crown`, `sunglasses`, `roundGlasses`, `bow`, `scarf`, `witchHat`, `pumpkin` (also recolours the body orange), `santaHat`, `bunnyEars`, and the nine "ready-made Mochi" outfits `headlamp` (Night Shift), `hardHat` (CI Fixer), `monocle` (PR Reviewer), `knightHelm` (Deps & Security), `deerstalker` (Issue Triage), `captainHat` (Ship Log), `headset` (Prod Watch), `aviator` "Aviator cap" (Release Prep), `gardenHat` "Straw hat" (Memory Gardener).
- Seasons (Auto, local calendar, priority order): Dec 31–Jan 2 `partyHat`; Dec 1–26 `santaHat`; Oct 1–Nov 1 `witchHat`; Easter Sunday −2/+1 days (computed) `bunnyEars`; Jun 21–Aug 31 `sunglasses`; otherwise none. Cached per day.
- Transitions: old outfit leaves in 180 ms, new one drops in over 350 ms with overshoot, then a squash. Soft parts (pompom, hat tip, scarf end) lag on a spring; with an outfit on, a roll turns the whole character rigidly; glasses stay on the eyes; face items go behind the head when it turns away.
- Who is dressed: only the main Mochi (never minis); shown when the main pill is focused, or the island is not expanded, or the wardrobe is open. The desktop Mochi is always dressed. Hub decor Mochis have fixed outfits.
- Wardrobe view: title "Wardrobe", a note ("Auto · Witch hat"; on hover the outfit name), a grid of 22 buttons (30×30, code-drawn icons, "AUTO" tag, crossed circle for none). Hover = live try-on; click = keep (`pop` sound, `proud` emote); current choice has a brighter border.
- Ways in: right-click Mochi (compact or expanded; not when hidden, paused, during the greeting or a drop); tray "Wardrobe…"; global shortcut `wardrobeToggle` (`Ctrl+Alt+G`); right-click the desktop Mochi; the KDE widget. The same gesture closes it; `Esc` and the house tab too.
- The outfit is published to paired phones (`phone_link_publish_prefs`).
- Character colour: no body-colour picker for Mochi himself. Per-pill colours come from a 10-colour palette (`#F5F6F8, #F4505E, #F29B38, #FACC15, #4ADE80, #2DD4BF, #38BDF8, #818CF8, #C084FC, #E879F9`; `src/core/pill-colors.ts`), and the main Mochi takes the focused integration pill's colour.

### 2.5 Mochi on the desktop

*Where:* `src/mochi/desktop-logic.ts`, `src/island/desktop.ts`, `src/desktop/main.ts` + `mochi.html` (his own window), `src-tauri/src/desktop.rs`, `src-tauri/src/platform/linux.rs`.

| # | Feature | What | Linux |
|---|---|---|---|
| 2.5.1 | His window | 120×120 px transparent, undecorated, always on top, all workspaces, never focused, not in the taskbar; only a 29 px-radius disc takes clicks. | `layer` mode (gtk-layer-shell: KDE Plasma, COSMIC, Hyprland, Sway): yes, a TOP layer surface placed with margins, confined to the island's display. `window` mode (X11): yes, goes anywhere. `off` (GNOME on Wayland): not available — dragging does nothing, the shortcut makes him annoyed. |
| 2.5.2 | Going out | Drag him out of the island; shortcut `desktopToggle` (`Ctrl+Alt+D`); automatically after the greeting if he was on the desktop last time. | as above |
| 2.5.3 | Flights | 450 ms eased flight between the island and his spot; `pop` + happy on landing; `peek` sound when called home. | yes |
| 2.5.4 | Spot | First time: bottom-right corner of the island's display (24 px margin). A drop is clamped to the work area. The spot is saved (`desktopMochi.spot {x,y,space}`) and restored on next launch; a spot on a display that is gone is not trusted (he stays home). | yes |
| 2.5.5 | What he does | Stands in place (no walking, gravity, edges or window awareness), breathes, blinks, wears his outfit (try-ons too), mirrors the agent state, dances to Spotify, jumps when a task finishes, receives the island's emotes. | yes |
| 2.5.6 | Eyes | Follow the pointer only while it is over him on Linux; global cursor on Windows. | partial |
| 2.5.7 | Sleep | See 2.2.8. Asleep: 4 fps instead of 30, no cursor work; the first mouse move over his square wakes him. | yes |
| 2.5.8 | Interactions | Click = poke (delayed 300 ms to tell a double-click); double-click = fly home; right-click = wardrobe; drag = move; three pokes = dizzy. | yes |
| 2.5.9 | Coming home | Double-click, drop on the island's panel area, or the shortcut. | yes |
| 2.5.10 | Alerts | When a permission/question is waiting he plays `surprised`, flies to the island after 450 ms (island revealed if hidden), and flies back 600 ms after the answer. | yes |
| 2.5.11 | Drop him on a window to attach it to the chat | Mac only. | **Mac-only** |
| 2.5.12 | Mochi's room | Mac 0.6.2: a page of the Coucou window where Mochi naps on the bed, works at the desk, waits at the door with the approval (Deny / Always / Allow), CI/Vercel as weather, tool frames on the wall, clock = time coded, plant = streak; settings for door, weather, day/night, which tools hang. | **Mac-only** (nothing in `windows/`) |

### 2.6 Mini characters and session markers

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 2.6.1 | Mini Mochi | A small `BotEngine` (flat body in the pill colour, big eyes, no hands/outfit, wandering gaze, reduced badges, optional emote loops). Upstream shows one per pill; **in this fork the only one left is on the Spotify pill** (24 px, dances). | `src/mochi/minibots.ts` (`createMiniBot`), `src/views/spotify.ts` | yes |
| 2.6.2 | Session chip (**Fork**) | What every other pill shows instead of a mini Mochi: a round dot in the agent colour (10 px in pills, 13 px in the compact strip), pulsing while working, red ring on approval, dimmed when finished; tooltip = task name. | `minibots.ts` (`createSessionChip`), `src/style.css` | yes |
| 2.6.3 | Camp unit marker (**Fork**) | Each herdr session is drawn as a small FFBE unit (28 px in pills, 20 px in the strip), animated by state, red drop-shadow on approval; tooltip "session · unit name". Units come from Mission Control's party; a pane keeps its unit for life. Falls back to the chip. | `src/mochi/units.ts` | yes (needs Mission Control) |
| 2.6.4 | Hub decor Mochis | Each page band of the Coucou window has a cast of 2–5 coloured Mochis with fixed outfits that walk (28 px/s), pause, hop, wave, play random emotes, watch the pointer and react to a click (slap + hop); a live Mochi as the sidebar logo; a sleeping/working Mochi on empty pages; particles that drift from the pointer; they follow your voice level while dictating. | `src/hub/hero.ts` | yes |

### 2.7 Sounds

*Where:* `src/core/sound.ts`, `src-tauri/src/sounds.rs`, `vite.config.ts` (`SOUNDS_DIR` → `NotchBuddy/Resources/sounds/`, 29 WAV files copied at build).

- Names: `peek, open, close, hover, blip, slap, annoyed, dizzy, greet, work, finish, error, approval, question, approve, gulp, tick, send, love, pop, proud, wink, yawn, attach, think, search, rate, sleep, greeting`.
- Playback: Web Audio inside the webview (one `AudioContext`, all files decoded at start, master gain, overlapping voices, fade-out); context suspended 1.5 s after the island goes idle. Linux needs WebKitGTK's GStreamer backend. The desktop Mochi window has its own engine.
- Gates: `soundEnabled` (default on), `soundVolume` (default 0.12, range 0–0.2). Controls: header speaker, in-island settings, Settings → General, shortcut `muteToggle`. No per-event toggles.
- Custom sounds: a file named like a sound (`wav, mp3, ogg, oga, m4a, aac, flac, aiff, aif, caf`, ≤8 MiB) in `~/.config/coucou/sounds` replaces it; Settings buttons **Open sounds folder** and **Reload sounds** (plays `pop`) and a "N custom" count.

| Sound | Played when (in `windows/`) |
|---|---|
| `peek` | island reveals from hidden (not the silent music reveal); desktop Mochi called home; update announced |
| `open` / `close` | island expands / leaves expanded |
| `hover`, `love` | pointer on Mochi / hearts |
| `slap`, `annoyed`, `dizzy` | poke, annoyed, three pokes |
| `greeting` | launch greeting |
| `greet` | hub decor wave only |
| `work` | `SessionStart` |
| `approval` | a permission card comes up |
| `question` | an agent asks / a question card comes up; GitHub review requested |
| `rate` | rate limit notification |
| `finish` | `Stop`; chat answer done; integration success; GitHub CI green |
| `error` | `StopFailure` and other failures; GitHub CI red; "nothing waiting"; failed drop |
| `approve` | Allow / answer sent; file swallowed; upload complete |
| `tick` | every 10 % of the upload bar; unmute |
| `send` | chat message sent; session launched; file pasted into a session |
| `blip` | small UI clicks (tabs, pill focus, Deny, new chat) |
| `pop` | outfit chosen; desktop landing; WhatsApp message; sounds reloaded |
| loaded but never played | `gulp, proud, wink, yawn, attach, think, search, sleep` |

### 2.8 FFBE additions (**Fork**)

| # | Feature | What | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 2.8.1 | Sprite companion | A Final Fantasy sprite drawn in Mochi's place, keeping body motion, badge and particles. Default character Mog (`u206003007`); alternative Moogle `u100008806`; `"leader"` = the Mission Control party leader. Reloaded every 60 s and on window focus; failure → Mochi, logged as `sprite: …`. | `src/mochi/sprite.ts`, `src/mochi/companion.ts`, `island.ts` (`syncSprite`, `reloadSprite`) | yes | HTTP to Mission Control: `GET {base}/api/party`, `{base}/static/companion/party.json`, `…/<dir>/manifest.json` and sheets. Base URL is build-time (`VITE_SPRITE_BASE`, default `http://127.0.0.1:8811`). No sprite art is in the repo (Square Enix IP, never committed). |
| 2.8.2 | Sprite sheets | Animations `idle, atk, win, dead, magic_atk, limit_atk, standby, magic_standby, jump, dying` (`idle` mandatory); per-frame delays, anchor at the feet, nearest-neighbour scaling. | `sprite.ts` | yes | — |
| 2.8.3 | State → animation | `idle→idle`; `working/thinking/searching/ratelimit→magic_standby, magic_atk, standby, atk`; `approval/question→standby, magic_standby, limit_atk, atk`; `finished→win`; `error→dying, dead`; `sleeping→dead`; `dizzy→dying, dead, idle`. Emotes: `happy/proud/love/wink→win`; `surprised→jump`; `annoyed→standby, jump`; `yawn→standby, idle`. | `sprite.ts` (`STATE_ANIMS`, `MOOD_ANIMS`) | yes | — |
| 2.8.4 | Companion picker | Which character: `localStorage["coucou.companion"]`. The only UI for it is the KDE widget's menu (`wear(dir)`); no control in the app's own settings. | `sprite.ts` (`setCompanionDir`), `src/island/widget.ts` | yes | Plasma widget |
| 2.8.5 | `character` setting | `Settings.character` (`"mochi" | "sprite"`, TS default `"sprite"`) exists in `core/state.ts` only: there is no Rust field in `settings.rs`, no control, and `characterSetting()` returns `"sprite"` regardless. Mochi cannot be chosen. | `core/state.ts`, `sprite.ts` | **UI-less / always on** | — |
| 2.8.6 | Camp units per session | See 2.6.3. | `mochi/units.ts` | yes | Mission Control |
| 2.8.7 | Plasma widget companion | A separate QML re-implementation in the panel widget with moods `greet, happy, love, alert, annoyed, dizzy, gulp, sleep` (greets, cheers on finish, jumps when blocked, gulps on new mail, sleeps after ten quiet minutes; click = poke, three = dizzy, hover = hearts). | `linux/plasma/org.coucou.lab/contents/ui/Companion.qml`, `LeaderSprite.qml`, `contents/code/lab.js` | yes (Plasma 6) | Mission Control sprites |

### 2.9 Other character items

- Name "Mochi" (window title, tray, strings). No user size option: body Ø per view 44–66 px, compact 20, closed island 18, desktop window 120.
- Tray icon: Mochi drawn in code, tinted blue while an update waits.
- Recap share image carries a still Mochi (`src/recap/share.ts`).
- No speech bubbles for the character.
- Chat greeting uses the user's first name (GECOS full name on Linux, `src-tauri/src/identity.rs`).

---

## 3. Agent sessions

Things the code does **not** do in `windows/`, stated first because the Mac README suggests otherwise:

- One pill **per agent**, not per session: two Claude Code sessions share one pill and the latest event wins its name, folder and session id. No per-session list, no elapsed time, tokens, model, todo list or subagent tree. No transcript or log is read (the relay drops `transcript_path`), no process scan.
- No "Always allow" / "allow for session". `"always"` is still accepted as an alias of allow in `src-tauri/src/pipe.rs`, `hook/src/reply.rs` and `recap.rs`, but there is no button and nothing is ever written to an agent's rules.
- No plan-mode approval card (ExitPlanMode: Auto mode / Manual / Change plan). `src/core/plan.ts` is plan *usage* only.
- No memory of ended sessions: a session's pill is reset or removed (`src/core/closed.ts` is the closed island, not closed sessions).
- No desktop notifications are sent (no `notify-send` / `org.freedesktop.Notifications` anywhere).
- No AI summary in the recap; it is pure counting.

### 3.1 Supported agents

| Pill id | Name | Connected by (file edited) | Steps | Allow/Deny card | Question card | Live diff | Finished / error | Plan usage |
|---|---|---|---|---|---|---|---|---|
| `integration_claude` | Claude Code | hooks in `$CLAUDE_CONFIG_DIR/settings.json` or `~/.claude/settings.json` | yes | yes | yes (`AskUserQuestion`) | yes | yes / yes | yes (status line relay) |
| `agent_cursor` | Cursor (Claude Code in Cursor's terminal) | same Claude hooks + relay tag `term_editor=cursor` | yes | yes | yes | yes | yes / yes | shares Claude's |
| `agent_cursor` | Cursor Agent's own hooks | `~/.cursor/hooks.json` | yes | no | no | no | yes / yes | no |
| `agent_fcc-claude` (**Fork**, unsure) | Claude (fcc) | same hooks; relay tags it when `CLAUDE_CONFIG_DIR` ends in `.claude-fcc` | yes | yes | no (shows as a plain Allow/Deny card; the relay would accept answers) | yes | yes / yes | no |
| `agent_claude-desktop` | Claude Desktop | nothing installed; relay tags `CLAUDE_CODE_ENTRYPOINT=claude-desktop` | yes | yes in code (README says "asked in the Claude app"; **unsure** on Linux) | yes in code | yes | yes / yes | no |
| `agent_codex` | Codex | `~/.codex/hooks.json` (then trust once with `/hooks` in Codex) | yes | yes | no | no | yes / on `StopFailure` | yes (`codex app-server`) |
| `agent_copilot` | Copilot CLI | `~/.copilot/hooks/coucou.json` | yes | yes | no | no | yes / — | no |
| `agent_muse` | Muse Code | `~/.config/muse/settings.json` | yes | yes | no | no | yes / — | no |
| `agent_opencode` | OpenCode | plugin `~/.config/opencode/plugins/coucou.js` | yes | yes | no | no | yes / yes | no |
| `agent_gemini` | Gemini CLI | `~/.gemini/settings.json` | yes | no (asked in Gemini CLI) | no | no | yes / — | no |
| `agent_antigravity` | Antigravity | `~/.gemini/config/hooks.json`, group `coucou` | yes | optional, shell commands only (3.4.6) | "needs input" state only | no | yes / — | no |
| `agent_amp` | Amp | plugin `~/.config/amp/plugins/coucou.ts` | yes, after each tool | no | no | no | yes / — | no |
| `agent_hermes` | Hermes | plugin `~/.hermes/plugins/coucou/` (+ `hermes plugins enable coucou` by hand) | yes | no ("⏳ Approval pending in Hermes" step) | no | no | yes / yes | no |
| `agent_<name>` | any other tool | `coucou-hook --agent <name> [<Event>]` (name `^[a-z0-9-]{1,24}$`) | yes | no | no | only for `Edit`/`MultiEdit`/`Write`-shaped payloads | yes / yes | no |
| pane id e.g. `w2:p4` (**Fork**) | herdr pane | herdr CLI poll, no hooks | state only | no (herdr Answer panel instead) | no | no | state change only | no |

All Linux: yes. *Where:* `src-tauri/src/agents.rs`, `hooks.rs`, `agent_hooks.rs`, `config_file.rs`, `src/island/hooks.ts`, `src/island/agents.ts`, `hook/src/*`.

### 3.2 Hook installation and the relay

| # | Feature | What | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 3.2.1 | Install / reinstall / uninstall hooks | Settings → Agents lists Claude Code and each agent with a status dot, the config path, what it gets ("Sessions, and Allow / Deny from the island" or "Sessions — approvals stay in the agent") and **Install… / Reinstall… / Uninstall…**. Every click first shows the exact diff and the backup path; nothing is written until **Back up and write** / **Back up and remove**. | `src/settings/agents.ts`, `src/settings/main.ts`, `agents.rs`, `hooks.rs`, `config_file.rs` | yes | the agent's config file under `~` |
| 3.2.2 | Safe config writer | Strict read (unreadable/unparsable = error, never "empty"); refuses unexpected JSON types; refuses if the file changed since the preview (fingerprint); dated backup `<name>.bak-YYYYMMDD-HHMMSS` must succeed; write-to-sibling-then-rename keeping permissions and writing through symlinks; only Coucou's own entries (marker `coucou-hook`, plugins marked `generated by Coucou`) are touched. | `config_file.rs` | yes | — |
| 3.2.3 | Hook events installed | Claude Code: `SessionStart, SessionEnd, UserPromptSubmit, PreToolUse, PostToolUse, PostToolUseFailure, Notification, Stop, StopFailure, SubagentStart, SubagentStop` (10 s) and `PermissionRequest` (120 s). Other agents' event names are mapped onto these by the relay (Gemini `BeforeTool`…, Copilot camelCase, Cursor `beforeSubmitPrompt`…). | `hooks.rs`, `agents.rs`, `hook/src/normalize.rs` | yes | — |
| 3.2.4 | Relay `coucou-hook` | Tiny binary every hook runs; copied to `~/.local/share/coucou/bin/coucou-hook` at each launch. Forwards the normalised event as one JSON line; adds agent tag, cwd, terminal hints (`term_program`, `vscode_pid`, `herdr_pane`, …); drops tool output and transcript path; caps strings at 2 000 bytes (edit text up to 256 KB / 512 KB per event). | `hook/src/main.rs`, `normalize.rs`, `reply.rs`, `unix.rs`; `hooks.rs::ensure_hook_exe` | yes | Unix socket `$XDG_RUNTIME_DIR/coucou.sock` (dir must be user-owned 0700; both ends check peer uid). Windows: named pipe. |
| 3.2.5 | Never blocks the agent | 300 ms to connect, else exit 0; ordinary events get 2 s; only a `PermissionRequest` waits (110 s); Antigravity `PreToolUse` waits 3 s then 115 s once "pending"; with no click it prints no decision so the agent asks in its own terminal. App side: 800 ms for the island to acknowledge a card, 108 s for the decision, 1 MiB payload limit. | `hook/src/*`, `src-tauri/src/pipe.rs` | yes | — |
| 3.2.6 | "Connected" state of a hook pill | A pill says "Hooks not installed" until Coucou finds its own entries; re-checked each time the island opens. | `agent_hooks_status`, `src/island/integrations.ts` (`refreshHookPills`) | yes | — |
| 3.2.7 | Pause | While paused (tray), hook events are ignored and permission requests are declined at once so the terminal asks. | `pipe.rs`, `main.ts` | yes | — |
| 3.2.8 | Remote sessions over SSH | Mac: `ssh -R` socket tunnel, `nb-hook` on the server, `COUCOU_SOCKET`, heartbeat file. `coucou-hook` has a fixed socket path and no `COUCOU_SOCKET`. | `docs/REMOTE.md` | **Mac-only** (a manual `ssh -R` onto `coucou.sock` is not ruled out by the code but is undocumented and untested) | — |

### 3.3 What a session shows

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 3.3.1 | Pill name | Claude Code: last component of the session's `cwd` (fallback "Session"); other agents: their catalog name. No `/rename` title (Mac has it). | `island/hooks.ts` | yes |
| 3.3.2 | Session states | `idle`, `thinking` (prompt submitted), `working`, `question`, `approval`, `finished`, `error`, `ratelimit`. | `hooks.ts`, `core/state.ts` | yes |
| 3.3.3 | Steps | The prompt (first 60 chars); tool steps "<label> · <command/path/query, 40 chars>" with labels Runs, Reads, Writes, Edits, Searches, Searches the web, Fetches, Tasks, Agent, Lists, Notebook, Needs input; "⚠ failed"; "+ subagent" / "• subagent done"; diff steps; Hermes platform name; the final one-line answer (first paragraph of the last assistant message, ≤200 chars). Last 20 kept. | `hooks.ts`, `views/ticker.ts` | yes |
| 3.3.4 | Session end | `Stop` → finished card/badge, then after 5.2 s a non-kept pill is removed and a kept pill (main or declared) returns to idle. `SessionEnd` clears diffs and resets/removes. Codex `Interrupt` → idle. | `hooks.ts` | yes |
| 3.3.5 | Island wakes on work | `SessionStart` reveals the compact island (`work` sound); a prompt or tool call reveals it if hidden. | `hooks.ts` | yes |

### 3.4 Approvals and questions

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 3.4.1 | Permission card | See view `approval` (1.3). One code line "<tool> · <command / file_path / path / url / query / pattern / prompt>". Buttons **Deny**, **Allow**. No per-tool layout and no diff preview on the card. | `views/views.ts`, `hooks.ts`, `pipe.rs` | yes |
| 3.4.2 | Card lifetime | Stays until answered: the mouse never folds it; ⌃ or `Esc` folds it without answering; it goes away by itself when the relay hangs up (answered in the terminal), the turn ends, the same tool call's `PostToolUse` arrives, or 110 s pass. | `hooks.ts` (`approval-expired`), `pipe.rs` | yes |
| 3.4.3 | Queue | Up to 5 pending requests; the oldest is on the card, the others badge their pills; a sixth is declined to its terminal. | `core/state.ts`, `hooks.ts` | yes |
| 3.4.4 | Mis-click guards | 600 ms dead time on a fresh card; every click is logged with pointer details; in the KDE widget Allow must be a real mouse/touch click. | `views/views.ts` | yes |
| 3.4.5 | Question card | See view `question` (1.3). Only for Claude Code, Claude-in-Cursor and Claude Desktop; needs every question to have text, not be truncated, and ≥2 options. Answers are validated against the question asked. | `views.ts` `buildQuestion`, `hooks.ts`, `hook/src/reply.rs` | yes |
| 3.4.6 | Antigravity command approvals | Optional setting "Approve commands from the notch" (off by default, shown once hooks are installed; warns to reinstall hooks with the old 10 s timeout). A `run_command` that none of Antigravity's `command(...)` rules covers waits on the card with **Deny / Allow / Reply in terminal**. Rules are read (never written) from `~/.gemini/antigravity-cli/settings.json`, `~/.gemini/config/config.json`, `~/.gemini/config/projects/*.json`. | `src-tauri/src/agy_approvals.rs`, `agy_rules.rs`, `src/settings/agents.ts` | yes |
| 3.4.7 | Antigravity / notification questions | Pill turns to `question` with a sound and the island opens, showing "Answer it in your terminal." | `hooks.ts` | yes |
| 3.4.8 | Decisions recorded | Allow/Deny counts (agent and time only) feed the recap. | `recap.rs` | yes |
| 3.4.9 | "Always allow" | Mac: third button on the Claude Code card. | — | **Mac-only** |
| 3.4.10 | Plan approval card | Mac 0.5.2. | — | **Mac-only** |
| 3.4.11 | Free-text answer ("Other…") | Mac. | — | **Mac-only** |
| 3.4.12 | "Quiet when you're watching" (no sound/reveal when the session's terminal is in front) | Mac 0.5.2. | — | **Mac-only** |
| 3.4.13 | Each session apart behind its pill (per-session name/steps, session list on the card, questions side by side); sessions named after `/rename` or Claude Code's title | Mac 0.5.2 / 0.5.5. | — | **Mac-only** |
| 3.4.14 | Codex auto-review filter, Claude Desktop chats alert, Conductor sessions, terminal-sessions opt-in toggle, Hermes approvals toggle | Mac. | — | **Mac-only** |

### 3.5 Finished / error / rate-limit alerts

| Trigger | What the user gets | Sound |
|---|---|---|
| `Stop` | Green `finished` card (final line; **Open terminal** / **OK**) if the pill is in front or "alerts from every pill" is on; otherwise a `finished` badge on its pill | `finish` |
| `StopFailure` | Red `error` card with the last step; otherwise an `error` badge | `error` |
| `Notification` containing "rate limit" | `ratelimit` state (orange, sweating) | `rate` |
| `PermissionRequest` | approval or question card | `approval` / `question` |

*Where:* `src/island/hooks.ts`. *Linux:* yes. A waiting card is never covered by another alert.

### 3.6 Launching and opening sessions

| # | Feature | What | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 3.6.1 | New Claude Code session | `launch` view: project button (menu of up to 10 recent folders the sessions ran in, plus **Choose a folder…**), field "What should Claude do?", Enter/send. A terminal opens in the folder running `claude` with the prompt (passed in env `COUCOU_PROMPT`, never on a command line). Only Claude Code; no agent choice, flags, or terminal choice in the UI; no global shortcut, no dictation button. | `views/launch.ts`, `core/launch.ts`, `src-tauri/src/launch.rs` | yes | Terminal tried in order: `$TERMINAL`, `x-terminal-emulator`, `gnome-terminal`, `ptyxis`, `konsole`, `kitty`, `alacritty`, `wezterm`, `foot`, `xterm`; `$SHELL -lic`; folder picker via `zenity` or `kdialog` (not the portal; with neither it silently returns nothing). Recent projects in webview `localStorage` (`coucou.launch.projects`, `coucou.launch.folder`). |
| 3.6.2 | Open terminal | ↗ on a session card, **Open terminal** on the finished card, shortcut `jumpToTerminal`: brings the session's own terminal/editor window forward. | `src-tauri/src/session_window.rs`, `platform/linux_focus.rs`, `lib.rs::open_session` | partial | Walks `/proc` from the relay's pid to the owning terminal. KDE Plasma Wayland: a short KWin script loaded over D-Bus activates the window by pid. X11/XWayland: EWMH `_NET_ACTIVE_WINDOW`. kitty: also selects the tab via `kitten` remote control. herdr: `herdr agent focus <pane>`. GNOME/other Wayland, tmux, screen, ssh: falls back to `code <folder>` or `xdg-open <folder>`. Remembers 64 sessions in memory. |
| 3.6.3 | Open in VS Code | Fallback of 3.6.2 and the diff card's ↗ (opens the file; without `code` on PATH, opens its folder). | `lib.rs::open_in_vscode`, `open_file_in_vscode` | yes | `code` CLI |
| 3.6.4 | Open Claude Desktop | For the Claude Desktop pill: `claude-desktop.desktop` entry, else its binary, else `claude://`. | `platform/linux.rs::open_claude_desktop` | yes | Anthropic's Linux app |
| 3.6.5 | Drop a file into a session | See 1.7.4. Up to 3 sessions listed (`MAX_DROP_TARGETS`), ≤32 absolute paths, pasted with `Ctrl+Shift+V`. | `views/session-drop.ts`, `launch.rs::drop_into_session`, `flow/paste.rs` | partial | 3.6.2 focus; clipboard (arboard); XTest (X11) or RemoteDesktop portal (Wayland) |
| 3.6.6 | Start a session from the phone | Android 0.6.0 can pick one of the island's projects (folder names only) and send a prompt; always standard permission mode; ≤6 sessions per 10 min; off by default. | `phone_link/*`, setting `phoneLaunch` | yes | paired phone |
| 3.6.7 | Mac-only launch extras | Launch shortcut ⌃⌥N, dictating the prompt, iTerm2/Ghostty/Terminal support, starting Codex/Cursor/Antigravity tasks from the iPhone. | — | **Mac-only** | — |

### 3.7 Plan usage

| # | Feature | What | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 3.7.1 | Claude plan pill + card | Header pill "Claude 73%" (green <50, orange <80, red above, grey "—" without data). Card: rows "5 hours" and "Week" with bar, %, reset label ("in 1 h 20" / "Mon 9:00" / "Resetting…"), freshness ("just now / N min ago"). | `core/plan.ts`, `views/usage.ts` | yes | Claude Code CLI on a Pro/Max plan (the desktop app does not run the status line) |
| 3.7.2 | Status-line relay | **Install relay…** rewrites `statusLine.command` in Claude's `settings.json` to `coucou-hook --statusline` (same diff/backup/confirm flow); the user's previous status line is saved in `~/.local/share/coucou/statusline-previous.json` and still run (`/bin/sh -c`, 10 s, 64 KB). Only `rate_limits.five_hour/seven_day` are forwarded. **Uninstall relay…** restores it. | `hooks.rs`, `hook/src/statusline.rs`, Settings → Agents → Plan usage | yes | — |
| 3.7.3 | Codex plan pill + card | "Codex 12%"; card adds plan type and "Resets: N available · until <date>". Asked when the pill shows or is clicked and the data is older than 60 s: spawns `codex app-server` and calls `account/rateLimits/read` (15 s cap, never while paused). | `src-tauri/src/codex_plan.rs` | yes | `codex` CLI signed in with ChatGPT (searched on PATH, `~/.local/bin`, npm/Volta/Bun/pnpm/nvm) |
| 3.7.4 | Plan % in the compact island | Optional gauge next to the minis; click opens the Claude card. | `island.ts` (`compactPlan`), setting `showPlanInCompactIsland` | yes | 3.7.2 |
| 3.7.5 | Plan % in the closed island | `closedIsland = "claude"`. | `core/closed.ts` | yes | 3.7.2 |
| 3.7.6 | Persistence | Claude numbers survive a restart in `localStorage["coucou.claudePlanUsage"]`. No per-model quotas. | `views/usage.ts` | yes | — |

### 3.8 Weekly recap and statistics

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 3.8.1 | Monday card | Opens once on Monday from 08:00 (after the greeting, when an agent starts, or when the island wakes) and any day from tray → **Weekly recap**. Last completed Monday–Sunday week only. | `src/recap/recap.ts`, `views/recap.ts`, `src-tauri/src/recap.rs` | yes |
| 3.8.2 | Stats | Coding time (overlaps merged), sessions (= turns), files, +lines/−lines, commands, Top agent, Top project, Busiest day, Longest session, Permissions "N allowed, M denied", Questions. Empty week: "No activity last week". | `recap/summary.ts` | yes |
| 3.8.3 | History file | `~/.local/share/coucou/recap.json` (0600, 12-week window, ≤10 000 turns/decisions): per turn the agent pill id, project folder name, start/end, files, lines, commands, questions. Never commands, paths, contents or prompts. | `recap.rs` | yes |
| 3.8.4 | Share image | **Share image** → 1080×1920 PNG with Mochi, the week and the numbers; **Save image** (`Coucou weekly recap YYYY-MM-DD.png` in the XDG pictures dir, never overwriting), **Show in folder**, **Copy** (web clipboard; may be unavailable on WebKitGTK), switch **Hide project names**, **Back**. | `recap/share.ts`, `views/recap.ts` | yes (Copy: partial) |
| 3.8.5 | Recap on the phone | Last week's counts published to a paired Android phone (switch in Settings → Android phone). | `recap/phone.ts` | yes |
| 3.8.6 | Preferences | "Keep a history of my coding sessions" (default on), **Clear history** (Settings → General). | `recap_prefs`, `recap_set_enabled`, `recap_clear` | yes |
| 3.8.7 | "Your Coucou so far" | Lifetime totals shown after an update (11.2): agent sessions, time with agents, lines written, approvals, words dictated, time saved, calls transcribed. | `whats-new/whats-new.ts` (`soFar`) | yes |

---

## 4. Chat

No Cargo features gate any of this; all chat commands are registered on every OS. *Where (common):* `src/views/chat.ts`, `src/views/markdown.ts`, `src/core/providers.ts`, `src/core/subscriptions.ts`, `src-tauri/src/chat.rs`, `claude.rs`, `openai_compat.rs`, `local_chat.rs`, `cli_relay.rs`, `claude_code.rs`.

| # | Feature | What the user sees / does | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 4.1 | Chat view | One-line field ("Ask me anything…", then "Continue…"), send arrow, Enter to send; user bubbles, typing dots, Markdown answers; Mochi goes to `thinking`; sounds `send` / `finish` / `error`; a failure shows the error in the `note` view. Card grows with the conversation. | `views/chat.ts` (`buildPrompt`) | yes | — |
| 4.2 | Ways in | Header "Ask" tab; **Ask Claude** on the empty view; **Ask a question** after a drop; global shortcut `openChat` (`Ctrl+Alt+Space`). In-island: `Ctrl+Enter` send, `Ctrl+K` new chat. | `island/shortcuts.ts` | yes | global shortcut (10.1) |
| 4.3 | Providers (9) | `anthropic` (Anthropic, key `anthropic-api-key`, default `claude-opus-5`), `google` (key `google-api-key`, default `gemini-2.0-flash`), `openai` (key `openai-api-key`, default `gpt-4o`), `openrouter` (key `openrouter-api-key`, default `openrouter/auto`), `ollama` (setting `ollamaUrl`), `lmstudio` (`lmstudioUrl`), `custom` (any OpenAI-compatible server: `customUrl` + optional key `openai-compatible-key`), `cursor` and `copilot` (subscription only). Cloud providers always show in the picker; a local server once connected; Cursor/Copilot once their switch is on. | `core/providers.ts` | yes | APIs: `api.anthropic.com/v1/messages`, `generativelanguage.googleapis.com/v1beta/openai`, `api.openai.com/v1`, `openrouter.ai/api/v1`, `<url>/v1/chat/completions` |
| 4.4 | Model picker | The model name above the field (accent dot, label, chevron) opens a picker inside the card: provider chips, then model rows with a check on the current one. States "Loading models…", "No API key — add it in Settings." + **Open Settings**, or the provider's error. Disabled while an answer is pending. Label becomes "<model> · <tool>" when a subscription answers. | `views/chat.ts` (`buildPicker`), `core/subscriptions.ts` | yes | settings `chatProvider`, `model`, `chatModels` |
| 4.5 | Model discovery | Fetched only when the picker opens on a provider with a key/address. Anthropic: `GET /v1/models` (account's list); via Claude Code a fixed list (`claude-opus-5`, `claude-sonnet-5`, `claude-haiku-4-5`). OpenAI/Google/OpenRouter: `/models` filtered to chat models (OpenRouter free ones first). Local servers: `GET <url>/v1/models` on every open. Gemini/Codex/Cursor/Copilot subscriptions: one row "The model chosen in {tool}". | `chat.rs`, `claude.rs`, `openai_compat.rs`, `local_chat.rs`, `src/settings/claude-models.ts` | yes | — |
| 4.6 | Your AI subscriptions | Settings → Chat: one switch per provider (Claude → `claude`; Google Gemini → `agy` else `gemini`; ChatGPT → `codex`; Cursor → `cursor-agent`/`agent`; GitHub Copilot → `copilot`). On, the chat is answered by that official CLI signed in with the user's account. Each row says "{tool} found ✓" + sign-in command, or "not found" + **Install it**. Runs are read-only (plan/ask modes, no shell, no edits, no hooks/MCP/extensions, no saved session), web search for the chat only, working dir `~/.local/share/coucou/relay`, 180 s timeout. | `cli_relay.rs`, `claude_code.rs`, `src/settings/main.ts` | yes | the CLI installed and signed in; Coucou reads no credential |
| 4.7 | API keys | Settings → Chat: Claude key (Save key / Remove, status dot), Google AI, OpenAI, OpenRouter keys. Keys are write-only from the UI (it can only ask whether one exists). | `src/settings/main.ts`, `secrets.rs` | yes | Secret Service (KWallet / GNOME Keyring), service `fr.louisraille.coucou` |
| 4.8 | Local model servers | Settings → Chat → Local models: address + **Connect** for Ollama (`http://127.0.0.1:11434` or `OLLAMA_HOST`), LM Studio (`http://127.0.0.1:1234`), and an OpenAI-compatible server with optional key; then **Use in chat / In use / Disconnect**. Notices say whether the address is this PC, another machine, or plain http (warning before a key would travel over `http://`). | `local_chat.rs`, `net.rs`, settings | yes | a running model server |
| 4.9 | Streaming | Only local servers stream (text grows in place; `<think>` blocks hidden). Cloud providers and CLI subscriptions answer all at once behind the typing dots. | `local_chat.rs` (event `chat-delta`) | yes | — |
| 4.10 | Markdown answers | Headings, paragraphs, lists (nested), quotes, rules, bold, italic, inline code, links (http/https only), fenced code with a copy button. No tables, images, syntax highlighting or math. Built from text nodes, never HTML. | `views/markdown.ts` | yes | — |
| 4.11 | File attachment | One dropped file rides with the first message (chip above the field). Claude API: PDF as document, images as image blocks, text inline (≤200 000 bytes). Google/OpenAI/OpenRouter: image inline (≤5 MB), PDF text extracted, text inline. Local servers: text inline (≤24 000 chars), images/PDFs by name only. Claude Code reads the file itself. No paste-an-image, no several files, no attach button. | `chat.rs` (`checked_context`), `files.rs` | yes | paths accepted only from a real OS drop |
| 4.12 | Web search | Claude only (API server tool, or WebSearch/WebFetch through Claude Code). Other providers get no tools. | `claude.rs` | yes | — |
| 4.13 | Conversation memory | One conversation, in memory only; lost on restart; no list of chats, no search. Switching provider carries the turns over as plain text. `Ctrl+K` starts a new chat. | `chat.rs` | yes | — |
| 4.14 | Persona | Fixed system prompt "You are Mochi, {first name}'s personal AI assistant…", replies in the user's language. Not editable. | `chat.rs`, `identity.rs` | yes | GECOS full name |
| 4.15 | Gateway | Env `COUCOU_ANTHROPIC_BASE_URL` redirects Claude requests (https, or http to loopback). `ANTHROPIC_BASE_URL` is deliberately ignored. | `claude.rs` | yes | — |
| 4.16 | Chat from the phone | A paired Android phone can chat through the computer's providers (8.5). | `phone_link/chat.rs` | yes | paired phone |
| 4.17 | Mail switch in the chat | "✉ Mail" toggle next to the model: the AI sees the 40 newest Outlook messages and can answer with a mail plan card. Rendered only on Windows. | `views/chat.ts`, `views/mailplan.ts` | **Windows-only** | classic Outlook |
| 4.18 | Stop / regenerate / copy answer / edit | None of them exists in the island chat (only the per-code-block copy). | — | not implemented anywhere in `windows/` | — |
| 4.19 | Mac-only chat features | DeepSeek, Qwen, Moonshot providers; mic button to dictate in the chat; attach the front window / drag Mochi onto a window; screenshot into the chat; send the file by email; picker as a popover. | `NotchBuddy/` | **Mac-only** | — |

Conversely, OpenRouter and the custom OpenAI-compatible server exist only in `windows/`.

---

## 5. Flow (dictation), Notetaker, « OK Coucou »

All three share one speech engine: NVIDIA Parakeet TDT 0.6B v3 (int8) through sherpa-onnx (statically linked), CPU, offline, 25 languages auto-detected (no language setting). Downloaded on the user's click from Hugging Face at a pinned revision (≈700 MB with the diarizer), each file checked against its SHA-256, stored in `~/.local/share/coucou/Models/`. Microphone through cpal (PulseAudio or pipewire-pulse). *Where:* `src-tauri/src/speech/mod.rs`, `speech/audio.rs`.

### 5.1 Flow dictation

*Where:* `src-tauri/src/flow/{mod,logic,text,cleanup,hush,paste,pill,store,os_linux,os_windows,wayland}.rs`, `portal.rs`, `src/core/flow.ts`, `src/pill/main.ts`, `pill.html`, `src/hub/pages/{dictation,flowsettings,words,styles,insights}.ts`. State in `~/.local/share/coucou/Flow/{prefs,history,stats,words,snippets,styles}.json`.

| # | Feature | What | Linux | Depends on |
|---|---|---|---|---|
| 5.1.1 | Hold to talk | Hold the key anywhere, speak, release: the words are pasted where you type (hold ≥0.30 s). Off by default. | X11: yes. Wayland: only through the portal shortcut (fixed label "Ctrl+Alt+V"). | X11: XInput2 raw key events (no grab). Wayland: `org.freedesktop.portal.GlobalShortcuts`, id `flowDictate`. No display and no portal: no key at all ("use the pill's microphone"). |
| 5.1.2 | Hands-free | Two quick taps (0.40 s) lock listening; the next press pastes. Optional "Hands-free with one press". The pill's mic button always starts hands-free. | yes | — |
| 5.1.3 | Cancel | `Esc`, any other key while holding, or the pill's cancel button. | X11: yes. Wayland: **UI-only** (the portal delivers only the shortcut's down/up; the "Cancel a dictation — Esc" row is still shown). | — |
| 5.1.4 | Dictation key choice | Right Ctrl (default), Right Alt, Right Shift, Left Ctrl, Left Alt, Left Shift, Ctrl+Super, or "A shortcut of your own…" (recorder, ≤4 keys). | X11: yes. Wayland: selector and recorder hidden; the desktop's own shortcut dialog decides. | — |
| 5.1.5 | The floating pill | A see-through capsule at a screen edge (Bottom, Bottom-left, Bottom-right, Left, Right). Looks: resting; toolbar on hover (Mochi, **Dictate · {key}**, **Record a call**, **Open Coucou**); live (Mochi + nine dots following the voice, slow wave while thinking); hands-free (orange border, cancel, "Paste · or press {key}"); message bubble ("Copied · press Ctrl+V to paste", "Microphone unavailable", "Last dictation pasted"); note (red dot, clock, stop); voice (OK Coucou). Announcement cards with an action ("Download the voice model first…" → Open Settings; "Notes ready: {title}" → See). Option "Hide the pill until I dictate". | yes: gtk-layer-shell overlay (`coucou-pill`) on KDE/COSMIC/wlroots; dock-type X11 window on X11 and GNOME (XWayland), always on the primary monitor; destroyed where neither exists. Does not follow the cursor's monitor. | gtk-layer-shell, GTK input region |
| 5.1.6 | Paste | Text → clipboard → paste keystroke → previous clipboard text restored after 700 ms; kept out of clipboard history. If the keystroke fails, the pill says "Copied". | X11: XTest `Ctrl+V` (`Ctrl+Shift+V` in known terminals). Wayland: RemoteDesktop portal keyboard (asked once, token saved; a refusal is sticky until restart; terminals are not detected so `Ctrl+V` is always sent). | `arboard` (X11 / wlr data-control), `org.freedesktop.portal.RemoteDesktop` |
| 5.1.7 | Paste the last dictation again | Button in Flow → Settings only (no shortcut; Mac has ⌃⌘V). | yes | — |
| 5.1.8 | AI clean-up | Optional rewrite by Claude (`claude-haiku-4-5`): removes fillers and repeats, applies self-corrections, punctuation, spoken lists; never translates or obeys the text. Needs ≥3 words and a non-verbatim style; 4 s via API, 10 s via Claude Code; on any doubt the words are pasted as heard. | yes | Anthropic key, or the `claude` CLI |
| 5.1.9 | Styles per app | "Clean up with Claude" toggle; default style for "Other apps": As said (`verbatim`) / Natural (`natural`, default) / Polished (`polished`); per-app list with **+ Add an app** from open windows. Built-in defaults: Outlook, Thunderbird → polished; Slack, Discord, WhatsApp, Telegram, Teams → natural; Claude, Windows Terminal, VS Code, Cursor, gnome-terminal, Konsole, kitty → verbatim. | X11: yes. Wayland: **UI-only** (`foreground_app()` returns None, so only the default style applies; "Add an app" lists XWayland windows only). | `_NET_ACTIVE_WINDOW` / `WM_CLASS` |
| 5.1.10 | Dictionary | Names and jargon Coucou always spells right (chips, add/delete), plus **Replacements** ("Heard → Written"). Applied by local rules; the first 200 words also go into the clean-up prompt (not recogniser hot-words). | yes | — |
| 5.1.11 | Snippets | "What you say" trigger → the whole text pasted verbatim (survives the clean-up); new / edit / delete. | yes | — |
| 5.1.12 | History | Dictation page: entries grouped by day with time, app tag, text, Copy, Delete; search; ≤300 shown. Retention: Don't keep / 7 days / 30 days (default) / 1 year / Forever. **Erase the history**, **Erase everything**. | yes (app tag empty on Wayland) | — |
| 5.1.13 | Statistics | Statistics page (Week / Month / All): Words dictated, Time saved (vs typing at 45 wpm), Speed (wpm), Dictations, bar chart "Words per day", "Where you dictate" (top 8 apps). Dictation page card: words, wpm, days in a row, "Unlimited and free". Counted locally; survive history deletion. | yes ("Where you dictate" empty on Wayland) | — |
| 5.1.14 | Microphone choice | "System default" or a named input. | yes | PulseAudio / PipeWire |
| 5.1.15 | Silence while you speak (hush) | "Mute the computer while you speak": other apps go quiet while Coucou listens. | **Windows-only** (no-op on Linux; toggle hidden) | WASAPI |
| 5.1.16 | Model control | Download / progress / Retry / Installed / **Remove the models**. | yes | Hugging Face |
| 5.1.17 | Setup + status | Setup card "Turn on dictation" on the Dictation page; sidebar status line ("Dictation is off", "Downloading the voice model…", "Ready · hold {key}", "Use the pill's microphone to dictate"). | yes | — |
| 5.1.18 | Translation mode ("Translate to", ~70 languages) | Mac 0.5.0. | **Mac-only** (no pref, command or UI in `windows/`) | — |
| 5.1.19 | Prompt mode (dictation becomes a structured prompt) | Mac 0.5.0. | **Mac-only** | — |
| 5.1.20 | Other Mac-only Flow items | Apple's own recognition as second engine; fn / right ⌘ keys; raw "heard" text kept beside the rewrite; start cue; "no text field focused" detection; screen-capture + Flow key tie-in; Accessibility permission flow; Dock-icon option. | **Mac-only** | — |

### 5.2 Notetaker

*Where:* `src-tauri/src/notes/{mod,builder,export}.rs`, `src/hub/pages/notes.ts`. Notes in `~/.local/share/coucou/Notes/<id>/note.json`.

| # | Feature | What | Linux | Depends on |
|---|---|---|---|---|
| 5.2.1 | Record a call | **Record a call** on the Notetaker/Dictation page or in the pill toolbar; stop with "■ Stop · mm:ss" or the pill's stop button. Auto-stop after 15 min of silence or 4 h. No bot joins; no meeting detection. | yes | Parakeet model |
| 5.2.2 | What is captured | Microphone = "me"; what the computer plays = "others" (falls back to mic only). WAVs are deleted once the transcript is written. | yes | monitor source of the default output (PulseAudio / PipeWire); Windows: WASAPI loopback |
| 5.2.3 | Live transcript | Lines appear as people speak, labelled Me / Others. | yes | — |
| 5.2.4 | Final transcript by person | Re-transcribed with word timings; voices told apart: "Me", "Person 2", "Person 3"… (rename by clicking a chip); echo of the other side removed from your lines. | yes | pyannote segmentation 3.0 + 3D-Speaker models (~30 MB) |
| 5.2.5 | AI summary | Title, 2–4 sentence summary, up to 6 key points, to-dos with owner and deadline (checkboxes). Automatic if "Summaries" = "Claude (your key)", else **Write the summary**; "No summary" option. | yes | Anthropic key or `claude` CLI; no local summariser (Mac has Apple Intelligence) |
| 5.2.6 | Notes page | Left: calls by day with status (Recording… / writing… / failed). Right: title (click to rename), tabs Summary / Transcript, **Copy as Markdown**, **Export as Markdown…**, Delete (confirm), **Retry** after a failure. | yes | — |
| 5.2.7 | Export | Markdown only. | **partial**: the Save-As chooser is `#[cfg(windows)]`; on Linux it writes `~/Documents/<title>.md` and opens the folder. | — |
| 5.2.8 | Mac-only | Edit a transcript line / "Said by…" / delete a line; Claude correcting misheard words and remembering names (`vocabulary.json`); Apple Intelligence summaries. | **Mac-only** | — |

### 5.3 « OK Coucou » (voice ask)

*Where:* `src-tauri/src/voice/{mod,wake,brain}.rs`, `src/island/voice.ts`, `src/hub/pages/voice.ts`, `src/pill/main.ts`. Prefs live in Flow's `prefs.json`.

| # | Feature | What | Linux | Depends on |
|---|---|---|---|---|
| 5.3.1 | Turn on | Notch → OK Coucou: "Listen for « OK Coucou »" (off by default). | yes | **Anthropic API key mandatory** (Claude Code cannot stand in), Parakeet, microphone |
| 5.3.2 | Wake detection | No wake-word model: an energy detector cuts the mic stream into utterances, Parakeet transcribes each, a text matcher looks for `ok/okay/hey` + `coucou` and many misspellings. Phrase not configurable. | yes | — |
| 5.3.3 | Conversation flow | "OK Coucou <question>" is answered at once; "OK Coucou" alone opens a 7 s window; an answer ending in "?" accepts a follow-up for 8 s. No push-to-talk key or button. | yes | — |
| 5.3.4 | The brain | Claude (`claude-haiku-4-5`, fallback to the chat's model) with Coucou's tools; short spoken answers; conversation forgotten after 90 s. Only the words after the wake phrase leave the computer. | yes | Anthropic API |
| 5.3.5 | Tools | `pills` (add / remove / set main / list); `service_info` (pills, agent sessions, plan %, Spotify now playing, service cards); `music` (Spotify play/pause/next/previous/volume; "play X" only opens Spotify's search); `open_app` (matches `.desktop` entries, `gtk-launch`); `prepare_email` (opens a `mailto:` link, never sends, no contact lookup); `web_search`. | yes | MPRIS; `.desktop` files; default mail app |
| 5.3.6 | Spoken answer | "Coucou answers out loud": System voice / ElevenLabs (Female / Male, own key) / Text only. | partial: system voice is the webview's `speechSynthesis`, else `spd-say`, else `espeak-ng`; with none, silent text | ElevenLabs API (`elevenlabs-api-key`) |
| 5.3.7 | What is shown | Everything appears in the Flow pill (not the island): bubble with what was heard and the answer, dots following the voice / thinking wave, a ✓ for an action without text, error "Coucou couldn't answer: check your Claude key…". | yes where the pill exists | — |
| 5.3.8 | Automatic pauses | Does not listen during a dictation, a call recording, or while it speaks. | yes | — |
| 5.3.9 | Mac-only | Speed slider and pitch; wake-phrase choice / sensitivity (plan in `docs/VOICE.md`; **unsure** what shipped); emails by voice with contact lookup and a mail card in the notch; Apple Music; answer shown under the notch; listen/voice language pickers; TTS test; voice history. | **Mac-only** | — |

---

## 6. Mail

There are three unrelated mail surfaces. None of them talks to Gmail, Microsoft Graph or IMAP; there is no OAuth and no AI triage.

| Piece | Mac | Windows | Linux |
|---|---|---|---|
| Provider | Apple Mail via AppleScript (GitHub build) | classic Outlook via COM/PowerShell (never the "new Outlook") | none in the island; an HTTP dashboard for "lab mail" (fork) |
| Mail pill (`integration_mail`), card, search, filters, actions | yes | yes | **not offered** (`support: "windows"`) |
| Auto-sort, rules, banned words, VIP, journal with Undo | yes | yes | **UI-only**: pages hidden from the sidebar but reachable (`coucou --open mailOverview`, settings search); settings save, nothing consumes them |
| Chat "Mail" switch, mail plans, mail merge, sending | yes | yes | Windows-only (toggle hidden; a plan card would render but every step fails with "Outlook is only reached on Windows.") |
| A Mochi that drafts a reply when a mail arrives | yes (0.7) | no | no |
| Send a dropped file by email | yes (Resend or Apple Mail) | placeholder view | placeholder view |
| Voice "prepare an email" | yes, with contact lookup and a card | `mailto:` | `mailto:` |
| Lab mail page (fork) | no | hidden | yes (needs the dashboard) |
| Plasma widget mail (fork) | no | no | yes (needs the dashboard) |

### 6.1 Outlook mail (upstream; backend Windows-only)

*Where:* `src-tauri/src/mail/{mod,outlook,triage,plan,store,pdf}.rs`, `src/core/mail.ts`, `src/views/mail.ts`, `src/views/mailplan.ts`, `src/hub/pages/mail.ts`.

| # | Feature | What | Status |
|---|---|---|---|
| 6.1.1 | Mail card | Header "Outlook · Inbox" with the unread number; magnifier search (free words, `from:`, `subject:`, quoted phrases; ≤60 results); filter chips All / Unread / Important / Today; rows with unread dot, sender, flag, age, subject; **Load more** (+12, ≤60). No badge/sound on new mail. | Windows-only |
| 6.1.2 | Reading and acting | Sender, time, subject, first 1 200 chars; **Open in Outlook**, **Reply** (Outlook's own window), **Mark as read**, **Important / Not important**, **Junk**, and in ⋯ **Always important (VIP)**, **Always ignore this sender**. No delete, archive, forward, compose or in-app editor. | Windows-only |
| 6.1.3 | Automatic sorting | "Sort new messages automatically" (off by default): only messages arriving afterwards, each once. Order: VIP (address or `@domain`) → Important; banned words (whole words) → Junk; then the first matching rule. Never deletes. | Windows-only backend |
| 6.1.4 | Rules | "If [sender / domain / subject / text / account] contains … then [Junk / important / read / Move to mailbox…]"; list with enable toggle and delete. | UI-only on Linux |
| 6.1.5 | Banned words, VIP | Chip lists with add/remove. | UI-only on Linux |
| 6.1.6 | Overview + journal | Stat tiles (sorted today / sent to Junk / marked important), "Sent by Coucou" list, journal of every action with its reason, **Undo** per row, **Clear**. | UI-only on Linux |
| 6.1.7 | Mail in the chat | The model gets the 40 newest messages (text for the 8 newest and up to 3 named ones) and may answer with a plan. | Windows-only |
| 6.1.8 | Mail plan card | Steps: flag / junk / read / move, reply drafts (opened in Outlook, never sent), send, mail merge (each recipient gets their page of a PDF, split with `lopdf`), save attachments. Buttons **Send me a test**, **Run (N)** with a 5 s cancellable countdown, Cancel, progress "N done · M failed". Nothing is sent without a click. | Windows-only |
| 6.1.9 | Store | `<config>/mail/{settings,journal,sent,seen}.json`; no bodies stored. | all (unused on Linux) |

### 6.2 Lab mail (**Fork**) — the only mail that works on Linux

| # | Feature | What | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 6.2.1 | Lab › Mail page | Read-only list from the Mission Control dashboard's mailbox (mail-hub): unread dot, sender, subject, account, time (snippet as tooltip). Buttons **Unread** (filter) and **Refresh**. No open, reply, mark-read, body view or search. | `src/hub/pages/labmail.ts` | yes | `GET {base}/api/mail?limit=60` on `http://127.0.0.1:8811`, then a hard-coded tailnet host on port 8811; base remembered in `localStorage["coucou.lab.mailBase"]`. The dashboard is not in this repo. |
| 6.2.2 | Plasma widget mail | Panel text "N unread"; a glance card; a Mail tab with account chips, "Unread only", sections Priority / Everyone else / Newsletters and automated, **Open in dashboard**. Read-only; classification by regex and a highlight list. | `linux/plasma/org.coucou.lab/contents/ui/MailTab.qml`, `MailGlance.qml`, `contents/code/lab.js` | yes (Plasma 6) | same dashboard, polled every 60 s |

---

## 7. Pills, integrations and services

### 7.1 Pill catalog

Sources: `NotchBuddy/Sources/CoucouKit/PillCatalog.swift` (Mac) and `src/core/pills.ts` (Windows/Linux). IDs are contract values (settings, key store, hook routing). Categories: "Where you code" (`workspace`), "Agents" (`agent`), "AI for the chat" (`ai`), "Services" (`service`).

| ID | Name | Category | Colour | Mac | `windows/` (support) | Connected when |
|---|---|---|---|---|---|---|
| `integration_claude` | Claude Code (Mac: "VS Code") | workspace | `#F5F6F8` | yes | yes | hooks installed |
| `agent_cursor` | Cursor | workspace | `#C0C4CC` | yes | yes | hooks |
| `agent_antigravity` | Antigravity | workspace | `#E879F9` | yes | yes | hooks |
| `agent_codex` | Codex | workspace | `#2DD4BF` | yes | yes | hooks |
| `agent_gemini` | Gemini CLI | agent | `#8AB4F8` | yes | yes | hooks |
| `agent_copilot` | Copilot CLI | agent | `#818CF8` | yes | yes | hooks |
| `agent_muse` | Muse Code | agent | `#38BDF8` | yes | yes | hooks |
| `agent_opencode` | OpenCode | agent | `#4ADE80` | yes | yes | plugin |
| `agent_amp` | Amp | agent | `#F59E0B` | yes | yes | plugin |
| `agent_hermes` | Hermes | agent | `#C084FC` | yes | yes | plugin |
| `agent_claude-desktop` | Claude Desktop | agent | `#D97757` | yes | yes | nothing to set up |
| `ai_anthropic` | Anthropic | ai | `#E07950` | yes | yes | key `anthropic-api-key` |
| `ai_google` | Google AI | ai | `#4285F4` | yes | yes | key `google-api-key` |
| `ai_openai` | OpenAI | ai | `#10A37F` | yes | yes | key `openai-api-key` |
| `ai_ollama` | Ollama | ai | `#FACC15` | yes | yes | `ollamaUrl` set |
| `ai_lmstudio` | LM Studio | ai | `#A3E635` | yes | yes | `lmstudioUrl` set |
| `integration_resend` | Resend | service | `#22C55E` | yes | yes | key `resend-api-key` |
| `integration_n8n` | n8n | service | `#F29B38` | yes | yes | `n8n-url` + `n8n-api-key` |
| `integration_vercel` | Vercel | service | `#7C5CFF` | yes | yes | `vercel-token` |
| `integration_github` | GitHub | service | `#F4505E` | yes | yes | `github-token` |
| `integration_gitlab` | GitLab | service | `#FC6D26` | **no** | yes | `gitlab-url` + `gitlab-token` |
| `integration_gitea` | Gitea (also Forgejo) | service | `#609926` | **no** | yes | `gitea-url` + `gitea-token` |
| `integration_notion` | Notion | service | `#8C8C8C` | yes | yes | `notion-api-key` |
| `integration_calcom` | Cal.com | service | `#C9956A` | yes | yes | `calcom-api-key` |
| `integration_stripe` | Stripe | service | `#0570DE` | yes | yes | `stripe-api-key` |
| `integration_music` | Apple Music | service | `#FA2D48` | yes | declared with `support: "no"`, never offered | — |
| `integration_spotify` | Spotify | service | `#1DB954` | yes | yes | nothing to set up |
| `integration_mail` | Mail | service | `#2F8CFF` | yes | `support: "windows"` (not on Linux) | — |
| `integration_whatsapp` | WhatsApp | service | `#25D366` | yes | yes | gateway linked |
| `integration_crypto` | Crypto | service | `#F7931A` | yes | **not declared** | — |
| `integration_coucoudoro` | Coucoudoro | service | `#0EA5E9` | yes | **not declared** | — |
| `integration_portfolio` | Portfolio | service | `#FFD700` | yes | **not declared** | — |

Also: any hook tagged `coucou_agent: <name>` creates an off-catalog pill `agent_<name>` for the life of its session; this fork adds `agent_fcc-claude` and herdr pane pills (ids like `w2:p4`). Chat providers `openrouter`, `custom`, `cursor`, `copilot` are providers but not pills. No Linear, Jira, Sentry, Slack, Home Assistant or weather integration exists in either catalog.

### 7.2 Pill mechanics

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 7.2.1 | Declaring pills | One main workspace tool (Claude Code / Cursor / Antigravity / Codex; always on, no slot) + up to 4 declared pills. Defaults: main `integration_claude`; declared Resend, n8n, Vercel, GitHub. | `core/pills.ts`, Settings → Active pills / Integrations | yes |
| 7.2.2 | Idle card of a pill | Title + status line with a green/red dot: "Hooks installed / not installed", "Key configured (· model) / not configured", "Connected / Not connected", "Ready · no setup needed", "Coming soon", or the poller's error ("Invalid API key (401)", "API error N", "No connection: …"). Actions: **Open {name}**, **Refresh**, **Settings…**; AI pills: "Chat with…". | `views/integrations.ts` | yes |
| 7.2.3 | Integration alert | A new item sets the pill to finished/error with a label, badges it if not in front, plays `finish`/`error`, reveals the compact island, and resets after 60 s. Silent on the first poll after launch; ignored while paused. | `island/integrations.ts` | yes |
| 7.2.4 | Polling rules | Each poller ticks only when the app is not paused, its pill is declared and its key exists; 10 s HTTP timeout; opening a card may refresh. | `src-tauri/src/integrations.rs` | yes |
| 7.2.5 | Secrets | Every key and instance URL lives in the OS key store, never on disk, never returned to the UI. | `src-tauri/src/secrets.rs` | yes (Secret Service: KWallet / GNOME Keyring; a locked/missing store leaves pollers silently idle — **unsure**, untested) |

### 7.3 Each service

All below are **Linux: yes** unless stated (no `cfg` gating in `integrations.rs`, `github.rs`, `calcom.rs`). Cards only open links; nothing is merged, approved, re-run, paused or paid from the island.

| Service | Connect | Poll | Card shows | Actions | Alerts |
|---|---|---|---|---|---|
| **GitHub** (`src/core/github.ts`, `views/github.ts`, `src-tauri/src/github.rs`) | token (classic `repo`, or fine-grained read on PRs, statuses, Actions) | stats 5 min; pulse 5 min (1 min while a CI runs; on card open if >1 min old); contributions 30 min. REST + GraphQL | Header: ★ stars + 7 squares (last 7 days of contributions). Rows **My PRs** (count, "N failing"/"running"), **To review**, **Default branch CI** (10 most recently pushed repos). Detail lists: CI dot, `repo#N`, title, Draft tag / repo, branch, failing-running-passing. **Activity**: 23-week contribution grid, hover or click a day for its count, total past year. | open a PR, a repo's Actions page, the profile (github.com only); `Ctrl+↓/↑` walk the list, `Ctrl+O` opens | badge + sound when a PR's CI turns red/green, a default branch breaks, or a review is requested |
| **GitLab** (not on Mac) | instance URL (default gitlab.com) + token (`read_api`, `read_user`) | 5 min, API v4 | same pulse card titled GitLab: MRs created by me, reviews for me, default-branch pipelines, activity from events | open links on the configured instance only | none |
| **Gitea / Forgejo** (not on Mac) | instance URL + token | 5 min, API v1 | same pulse card titled Gitea: open PRs, review requests, default-branch CI (commit statuses, else latest Actions run), heatmap | open links on the instance; ↗ opens the instance | none |
| **n8n** | instance URL + API key | 15 s | the newest finished execution: workflow name with green/red dot; detail: Success/Failed badge, failing node and error, or last node "· N items" and up to 4 fields | **Open n8n**, Refresh | each new finished execution (success or error) with sound |
| **Stripe** | secret key | 30 s | balance (first currency) and the 3 latest charges (description, +amount, age, green/red dot) | **Open Stripe** | each new charge (always shown as a success, even a failed one) |
| **Vercel** | token | 30 s | 3 latest deployments (project, age, dot); detail: Ready/Error/Canceled badge, commit message, branch, time, URL | open the deployment URL, **Open Vercel** | each new deployment (ready or error) |
| **Resend** | API key | 60 s | total + 3 latest emails (recipient, age, subject; green if delivered) | **Open Resend** | none |
| **Notion** | integration token | 5 min | "Recent": 3 most recently edited pages (icon, title, age) | click opens the page | none |
| **Cal.com** (`views/calendar.ts`, `src-tauri/src/calcom.rs`) | API key | 5 min, API v2, next 60 days | "Schedule": next 3 bookings; **Details** → month grid (Previous / Today / Next), days with bookings marked; click a day, then a booking for time range, attendee name, email, notes | **Open Cal.com**; read-only | none |
| **Spotify** (`core/spotify.ts`, `views/spotify.ts`, `island/spotify.ts`, `src-tauri/src/spotify.rs`) | nothing to type (switch in Integrations; "Not installed" hint) | none: one thread waits on D-Bus signals while the pill is declared | Pill: dancing mini character, track title as label, Play/Pause and Next on hover. Card: cover, title, "artist · album", progress bar (drag to seek), Shuffle, Previous, Play/Pause, Next, Repeat, volume slider; "Not playing" + **Open Spotify**, or "Spotify not installed" + **Get Spotify**. Ads shown as "Advertisement". No "like". | play/pause, next, previous, seek, shuffle, repeat, volume, open the app | music starting reveals the compact island silently; Mochi dances |
| | | | | Linux backend: MPRIS on the session bus, name `org.mpris.MediaPlayer2.spotify` only (no other player is read); covers fetched by Rust from Spotify's CDN. Windows backend: system media transport controls. | |
| **WhatsApp** | see 7.4 | webhook, else every 20 s | see 7.4 | reply, ignore a chat, open WhatsApp | new message |
| **Mail** | see 6 | — | — | — | Windows-only |
| **Apple Music** | — | — | Mac: now playing, play/pause/skip on hover, Mochi dances | — | **Mac-only** |
| **Crypto** | — | — | Mac: price, 24 h change, hourly closes (Coinbase / OKX public data) | — | **Mac-only** |
| **Portfolio** | — | — | Mac: holdings over 16 networks and 5 exchanges, 7-day sparklines | — | **Mac-only** |
| **Coucoudoro** | — | — | Mac: work/rest timer card with start, pause, stop; lengths in Settings | — | **Mac-only** (only orphan strings "Coucoudoro · Work/Rest" in `src/i18n/strings.json`) |

Phone-side service actions (redeploy, promote, cancel build; re-run CI, approve, squash-merge; n8n activate/deactivate/retry) exist only on the Mac ↔ iPhone link.

### 7.4 WhatsApp (experimental)

*Where:* `src-tauri/src/whatsapp/{mod,gateway,install,process,provider,model,prefs,webhook,archive}.rs`, `src/core/whatsapp.ts`, `src/views/whatsapp.ts`, `src/island/whatsapp.ts`, `src/settings/whatsapp.ts`. All **Linux: yes**.

| # | Feature | What | Depends on |
|---|---|---|---|
| 7.4.1 | Gateway | An unofficial WhatsApp-Web gateway on this computer: GOWA (a Go binary) or a user-run OpenWA. No node sidecar. | GOWA / OpenWA |
| 7.4.2 | One-click install / update | **Install WhatsApp** downloads GOWA's release zip for this OS/arch from GitHub, verifies its SHA-256, unpacks to `~/.local/share/coucou/GOWA/`; **Update** fetches the latest. Progress: checking, downloading, verifying, installing, done, failed. | GitHub (only on these clicks) |
| 7.4.3 | Process | Started as `gowa rest --host=127.0.0.1 --port=… --auto-download-media=false`; restarted at most once per 60 s; stopped when Coucou quits or the integration is turned off. | — |
| 7.4.4 | Pairing | QR code shown in Settings (scan from WhatsApp → Linked devices); states off / connecting / needs QR / connected / unreachable / unauthorized / failed; "Connected as {number}". No pairing code, no unpair button. | a phone with WhatsApp |
| 7.4.5 | Receiving | Webhook on `127.0.0.1:47823/whatsapp`, HMAC-SHA256 signed with a secret in the key store; falls back to polling every 20 s. Statuses and channel posts are not chats. | — |
| 7.4.6 | Pill and alert | New message: pill shows the conversation name (never the text), green badge, Mochi `happy`, `pop` sound (≤1 per 4 s), compact island revealed. Two gateway failures: red badge. | — |
| 7.4.7 | Card: conversations | "N unread"; one row per conversation: initials avatar, name, age, one-line preview, unread bubble. Media as labels (Photo, Video, Voice message, Document, Sticker, Location, Contact), never downloaded. Right-click → **Ignore this chat**. | — |
| 7.4.8 | Card: one conversation | Last 10 messages as bubbles + reply field; Enter sends, Shift+Enter new line, Esc back; a draft holds the island open; ↗ opens WhatsApp Desktop (`whatsapp://send?phone=…`) or WhatsApp Web. | `xdg-open`, `xdg-mime` |
| 7.4.9 | Replying | Text only, only to a conversation already in the inbox, ≤4 096 chars, ≤6 sends per minute, never without Enter/click. | — |
| 7.4.10 | Options | "Show my WhatsApp messages" (off by default), "Mute groups (unless I'm mentioned)" (on), "Mark as read when I open a conversation" (on; otherwise only on reply), ignored chats list, Advanced: own GOWA/OpenWA address + credential, "Start GOWA automatically" + typed binary path, webhook port, **Save WhatsApp**, **Test connection**. | `~/.config/coucou/whatsapp.json` + key store |
| 7.4.11 | Privacy | Messages in memory only (20 per conversation), never logged or written, forgotten on quit; no profile photos; no AI involved. | — |
| 7.4.12 | Mac-only | "Stay quiet during a Focus"; file picker for the GOWA binary. | **Mac-only** |

---

## 8. Phone link, relay, Botan

*Where:* `src-tauri/src/phone_link/{mod,hub,server,pairing,discovery,admission,chat,chat_backend,relay_client,relay_crypto}.rs`, `src/island/phone-link.ts`, `src/island/phone-services.ts`, `src/settings/phone.ts`, `src/recap/phone.ts`, `src/core/phone-chat.ts`; protocol in `docs/ANDROID_LINK.md`, `docs/RELAY_LINK.md`. No OS gating: everything in `windows/` here is **Linux: yes**.

| # | Feature | What | Depends on |
|---|---|---|---|
| 8.1 | Phone link switch | Settings → Android phone → "Phone link" (off by default; nothing listens until it is on). The island itself shows no phone indicator. | Secret Service (mandatory: certificate, key and token live there; the link refuses to start without it) |
| 8.2 | Pairing | **Show pairing code** → QR code + link field + **Copy link** (`coucou://pair?v=1&host=…&port=…&fp=…&token=…&name=…`). One shared token and a pinned self-signed certificate; no expiry. **Pair again** replaces the token and disconnects every phone (the only revocation; no device list). Status "Phones connected: N". | same Wi-Fi/LAN |
| 8.3 | Discovery | mDNS service `_coucou._tcp.local.` announced while the link is on (IPv4 only). | pure-Rust `mdns-sd`, UDP 5353 |
| 8.4 | Local server | TLS on TCP port 47821 (or any free one), newline-delimited JSON, protocol v1; private/loopback/link-local peers only (Tailscale's 100.64/10 range is refused); ≤8 connections; rate limits. | LAN; firewall |
| 8.5 | What the phone can see and do | Always: up to 16 sessions with state. **Approvals**: Allow/Deny within 115 s (a command longer than 500 chars can only be denied; no "always"); the island's card closes when the phone decides. Behind separate switches (all off by default): **session details** (steps, final line, folder name, colour); **answers** to Claude Code's questions; **diffs** (changed files, ≤200 lines); **plan usage**; **weekly recap**; **service cards** (Stripe, GitHub, Vercel, n8n, Resend, Notion, Cal.com; read-only); **chat** through the computer's providers with a per-model allowlist; **start a Claude Code session** (3.6.6). Mochi's outfit is mirrored. Not possible: sending a prompt into a running session, stopping one, service actions. | paired phone |
| 8.6 | Relay ("Away from home Wi-Fi") | Optional outbound WebSocket to a relay the user deploys (`wss://<host>/v1/room/<room>`), end-to-end encrypted (AES-256-GCM, keys from the pairing); settings: switch, relay address, relay access key, status line. **Hidden** unless Coucou starts with `COUCOU_RELAY_SETTINGS=1` or a relay is already on. Self-host: Cloudflare Worker in `android/relay/` or a Node dev relay. | a deployed relay |
| 8.7 | Coucou for Android | Kotlin/Compose app in `android/` (Android 11+, by @Rhytam23): the only phone client `windows/` serves. App-side features built on the link: approvals with fingerprint, notifications, optional overlay island, quick-settings tile, nine home-screen widgets, spoken alerts, quiet hours, per-agent mute, Share to Coucou, 16 languages. | — |
| 8.8 | Coucou on iPhone | Sessions, approvals with Face ID, Live Activity / Dynamic Island, actionable notifications, widgets, Siri, Spotlight, Focus filter, services with actions, "send the next instruction"; through the user's private iCloud (no pairing). Live Activity pushes go through `relay/` (a different Cloudflare Worker holding the APNs key). | **Mac-only** (links to the Mac app only) |
| 8.9 | Botan | (a) the iPhone app's new name/branding; (b) a hardware device (Bluetooth, 6-digit passkey) showing one line of agent state with one button: press = allow, double press = deny, hold = pick the shown answer (`docs/BOTAN_LINK.md`). In `windows/` only the "Botan: Mochi is leaving the notch. Join the founders ↗" line of the What's-new card exists. | **Mac-only** (link); the promo line is on Linux |
| 8.10 | WhatsApp | See 7.4 (not part of the phone link). | — |

---

## 9. Settings: the Coucou window, every page, every key

### 9.1 The window

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 9.1.1 | Coucou window ("hub") | 1100×720 window (min 820×560) titled "Coucou", created hidden at launch; closing only hides it. Opens from tray **Open Coucou** / **Settings…**, by launching `coucou` again, `coucou --open <page>`, the island's **Settings…** link, `Ctrl+,` in the island, and at launch when "Open this window when you open Coucou" is on and the app was not started with `--autostart`. | `settings.html`, `src/settings/main.ts`, `src/hub/shell.ts`, `src-tauri/src/lib.rs` (`show_hub`) | yes |
| 9.1.2 | Sidebar | Brand (live character, clickable) + search field + groups + status line + "Coucou {version}". Groups: **Flow** (Dictation, Notetaker, Statistics, Dictionary, Snippets, Styles, Settings), **Notch** (General, Active pills, Agents, Chat, OK Coucou, Integrations, Android phone, Shortcuts), **Mail** = on Windows the Outlook pages (Overview, Rules, Banned words, VIP), on every other OS this fork's lab pages (Projects, herdr, Mail). | `hub/shell.ts` (`FLOW_PAGES`, `NOTCH_PAGES`, `MAIL_PAGES`, `LAB_PAGES`) | yes |
| 9.1.3 | Page ids | `dictation, notes, insights, dictionary, snippets, styles, flowsettings, general, pills, agents, chat, voice, integrations, phone, shortcuts, mailOverview, mailRules, mailBanned, mailVIP, lab, labMail, herdr` (22). | `hub/shell.ts` `PageId` | yes |
| 9.1.4 | Hero band | Per-page coloured band with title, subtitle, action buttons, particles and walking Mochis (2.6.4); brightens with the voice while dictating; stops animating when the window is hidden. Lab pages reuse the General theme. | `hub/hero.ts` | yes |
| 9.1.5 | Search the settings | "Search settings": accent- and case-insensitive, all words must match, ≤30 hits, Enter opens the first, Esc clears; a hit opens the page and (Flow and Outlook pages only) scrolls to the box and makes it glow. 51 entries. | `hub/search.ts` | **partial**: the index is a port of the Mac's and 109 of its 143 strings have no translation entry, so raw keys (`hub.settings.keys`, `flow.enable`…) are displayed; it lists settings that do not exist here (demo, display position, vitals, hotkey, Claude Desktop chats, voice language/history) and the Outlook pages on Linux; lab pages are not indexed. |

### 9.2 Pages and their controls

Setting keys in `code` are `settings.json` keys unless marked (Flow) = `Flow/prefs.json`.

**Dictation** (Flow) — greeting "Hello {first name}"; **Record a call**; setup card ("Turn on dictation" → `enabled` (Flow); Parakeet download control); History with search, Copy, Delete; numbers card; Notetaker promo link. Linux: yes.

**Notetaker** (Flow) — see 5.2. No settings keys. Linux: yes.

**Statistics** (Flow) — see 5.1.13. Period not persisted. Linux: yes.

**Dictionary / Snippets** (Flow) — see 5.1.10–11 (`Flow/words.json`, `Flow/snippets.json`). Linux: yes.

**Styles** (Flow) — "Clean up with Claude" → `cleanup` (Flow, false); "Other apps" → `defaultStyle` (Flow, natural); per-app list (`Flow/styles.json`). Linux: yes on X11, UI-only on Wayland.

**Settings** (Flow):

| Control | Type / options | Key (Flow) | Default | Linux |
|---|---|---|---|---|
| Hold a key to dictate anywhere | toggle | `enabled` | false | yes |
| Hold to dictate | select (7 keys + own shortcut) | `key` | `right_ctrl` | X11 only (Wayland: fixed "Ctrl+Alt+V" keycap) |
| Your shortcut | recorder | `keyCombo` | [] | X11 only |
| Where the pill is | Bottom / Bottom-left / Bottom-right / Left / Right | `edge` | bottom | yes |
| Hide the pill until I dictate | toggle | `hidePill` | false | yes |
| Hands-free with one press | toggle | `oneTapHandsFree` | false | yes |
| Paste the last dictation again | button | — | — | yes |
| Microphone | select | `mic` | system default | yes |
| Mute the computer while you speak | toggle | `muteOthers` | true | hidden on Linux (Windows-only) |
| Parakeet, on your computer | download control | — | missing | yes |
| Summaries | Claude (your key) / No summary | `summaryEngine` | claude | yes |
| Open this window when you open Coucou | toggle | `openAtLaunch` | true | yes |
| Keep the history | Don't keep / 7 days / 30 days / 1 year / Forever | `keepDays` | 30 | yes |
| Erase the history / Erase everything | buttons (confirm) | — | — | yes |

**General** (Notch):

| Control | Type / options | Key | Default | Linux |
|---|---|---|---|---|
| Sound | toggle + volume slider 0–0.2 | `soundEnabled`, `soundVolume` | true, 0.12 | yes |
| Open sounds folder / Reload sounds ("N custom") | buttons | — | — | yes (`~/.config/coucou/sounds`) |
| Open on hover | toggle | `openOnHover` | false | yes |
| Open for every pill's alerts | toggle | `alertsFromAllPills` | false | yes |
| Show clock in the island | toggle | `showClock` | false | yes |
| Closed island shows | Mochi / The time / The date and the time / Claude usage / What's playing / Nothing, just the island / Hide the island | `closedIsland` | mochi | yes |
| Auto-close … seconds after you leave the island | number 5–120 | `autoCloseInterval` | 15 | yes |
| Island lives on | Main display / Display under the cursor / each monitor | `screen` | primary | "Display under the cursor" has **no Linux backend** (the cursor position is never available, so it resolves to the primary display) |
| Launch at startup | toggle | `autostart` | false | yes (XDG autostart entry via `tauri-plugin-autostart`, arg `--autostart`) |
| Weekly recap: Keep a history of my coding sessions / Clear history | toggle + button | `recap.json` prefs | on | yes |
| Updates: Tell me when a new version is out / Check now / Install {v} or Get {v} on GitHub | toggle + buttons | `update.json` `consent` | unset | announce only on Linux |
| Language | System + 14 languages | `language` | "" | yes |

**Active pills** (Notch) — slot counter "{used}/4 slots in use"; **Main tool** select (`mainPill`); a switch per pill in "Where you code", "Agents", "AI for the chat" (`activeIntegrations`), each with a state hint and a colour dot opening a 10-colour palette + Default (`pillColors`). Services are switched on the Integrations page. Linux: yes.

**Agents** (Notch) — Claude Code block (status, config path, relay path, Install/Reinstall/Uninstall hooks with diff review); the same per agent (Codex, Copilot CLI, Muse Code, Gemini CLI, Antigravity, Cursor, OpenCode, Amp, Hermes); Antigravity "Approve commands from the notch" (`agyApprovalsEnabled`, false); **Plan usage**: "Show in notch" (`showPlanInNotch`), "Show in compact island" (`showPlanInCompactIsland`), relay Install/Uninstall (`planRelayInstalled`), "Show Codex plan in the notch" (`showCodexPlanInNotch`). Linux: yes.

**Chat** (Notch) — "Your AI subscriptions" switches (`chatSubscriptions`); Claude API key + Model select with Refresh (`model`, default `claude-opus-5`); Chat providers keys (Google AI, OpenAI, OpenRouter); Local models (Ollama `ollamaUrl`, LM Studio `lmstudioUrl`, OpenAI-compatible `customUrl` + optional key) with Connect / Use in chat / Disconnect (`chatProvider`, `chatModels`). Linux: yes.

**OK Coucou** (listed under Notch, stored in Flow prefs) — "Listen for « OK Coucou »" (`voice`, false); model control; "Coucou answers out loud": System voice / ElevenLabs / Text only (`voiceOutput`, system); Voice Female / Male (`voiceGender`); ElevenLabs key. Linux: yes.

**Integrations** (Notch) — per service a switch, colour dot and key fields with Save + status dot: Stripe (secret key), GitHub (token), GitLab (instance URL, token), Gitea (instance URL, token), Vercel (token), n8n (instance URL, API key), Resend (API key), Notion (integration token), Cal.com (API key), Spotify (no field); then the WhatsApp block (7.4.10). Linux: yes.

**Android phone** (Notch) — see 8 (keys `phoneLink`, `phoneRelay`, `phoneRelayUrl`, `phoneDetails`, `phoneAnswers`, `phoneDiffs`, `phoneUsage`, `phoneRecap`, `phoneLaunch`, `phoneServices`, `phoneChat`, `phoneChatModels`; all owned by Rust, changed only through their own commands). Linux: yes.

**Shortcuts** (Notch) — see 10. Linux: yes.

**Mail › Overview / Rules / Banned words / VIP** — see 6.1. Windows group; reachable but backend-less on Linux.

**Projects** (`lab`, **Fork**) — one row per herdr workspace merged with saved projects: state dot, name, session count, editable folder and note; **Save**, **Mail**. Stored in `~/.config/coucou/lab-projects.json`. Linux: yes (needs `herdr`).

**herdr** (`herdr`, **Fork**) — see 11.6. **Mail** (`labMail`, **Fork**) — see 6.2.

Settings surfaces outside the window: the island's `settings` view (1.3), the wardrobe (`mochiOutfit`), the recap card's "Hide project names", the chat's model picker, the mute shortcut.

### 9.3 `settings.json` keys (`src-tauri/src/settings.rs`, 42 keys; file `~/.config/coucou/settings.json`)

| Key | Type | Default | Meaning | Where it is changed |
|---|---|---|---|---|
| `soundEnabled` | bool | true | Mochi's sounds | General; island; mute shortcut |
| `soundVolume` | number | 0.12 | volume 0–0.2 | General; island |
| `autoCloseInterval` | number | 15 | seconds before the open island folds | General; island (10/15/30) |
| `openOnHover` | bool | false | hover opens fully | General |
| `alertsFromAllPills` | bool | false | open for any pill's finish/error | General |
| `absenceInterval` | number | 180 | Mac's "hide after N s without movement" | **no control and no consumer in `windows/`** |
| `activeIntegrations` | string[] | resend, n8n, vercel, github | declared pills (max 4) | Active pills; Integrations; WhatsApp switch |
| `mainPill` | string | `integration_claude` | always-on workspace pill | Active pills |
| `screen` | string | `primary` | `primary`, `cursor`, `at:x,y…` | General |
| `autostart` | bool | false | start at login | General |
| `hooksInstalled` | bool | false | Claude Code hooks present (derived) | Agents install |
| `model` | string | `claude-opus-5` | Claude chat model | Chat; picker |
| `showPlanInNotch` | bool | false | Claude plan pill in the header | Agents › Plan usage |
| `showPlanInCompactIsland` | bool | false | plan % in the compact island | Agents › Plan usage |
| `planRelayInstalled` | bool | false | status-line relay present (derived) | relay install |
| `showCodexPlanInNotch` | bool | false | Codex plan pill | Agents › Plan usage |
| `chatProvider` | string | `anthropic` | active chat provider | picker; "Use in chat" |
| `chatModels` | map | {} | model per non-Anthropic provider | picker; Connect |
| `chatSubscriptions` | map | {} | per-provider "use my subscription" | Chat |
| `ollamaUrl`, `lmstudioUrl`, `customUrl` | string | "" | connected model servers | Chat › Local models |
| `shortcuts` | map id → {keys, enabled} | {} | changed global shortcuts only | Shortcuts |
| `mochiOutfit` | string | `auto` | outfit | wardrobe |
| `pillColors` | map | {} | user colour per pill | colour dots |
| `language` | string | "" | UI language ("" = system) | General |
| `desktopMochi` | {onDesktop, spot{x,y,space}} | off | Mochi on the desktop + his spot | drag / shortcut (Rust-owned) |
| `phoneLink`, `phoneChat`, `phoneDetails`, `phoneAnswers`, `phoneDiffs`, `phoneUsage`, `phoneRecap`, `phoneLaunch` | bool | false | phone link and its capabilities | Android phone (Rust-owned) |
| `phoneChatModels`, `phoneServices` | string[] | [] | models / service cards the phone may use | Android phone |
| `phoneRelay`, `phoneRelayUrl` | bool, string | false, "" | relay | hidden block |
| `showClock` | bool | false | clock in the compact island | General |
| `closedIsland` | string | `mochi` | closed-island content | General |
| `agyApprovalsEnabled` | bool | false | Antigravity approvals | Agents (Rust-owned) |

TS-only key: `character` (`"mochi" | "sprite"`, default `"sprite"`) is in `src/core/state.ts` but not in Rust, never persisted, has no control, and is forced to `"sprite"` (2.8.5).

File behaviour: pretty JSON, camelCase; missing file = defaults; a wrong-typed key falls back alone; a non-object file is set aside as `settings.json.corrupt-…`; atomic write; no file watcher (hand edits are read at launch only and overwritten by the next save). `src-tauri/src/config_file.rs` is not Coucou's own config: it is the careful writer for *other tools'* configs (3.2.2).

### 9.4 Other persisted state

| Where | Content |
|---|---|
| `~/.local/share/coucou/Flow/prefs.json` | `enabled, key, keyCombo, edge, hidePill, mic, keepDays, cleanup, defaultStyle, summaryEngine, openAtLaunch, voice, muteOthers, voiceOutput, voiceGender, oneTapHandsFree` |
| `~/.local/share/coucou/Flow/{history,stats,words,snippets,styles}.json`, `Flow/remote-desktop-token` | dictation history, statistics, dictionary, snippets, per-app styles, the Wayland paste permission token |
| `~/.local/share/coucou/Notes/<id>/note.json`, `Models/` | notes; speech models |
| `~/.local/share/coucou/recap.json` | recap history + `enabled`, `hideProjects`, `lastShownWeek` |
| `~/.local/share/coucou/{coucou.log, inbox/, bin/coucou-hook, statusline-previous.json, relay/, GOWA/}` | log (<1 MB), dropped files (7 days), relay binary, previous status line, CLI-relay working dir, WhatsApp gateway |
| `~/.config/coucou/update.json` | `consent, lastCheck, snoozedVersion, snoozedAt, askedAt` |
| `~/.config/coucou/whatsapp.json` | WhatsApp options |
| `~/.config/coucou/lab-projects.json` | lab projects (fork) |
| `~/.config/coucou/mail/` | Outlook triage settings and journals |
| `~/.config/coucou/sounds/` | custom sounds |
| webview `localStorage` | `coucou.kde-theme`, `coucou.lab.mailBase`, `coucou.companion`, `coucou.launch.projects`, `coucou.launch.folder`, `coucou.update.later`, `coucou.claudePlanUsage`, `coucou.whatsNew.lastVersion` |
| Secret Service, service `fr.louisraille.coucou` | UI-settable (18): `anthropic-api-key, openai-api-key, google-api-key, openrouter-api-key, openai-compatible-key, n8n-url, n8n-api-key, vercel-token, github-token, gitlab-url, gitlab-token, gitea-url, gitea-token, stripe-api-key, resend-api-key, notion-api-key, calcom-api-key, elevenlabs-api-key`. Rust-only (9): `phone-link-cert, phone-link-key, phone-link-token, phone-relay-room, phone-relay-key, phone-relay-access, whatsapp-url, whatsapp-api-key, whatsapp-webhook-secret` |
| `$XDG_RUNTIME_DIR` | `coucou.sock` (hook relay), `coucou-bridge.json` (bridge port + token) |

### 9.5 Mac settings with no counterpart in `windows/`

Pages: Mochi's room; Memory (Search, Graph, Patterns, Usage, Sources/settings); Mochis (Team, Results, Cloud). General: Demo box; Display (screen with the notch / main screen / follow the mouse; island position in a corner); "Mochi and your Mac" (vitals); "Close after" + "Hide after" pair; iPhone box; Botan box; "Restart Coucou" for language. Flow Settings: prompt mode and translation; dictation language and Apple recognition; Accessibility permission; Dock icon. Agents: terminal-sessions opt-in; Claude Desktop chats; Hermes approvals. Chat: DeepSeek/Qwen/Moonshot. Integrations: Crypto, Coucoudoro (work/rest lengths), Portfolio, Apple Music; WhatsApp Focus. Voice: listen and voice languages, speed, TTS test, history. Shortcuts: Screenshots group; "Attach the front window".

Windows/Linux-only settings: Android phone page, GitLab and Gitea, "Closed island shows", "Show clock in the island", "Show in compact island", OpenRouter and custom server, and this fork's lab pages.

---

## 10. Shortcuts

### 10.1 Global shortcuts (`src/core/shortcuts.ts`, `src-tauri/src/shortcuts.rs`, `portal.rs`)

| Action id | What it does | Default | On by default |
|---|---|---|---|
| `toggleIsland` | Opens the island (on a waiting card if there is one) and gives it the keyboard; pressed again, folds it (a waiting card is folded, not dropped) | `Ctrl+Alt+N` | **no** |
| `openChat` | Opens the chat from any app | `Ctrl+Alt+Space` | yes |
| `goToAlert` | Jumps to the waiting permission or question on its pill; with nothing waiting Mochi is annoyed (+ `error` sound) | `Ctrl+Alt+A` | yes |
| `jumpToTerminal` | "Open terminal" for the focused pill (or opens Claude Desktop), then folds the island | `Ctrl+Alt+T` | yes |
| `nextPill` / `prevPill` | Focuses the next / previous pill and opens the overview | `Ctrl+Alt+→` / `Ctrl+Alt+←` | yes |
| `muteToggle` | Mutes / unmutes (Mochi annoyed / happy) | `Ctrl+Alt+S` | yes |
| `desktopToggle` | Sends Mochi to the desktop or brings him home | `Ctrl+Alt+D` | yes |
| `wardrobeToggle` | Opens / closes the wardrobe from any state | `Ctrl+Alt+G` | yes |
| `attachFrontWindow` | Attach the front window to the chat | `Ctrl+Alt+F` | reserved: `ported: false`, never registered, not shown |
| `flowDictate` (Wayland only, separate portal session) | The dictation key | `Ctrl+Alt+V` | when Flow is on |

| # | Feature | What | Linux |
|---|---|---|---|
| 10.1.1 | Registration | X11: key grabs. Wayland: XDG GlobalShortcuts portal (KDE Plasma 6, GNOME 48+, Hyprland, COSMIC), app id `fr.louisraille.coucou`; the desktop may confirm or pick other keys and has the last word. | yes |
| 10.1.2 | Command-line fallback | `coucou --shortcut <id>` runs the action in the running instance (ids: `toggleIsland, openChat, goToAlert, jumpToTerminal, nextPill, prevPill, muteToggle, desktopToggle, wardrobeToggle`); Settings lists these commands to bind by hand. | yes |
| 10.1.3 | Shortcuts page | Per action: enable switch, name, status tag, keycap button (click, press keys; Esc cancels, Backspace/Delete clears; needs Ctrl, Alt or Super). Tags: "In use by another app", "Used twice", "Not a valid shortcut", "Types “x”", "Not available", "Not set by your desktop", "Desktop: {keys}". **Reset to defaults**. Coucou releases its own grabs while recording. Read-only list of in-island keys. | yes |
| 10.1.4 | AltGr safety | Defaults avoid `Ctrl+Alt` letters that type a character on French, German, Spanish, Italian, Portuguese, Brazilian layouts; the recorder refuses such combos. Mostly a Windows concern (on X11 AltGr is its own modifier). | n/a |
| 10.1.5 | Mac-only global shortcuts | Screenshot of the whole screen copied (⌘⇧2), screen capture of a zone for Claude (⌘⇧S / ⌃⌥X), new Claude Code session (⌃⌥N), paste last dictation again (⌃⌘V), attach front window (⌃⌥W), talk to Coucou, demo (⌃⌥⌘D). | **Mac-only** |

### 10.2 Keys inside the open island (`src/core/shortcuts.ts` `islandKeyAction`, `src/island/shortcuts.ts`)

Active only while the island has the keyboard (chat/launch view, a card's text field, or after a global shortcut opened it).

| Keys | Action |
|---|---|
| `Ctrl+→` / `Ctrl+←` | next / previous pill (not while typing in a field) |
| `Ctrl+1` … `Ctrl+9` | go to pill n |
| `Ctrl+↓` / `Ctrl+↑` | move the highlight through the card's list (the GitHub/GitLab/Gitea lists) |
| `Ctrl+O` | open the highlighted row |
| `Ctrl+E` | open the latest edit's diff, or close the open diff (overview only) |
| `Ctrl+Enter` / `Enter` | send the chat message |
| `Ctrl+K` | start a new chat (chat view; not while an answer is pending) |
| `Ctrl+,` | open the Coucou window (Settings) |
| `Ctrl+P` | keep the island open / let it fold again (not while a card waits) |
| `Esc` | close the diff, else the model picker, else fold a waiting card, else close the island |
| `Enter` / `Shift+Enter` / `Esc` in the WhatsApp reply | send / new line / back to the list |
| `Enter` in the launch view | start the session |
| `Ctrl` + wheel, `Ctrl` + `+` / `-` / `0` | blocked (no page zoom) |

Mouse gestures: hover closed island = peek; click compact = open; click Mochi = poke; rest on Mochi 1.9 s = hearts; right-click Mochi = wardrobe; drag Mochi out = desktop; drag a file in = drop zone; right-click a WhatsApp row = ignore.

---

## 11. Misc

### 11.1 Updates

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 11.1.1 | Consent question | ~30 s after launch the island asks once "Get new versions from the island?" (**Yes, tell me** / **No thanks**); asked again a day later at most if unanswered; never over a permission or question. | `src-tauri/src/update.rs`, `src/island/update.ts`, `src/views/update.ts` | yes |
| 11.1.2 | Check | Once allowed, at launch and every 6 h: unauthenticated `GET api.github.com/repos/Louis-CFM/coucou/releases`; keeps `linux-vX.Y.Z` releases. **Check now** in Settings checks once even with the switch off. | `update.rs` | yes |
| 11.1.3 | Announcement | The island opens once a day at most with Mochi surprised: "Coucou X is out", first line of its notes, "You have Y". Linux buttons: **Get it on GitHub** / **Later** (Windows: **Update now** / What's new / Later, with download, SHA-256 check and installer). | `views/update.ts` | **announce only** on Linux (opens the release page) |
| 11.1.4 | Blue Mochi | While a version waits and Mochi has nothing else to say, he turns blue with an up-arrow badge, a click opens on the update card first, and the tray icon turns blue; **Later** hides it for a day. | `whats-new/whats-new.ts`, `tray.rs` | yes |
| 11.1.5 | Tray item | "Update Coucou to X…" appears under Open while a version is out. | `tray.rs` | yes |
| 11.1.6 | Relevance to this fork | The check targets the upstream repository's releases. | — | note |

### 11.2 What's new

After Coucou updates itself, once per version, a few seconds after the greeting and only on a quiet island: step 1 "You're on Coucou X" with 1–4 items (icon, title, one line, in 14 languages, from `src/whats-new/whats-new.json`), **Next**, **All changes** (release page); step 2 "Your Coucou so far" (agent sessions, time with your agents, lines written, approvals from the island, words dictated, time saved by dictating, calls transcribed; all counted locally), the Botan founders line, **☕ Buy Mochi a coffee** (Stripe link), **OK**. A first install shows nothing. *Where:* `src/whats-new/{whats-new,controller,icons}.ts`, `src/views/whatsnew.ts`. *Linux:* yes.

### 11.3 Tray, autostart, single instance, command line

| # | Feature | What | Where | Linux |
|---|---|---|---|---|
| 11.3.1 | Tray icon and menu | Mochi icon (blue while an update waits), tooltip "Coucou". Menu: **Open Coucou**, [**Update Coucou to X…**], **Weekly recap**, —, **Wardrobe…**, **Settings…**, **Pause**, —, **Quit**. Labels follow the language live. | `src-tauri/src/tray.rs` | yes (libayatana-appindicator; on GNOME needs the AppIndicator extension; on Plasma it is a StatusNotifierItem) |
| 11.3.2 | Launch at startup | `autostart` toggle → XDG autostart entry with `--autostart` (the Coucou window then stays hidden). | `lib.rs`, `tauri-plugin-autostart` | yes |
| 11.3.3 | systemd user service (**Fork**) | `coucou.service`: `ExecStart=%h/.local/bin/coucou --bridge --autostart`, part of `graphical-session.target`; independent of the autostart toggle. | `linux/kde/coucou.service`, `linux/kde/install.sh` | yes |
| 11.3.4 | Single instance | Launching `coucou` again opens the Coucou window of the running instance (or runs `--shortcut` / `--open`). | `lib.rs` | yes |
| 11.3.5 | Arguments | `--autostart`, `--shortcut <id>`, `--open <page>`, `--bridge`. | `lib.rs`, `shortcuts.rs`, `bridge.rs` | yes |
| 11.3.6 | Environment variables | `COUCOU_X11`, `COUCOU_DOCK`, `COUCOU_LAYER_SHELL` (island window type), `COUCOU_ANTHROPIC_BASE_URL`, `COUCOU_RELAY_SETTINGS`, `COUCOU_HERDR_BIN`, `OLLAMA_HOST`, `CLAUDE_CONFIG_DIR`, `TERMINAL`, `SHELL`; build-time `VITE_SPRITE_BASE`. | various | yes |
| 11.3.7 | Log | `~/.local/share/coucou/coucou.log`: hook events, decisions, poller problems; no commands or secrets; kept under 1 MB. | `log.rs` | yes |

### 11.4 Languages

14 in `windows/`: English, 简体中文 (`zh-Hans`), हिन्दी (`hi`), Español (`es`), العربية (`ar`), Français (`fr`), বাংলা (`bn`), Português (Brasil) (`pt-BR`), Русский (`ru`), Bahasa Indonesia (`id`), Deutsch (`de`), Türkçe (`tr`), 한국어 (`ko`), 日本語 (`ja`). The Mac has 16 (adds Traditional Chinese and Thai). `windows/README.md` still says twelve.

- Picker: Settings → General → Language; "System" follows the system language when it is one of these, else English. Applied live to the island, the Coucou window and the tray, no restart.
- Arabic: card text right to left; layout, Mochi and pills keep their sides; commands and paths stay left to right.
- Strings are keyed by their English text. `src/i18n/strings.json` (1 219 entries) is generated by `node scripts/gen-strings.mjs` from the Mac's `NotchBuddy/Resources/Localizable.xcstrings`; `src/i18n/extra.json` (498 entries) is hand-written for what only Windows/Linux show and wins on conflict. Rust embeds both (tray, errors). A missing string shows in English. This fork's lab/herdr strings are mostly untranslated literals.
- Fonts: Hindi, Bengali, Chinese, Arabic need Noto fonts on Linux.

### 11.5 Features that exist only on the Mac (not in `windows/`)

| Feature | What it is | Evidence in `windows/` |
|---|---|---|
| Screenshots | ⌘⇧2 whole screen copied with a draggable thumbnail; ⌘⇧S / ⌃⌥X zone capture into the notch with Paste / Copy / Annotate / Ask Claude | none |
| Coucoudoro | work/rest timer pill and card (`integration_coucoudoro`), lengths in Settings | only orphan strings |
| Memory (0.7) | Coucou window section over `coucou-brain` (npm CLI in `brain/`: indexes Claude Code sessions and Claude conversations; hooks + MCP server for Claude Code): Search, Graph (galaxy), Patterns (→ skills, "Make it a Mochi"), Usage, Sources | none; `brain/` itself is Node and has a launchd plist |
| Mochis (0.7/0.8) | Small write-only agents on the user's Claude subscription: morning brief, mail-reply drafts, custom tasks, nine ready-made repository Mochis (Night Shift, CI Fixer, PR Reviewer, Deps & Security, Issue Triage, Ship Log, Release Prep, Memory Gardener, Prod Watch) working in git worktrees; results wait for a click; pages Team / Results / Cloud | only the nine outfits are drawn (2.4) |
| Coucou Cloud | Cloudflare Worker (`cloud/`) running Mochis on Claude Managed Agents while the Mac is off | none |
| Mochi's room | 2.5.12 | none |
| Demo mode | Settings → General → Demo: a scripted session with sample data | none (a search-index entry only) |
| Island in a corner; screen with the notch; follow the mouse | 1.1.16 | none |
| "Mochi feels your Mac"; sleepy after long hours | 2.2.13–14 | none |
| Portfolio, Crypto, Apple Music pills | 7.3 | none (Apple Music declared, never offered) |
| iPhone app, Live Activity, Botan device | 8.8–8.9 | none |
| App Store build, Homebrew cask, Developer-ID-verified self-update | distribution | n/a |

### 11.6 This fork's additions (herdr, lab, KDE)

| # | Feature | What the user sees / does | Where | Linux | Depends on |
|---|---|---|---|---|---|
| 11.6.1 | herdr as a session source | Every herdr pane hosting an agent becomes a pill (id = pane id, name = pane label, colour by agent kind, state from herdr: working / blocked → approval / done → finished / idle); a pane already shown by a hook pill is not duplicated; the pill goes when the pane goes. | `src/island/herdr-sync.ts`, `src-tauri/src/herdr.rs` | yes (Windows: unavailable) | `herdr` CLI (`pane list`, `agent list` every 5 s, 30 s while hidden; `workspace list` every 30 s); binary from `COUCOU_HERDR_BIN`, `HERDR_BIN_PATH`, PATH, `~/.local/bin` |
| 11.6.2 | Workspace groups | 1.4.5–1.4.6. | `island/workspace-groups.ts` | yes | herdr |
| 11.6.3 | herdr pane card (island) | Head "name · agent · state · workspace · pane id" (the kind label always reads "agent": the view reads `herdrKind`, the field is `agentKind`). Buttons, each showing its exact command on hover: **Focus** (`herdr agent focus`), **Answer** (only while blocked: shows the last 12 screen lines, key buttons Enter, Esc, y, n, 1, 2, 3, ↑, ↓ and a typed line), **Reply** (`herdr pane run`, one line ≤2 000 chars), **Close** (confirm "Really close?"), **New agent** (kind claude / agy / opencode / codex / gemini, a name, an idle pane). One explicit click per action. | `src/views/herdr.ts`, `src/island/herdr-actions.ts` | yes | herdr |
| 11.6.4 | herdr page (Coucou window) | Summary "N workspaces / N sessions / N waiting"; per workspace: number, label, "focused", count; per pane: dot, id, label, agent or "shell", cwd; **Open** (focus), ▾ (40-line screen), ↑, reply field + ↵; **Refresh**; auto-refresh every 5 s. | `src/hub/pages/herdr.ts` | yes | herdr |
| 11.6.5 | Open terminal → herdr pane | A hook session running inside herdr gets its pane selected (upstream feature, 0.6.0). | `herdr.rs` (`observe`, `focus`) | yes | herdr |
| 11.6.6 | Lab › Projects page | 9.2 "Projects". | `src-tauri/src/lab.rs`, `src/core/lab.ts`, `src/hub/pages/lab.ts` | yes | herdr; `lab-projects.json` |
| 11.6.7 | Lab › Mail page | 6.2.1. | `src/hub/pages/labmail.ts` | yes | Mission Control dashboard |
| 11.6.8 | FFBE sprite companion, Camp units, session chips | 2.6, 2.8. | `src/mochi/{sprite,units,companion,minibots}.ts` | yes | Mission Control |
| 11.6.9 | `fcc-claude` agent tag | Claude Code run with `CLAUDE_CONFIG_DIR` ending in `.claude-fcc` gets its own pill "Claude (fcc)" (fork origin **unsure**). | `hook/src/*`, `src/island/agents.ts` | yes | — |
| 11.6.10 | KDE theme bridge | The island, the Coucou window, the desktop Mochi and the pill take the desktop's colour scheme, accent, fonts and Kvantum metrics (as CSS variables `--kde-*`), and repaint within ~2 s of a theme change. On unless `localStorage["coucou.kde-theme"] === "0"`; no control in the UI; writes nothing to KDE. | `src-tauri/src/kde.rs`, `src/theme/kde.ts` | yes (KDE only) | reads `~/.config/kdeglobals`, the `.colors` scheme, Kvantum config, `kwinrc` |
| 11.6.11 | Local bridge | With `--bridge`, the real island page is served to another host on this machine: loopback HTTP `127.0.0.1:47811` (or a free port), a random token per start in `$XDG_RUNTIME_DIR/coucou-bridge.json` (0600), `Host`/`Origin` checks, an allow-list of commands, long-poll events. While a page is connected the app's own island window is hidden. | `src-tauri/src/bridge.rs`, `bridge.js`, `src/core/bridge.ts`, `src/island/widget.ts` | yes | — |
| 11.6.12 | What the bridge refuses | Not in the allow-list: writing secrets or hook configs, `agy_approvals_set_enabled`, `herdr_close`, `herdr_start`, `lab_projects_set`, `recap_save_png`, `update_install`, `quit_app`, every `whatsapp_*`, `mail_*`, phone and dictation command. Consequences inside the widget: herdr **Close** / **New agent** and recap **Save image** answer "refused"; the WhatsApp card stays idle; a file dropped for the chat is probably refused by `ingest_file` (only real drops on the Tauri window are recorded; **unsure**, not run). | `bridge.rs` (`ALLOWED`) | **UI-only** in the widget | — |
| 11.6.13 | Plasma panel widget "Coucou" | Plasma 6 applet `org.coucou.lab` (v0.2.0). Panel: the companion sprite acting out the most urgent state + a count; `NeedsAttention` when a herdr agent is blocked or a card waits; tooltip "N sessions · M waiting · K unread". Popup: the real island through the bridge (QtWebEngine), then native cards: **Sessions** (workspaces with project note, sessions with unit, agent and state; select one for its screen refreshed every 4 s, **Open in herdr**, answer keys ↑ ↓ Enter Esc y n when blocked, reply field), **Mail** (6.2.2), **Today** (Agenda, Cluster jobs, Deadlines, GitHub notifications via `gh api notifications`). Opens itself when a card starts waiting or a global shortcut summons it. Right-click: companion choice (Mog, Moogle, Mission Control's leader, party members), "Keep the popup open", "Coucou settings…". A "Start Coucou" placeholder starts the user service. Accepts file drops. | `linux/plasma/org.coucou.lab/` (`contents/ui/main.qml`, `IslandView.qml`, `Companion.qml`, `LeaderSprite.qml`, `Card.qml`, `MailTab.qml`, `MailGlance.qml`, `TodayTab.qml`, `contents/code/lab.js`, `contents/config/main.xml`), `linux/plasma/install-widget.sh` | yes (Plasma 6) | QtWebEngine; the bridge; `herdr`; Mission Control at `127.0.0.1:8811` or a tailnet host; `gh` |
| 11.6.14 | Desktop file for the portal | `fr.louisraille.coucou.desktop` (`Exec=coucou --open general`) so the GlobalShortcuts portal can register the app by its id. | `linux/kde/fr.louisraille.coucou.desktop` | yes | — |
| 11.6.15 | KDE build/install scripts | `build.sh` (release build with the system toolchain, no bundle), `install.sh` (desktop file, icons, user service, widget). | `linux/kde/` | yes | — |

### 11.7 Packaging and platform notes (upstream)

AppImage, .deb, .rpm (`npm run pack`), Arch PKGBUILD (`linux/arch/`), Nix flake (`flake.nix`, `linux/nix/package.nix`). Build needs WebKitGTK 4.1, gtk-layer-shell, ayatana-appindicator, GStreamer plugins. Privacy rules that are user-visible promises: no telemetry, no account; network only to configured services (and GitHub releases after consent); nothing fetched while paused or while a pill is off; never send an email or approve a permission without an explicit click; never block the agent; never overwrite another tool's config without backup, diff and confirmation; 0 % CPU when hidden.

---

## 12. Cross-cutting lists

### 12.1 Feature counts by area (rows in this catalog)

| Area | Entries | of which Mac-only | of which UI-only / stub / partial on Linux |
|---|---|---|---|
| 1 Island | 69 (17 window/modes, 9 header, 22 views, 9 pills, 6 ticker/diff/plan, 6 file drop) | 4 | 7 (3 placeholder views, error buttons, API badge, cursor display, Y/N hints) |
| 2 Character | 60 (11 states, 7 emotes, 16 reactions, greeting, wardrobe with 22 outfit choices, 12 desktop, 4 minis/markers, sounds with 29 names, 7 FFBE) | 6 | 4 (eye tracking, desktop eyes, `character` setting, outfits hidden by the sprite) |
| 3 Agent sessions | 66 (15 agents, 8 hooks/relay, 5 session, 14 approvals, 4 alerts, 7 launch/open, 6 plan usage, 7 recap) | 8 | 3 partial (open terminal, drop into session, recap copy) |
| 4 Chat | 19 | 1 (a group of six) | 1 Windows-only, 1 absent everywhere (stop/regenerate/copy) |
| 5 Flow / Notetaker / OK Coucou | 37 (20 + 8 + 9) | 5 | 6, plus 1 Windows-only (hush) |
| 6 Mail | 11 (9 Outlook, 2 lab) | 2 | 4 UI-only, 5 Windows-only |
| 7 Pills and integrations | 32 pills, 16 services, 12 WhatsApp, 5 mechanics | 5 pills/services | 0 |
| 8 Phone link | 10 | 2 | 1 hidden (relay) |
| 9 Settings | 22 pages, 42 `settings.json` keys, 16 Flow prefs, 27 key-store entries | 3 page groups + about 25 settings | 4 (search, cursor display, Wayland styles, Outlook pages) |
| 10 Shortcuts | 9 working global actions (+1 reserved, +1 Flow portal shortcut), 13 in-island key rows | 7 | 1 reserved |
| 11 Misc | 6 updates, what's-new, 7 tray/CLI/env, languages (14), 12 Mac-only features, 15 fork additions | 12 | 1 (bridge refusals in the widget) |

Roughly 430 catalogued entries in total.

### 12.2 Present in the Linux UI but with no (or a degraded) backend

1. **Approval hints "Y" / "N"**: shown on Allow/Deny, no key handler.
2. **Error view buttons**: **Retry** only leaves the view; **Open in n8n** opens nothing and is shown for agent sessions too.
3. **Island views `mail`, `searching`, `result`**: placeholders.
4. **In-island settings "API" badge**: always red.
5. **"Display under the cursor"** screen option: resolves to the primary display.
6. **`absenceInterval`**: stored, no control, no behaviour. **`character`**: declared, never persisted, forced to `sprite`.
7. **Outfits / wardrobe**: selectable and saved, but not drawn while the FFBE sprite is loaded (i.e. normally).
8. **Outlook mail pages** (Overview, Rules, Banned words, VIP): reachable via search or `--open`, nothing consumes them; a mail-plan card would render and fail.
9. **Settings search**: raw untranslated keys and entries for Mac-only settings.
10. **Flow on Wayland**: Esc-to-cancel row shown but never fires; per-app styles, app tags and "Where you dictate" never fill; terminals get `Ctrl+V` instead of `Ctrl+Shift+V`; key picker replaced by a fixed label.
11. **Hush** ("Mute the computer while you speak"): no-op on Linux (toggle hidden).
12. **Notes export**: no Save-As chooser on Linux.
13. **Update card**: no in-app install on Linux.
14. **Phone relay block**: hidden without `COUCOU_RELAY_SETTINGS=1`.
15. **Inside the Plasma widget's island** (bridge allow-list): herdr Close / New agent, recap Save image, WhatsApp, chat file drop.
16. **herdr pane card**: kind label always "agent".
17. **`fcc-claude` questions**: shown as a plain Allow/Deny card.
18. **Recap "Copy"**: depends on WebKitGTK image clipboard support.
19. **System voice for OK Coucou**: silent unless the webview has voices or `spd-say` / `espeak-ng` is installed.
20. **Eyes follow the cursor**: only while the pointer is over the island / over the desktop Mochi.
21. **Desktop Mochi on GNOME/Wayland**: unavailable.
22. **Windows-worded texts shown on Linux**: "coucou-hook.exe is not in place yet…", "If Windows asks about the firewall…", "the Windows key", "Win" for Super.
23. **Sounds never played**: `gulp, proud, wink, yawn, attach, think, search, sleep`; emote `yawn` never triggered; `searching` state apparently never set.

### 12.3 Unsure (stated rather than guessed)

- Whether Claude Desktop sessions really get island cards on Linux (code says yes, README says "asked in the Claude app").
- Whether anything sets the `searching` state.
- Behaviour of key-based integrations and the phone link when no Secret Service is running (expected: silently idle / refuses to start; not tested).
- Whether a file dropped on the Plasma widget reaches the chat.
- Exact file name of the autostart entry written by the plugin.
- Which items of `docs/VOICE.md` (a plan) shipped on the Mac.
- Whether `agent_fcc-claude` is a fork addition or upstream.
- Nothing in this catalog was run; every "Linux: yes" is a reading of the code, not a test on this machine.

### 12.4 Sources and provenance

- Read directly for this catalog: `README.md`, `CHANGELOG.md`, `windows/README.md`, `CLAUDE.md`, `docs/SPEC.md` (most), `docs/AGENTS.md`; `src/core/{state,layout,closed,shortcuts,pills,update}.ts`, `src/island/{island,fsm,shortcuts,update,widget}.ts`, `src/views/{views,upload,update}.ts`, `src/main.ts`, `src/whats-new/*`, `src-tauri/src/tray.rs`, parts of `lib.rs`, `settings.rs`, `bridge.rs`, `platform/linux.rs`.
- Sections 2, 3, 4–5 and 8, 6–7, 9 were compiled from five parallel read-only passes over the files named in each section (tool-reported, cross-checked against the files above where they overlap; three of those passes in turn delegated the Flow, phone-link, mail and WhatsApp files).
- Not read line by line: the per-outfit drawing bodies in `src/mochi/outfits.ts`, `phone_link/tests.rs`, most of the Windows-only modules, the QML files of the Plasma widget (outlined), `linux/nix/package.nix`, and the Mac Swift sources (grepped only).

