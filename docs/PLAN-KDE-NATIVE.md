# Coucou for KDE, herdr and Mission Control: the full plan

Status: **superseded 2026-12-03 by `docs/kde/DESIGN.md`** (native rebuild). Phases 0 and half of 1 below were carried out and stay in the `kde` branch. Follows `PLAN-KDE-THEME.md`,
`PLAN-LAB-ASSISTANT.md` and `PLAN-FFBE-HERDR.md`, and replaces their open ends.

## The goal

The original Coucou, whole, living in the KDE panel and looking like part of
the desktop, with three additions on top: herdr sessions, Mission Control
(mail, agenda, cluster jobs, deadlines) and the Camp's units as its characters.
One panel widget. Upstream releases keep merging in without a fight.

## Where we are (measured 2026-11-30)

| Area | State |
|---|---|
| Upstream | 0.6.0 merged on `merge-upstream-0.6.0`, no conflicts; only 7 files are changed on both sides. Local only, later work uncommitted. |
| Widget | One widget, `org.coucou.lab`: the real island with its own header, and native cards under it (sessions, mail, today). Seen working on the panel. |
| Bridge | `coucou --bridge` serves the island to the widget. 63 of the app's 198 commands pass; the island itself uses 79, of which 41 are still refused. |
| Agents | **No hooks are installed** for Claude Code, fcc-claude or Codex, so real sessions raise no cards yet. Cards were only tested with hand-made requests. |
| Desktop | Coucou is started by hand (`systemd-run`). It has no desktop file, so KDE's portal refuses its global shortcuts and the dictation key. |
| herdr | Two separate paths: the widget shells out to the `herdr` CLI, the app has its own `herdr.rs`. Mission Control has a third (`/api/herdr/*`). Only this machine's sessions show. |
| Mission Control | Read-only in the widget: mail, profile highlights, state, party. The dashboard address is written into the widget's code. |
| Cost | Widget about 290 MB; the app about 1.65 GB and 30 % of a core in the background (cause not established). |
| Not verified by the user | typing in chat, sounds, new session, file drop, the right-click menu. |

Open safety item: on two test cards a real mouse click on **Allow** was logged
from the panel widget within seconds of the card opening, and nobody has yet
said they made it. Phase 2 does not start until that is explained.

## The design decision

Three ways to get "vanilla Coucou, KDE-native":

| | A. Rewrite the island in QML | B. Web island in the widget, everything through the bridge | C. Web island for what is Coucou's, native KDE for the seams and the additions |
|---|---|---|---|
| Vanilla fidelity | Lost: 35 k lines of UI to redo, and again at every release | Exact | Exact |
| Upstream merges | Impossible in practice | Small diff | Small diff |
| Native feel | Best | Themed web content only | Themed island; native cards, notifications, shortcuts, settings entry, autostart |
| Cost | Very large | Small | Medium |

**Recommendation: C**, which is the direction already taken. Rule of thumb for
every later choice: *if upstream draws it, we theme it and never redraw it; if
the desktop has a service for it, we use the desktop's; if it is ours, it is
native QML.* A is rejected because it trades the thing wanted (the original
Coucou) for the look.

## Phases

Each phase ends at a gate. A phase that fails its gate stops and is reported,
it is not worked around.

### Phase 0. Land what exists (small)

- Explain the logged Allow clicks (the click log added today names the page,
  pointer type and position of each one).
- Commit the single-widget work; push `merge-upstream-0.6.0`.
- Branch layout from here on: `main` mirrors upstream untouched; `kde` is the
  one integration branch (today's merge branch, renamed); feature branches come
  off `kde`. The older `ffbe-herdr` and `kde-real-island` are kept as history.
- Write `docs/UPSTREAM-MERGE.md`: fetch, merge into `kde`, the seven shared
  files to read by hand, the test commands, the one test that fails upstream
  too, rebuild, and the rollback (the saved binaries).

Gate: `kde` pushed, clean tree, the user has clicked through the widget once.

### Phase 1. A proper desktop citizen (small to medium)

- `coucou.service` as a systemd user unit (`--bridge --autostart`), enabled at
  login, restarted on failure. The widget starts and stops the unit instead of
  calling `systemd-run`.
- A desktop file named for the app id (`fr.louisraille.coucou`), so the portal
  registers the app: global shortcuts and the dictation key then go through
  KDE's own shortcut settings. Verify each of the app's shortcut actions.
- The widget's own settings page (right-click, Configure): companion, popup
  size, dashboard addresses, which cards show. This replaces the long
  right-click list and the address written in code.
- Card arrivals as KDE notifications with one action, **Open**. Never Allow or
  Deny from a notification.
- Find what the 1.65 GB and 30 % are (first suspect: the speech model loaded at
  start). Target: nothing loaded that is switched off; near 0 % with the popup
  closed, as upstream's own rule asks.

Gate: reboot, log in, do nothing: the widget is connected, shortcuts work,
idle cost is measured and written down.

### Phase 2. Approvals that can be trusted (medium, safety first)

- One card, one answer: when any page answers, the app tells every page, and
  the others close theirs. Today a second page keeps a dead card.
- A card that opens the popup takes no click for its first moments (exists)
  and never under a pointer that was already pressed.
- Install hooks through the app's own flow (dated backup, merge, diff shown,
  confirm) for: Claude Code, fcc-claude (`CLAUDE_CONFIG_DIR`), Codex, OpenCode,
  Antigravity.
- Test each with a throwaway agent in a scratch herdr pane: card shows the real
  command, Deny denies, Allow allows, closing the widget hands the question
  back to the terminal within a second.
- The card names its herdr pane and offers "Open in herdr".

Gate: the five agents pass the same four checks. Stop condition: any approval
that cannot be traced to a click.

### Phase 3. Every vanilla feature, decided one by one (medium)

The 41 refused commands fall into groups. Proposal for each:

| Feature | Proposal |
|---|---|
| Wardrobe, recap, what's new, new session, drop, island settings | Carry (done today; the user still has to try them) |
| Update card | Keep the notice, never the installer: it would replace this build. Its button opens `UPSTREAM-MERGE.md` instead. |
| Settings window (22 pages) | Stays the app's own window, themed, opened from the gear. Not rebuilt in the widget. |
| Keyboard and focus in the popup | Carry: typing views take the keyboard; Escape folds a card, then closes |
| Dictation (Flow), notetaker, "OK Coucou" | Carry once Phase 1's portal work makes the key reachable; they live in the app, not the widget |
| Desktop Mochi (leaves the island) | Carry: its own always-on-top window on Wayland, wearing the companion sprite |
| Phone link, Botan, WhatsApp | Later, after Phase 6; off and out of the bridge until then |
| Mochi's outfits | Do not apply to a Camp sprite. Proposed: the wardrobe view becomes the unit picker (Moogles, then the party), same card, same place |

Gate: a checklist of the 21 island views and 22 window pages, each marked
works / replaced by / dropped on purpose, checked on screen.

### Phase 4. The KDE look, finished (medium)

- Every island view on the colour scheme's roles, not just cards and buttons:
  inputs, switches, sliders, pills, chips, scrollbars, focus rings, selection.
- Fonts and sizes from the desktop; island text the same size as the native
  cards at any popup size.
- Light and dark, and an accent change, applied live.
- Check against the user's actual setup (WhiteSur-dark, Kvantum, blur) and one
  plain Breeze light session, at both screen sizes in use.
- Contrast checked on the amber card and on dimmed text.

Gate: side-by-side screenshots of each view in the two themes; no hard-coded
colour left in what the widget shows.

### Phase 5. herdr, one path and every machine (medium)

- One source: the app's `herdr.rs` through the bridge. The widget's native
  sessions card stops shelling out, which also removes the PATH workaround.
- Machines: this one plus those herdr knows (two more today), grouped
  machine, workspace, session. Remote ones are slower, so they refresh on their
  own timer and never hold up the local list.
- Per session: screen tail, reply, answer keys, focus; start an agent in a pane,
  split, rename; close only behind a confirmation.
- Session and hook joined: a session waiting on a card shows it in its row, and
  the island's pill and the row are the same thing with the same unit.
- Stable units: a session keeps its Camp unit across restarts.

Gate: with sessions on two machines, every action works from the widget and a
dead remote machine costs nothing but its own group.

### Phase 6. Mission Control, both ways (medium)

- Reads, as now: mail, highlights, agenda, jobs, deadlines, party.
- Writes, each from an explicit click: mark a message read; capture a note or
  a dropped file; add or finish a deadline; hold or cancel a job behind a
  confirmation; open a job's log.
- "Ask" in the island's chat can be sent to Mission Control's assistant as one
  more provider in the model picker.
- Addresses from the widget's settings, tried in order; a clear line when none
  answers. Credentials stay on the dashboard; its CORS list stays fixed;
  everything from mail and calendar is shown as plain text.
- Optional, later: the dashboard shows Coucou's state (who is waiting).

Gate: each write verified in the dashboard itself; nothing written without a
click; widget usable with the dashboard down.

### Phase 7. Hardening and upkeep (small, then ongoing)

- The bridge can now start sessions and read dropped files. Its token is
  readable by any program running as the user. Options to weigh: a confirmation
  in the app for the first launch from a new page, an allowlist of project
  folders, or a short-lived token handed to the widget at start. Pick one.
- A test that fails when the island calls a command the bridge neither allows
  nor refuses on purpose, so a new upstream feature cannot go silently missing.
- An install script that sets up everything in Phase 1 on a clean machine.
- One upstream merge done by the written procedure, timed.

Gate: the next upstream release is merged by following the document alone.

## Order and dependencies

0 → 1 → 2 are strictly in order. 3 and 4 can run side by side after 1. 5 and 6
are independent of each other and need 2. 7 closes. Phases 3 to 6 are the right
size to hand to other agents in separate herdr panes, one phase each, with this
document as the brief and its gate as the acceptance test.

## What would change the plan

- The Allow clicks turn out to come from the widget itself: Phase 2 becomes the
  first job and the popup stops opening on its own until fixed.
- The web view cannot take reliable keyboard focus or file drops inside a
  Plasma popup: the island moves to its own themed window, and the widget keeps
  the native cards and a button to it.
- Upstream reshapes the island so that merges start conflicting widely: stop
  and reconsider how much of the island we theme from outside.

## Decisions (2026-11-30)

1. Design C and the phase order: **approved**.
2. The wardrobe view becomes the unit picker: **yes**.
3. Phone link, Botan and WhatsApp: **carry later**, after Phase 6.
4. Desktop Mochi: **wanted**; added to Phase 3, with its own always-on-top
   window on Wayland (layer-shell or a KWin rule).
5. Remote herdr machines in the widget: **yes**.
6. The logged Allow clicks: the user thinks they were theirs. The click log
   stays on, and Phase 2's checks look at it again.
