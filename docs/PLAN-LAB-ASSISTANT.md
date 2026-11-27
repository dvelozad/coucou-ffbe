# Coucou as a lab assistant

Status: started 2026-11-27. Companion to `PLAN-KDE-THEME.md` (how it should
look) and `MIGRATION-NRODIA.md` (where it runs).

The ask: Coucou should be a scientist's assistant, not a mascot parade. Work is
organised by **project** — the research folders and the agent sessions working
in them — and the mailbox that already feeds Mission Control is readable from
inside the app. No panel of animated characters.

## How the user works (measured from herdr, 2026-11-27)

| Workspace | Label | Panes |
|---|---|---|
| `w2` | FFBE-COUCOU | shell, `MANAGER` (claude), `CODEX-IMAGE` (codex, `~/sprite-forge`) |
| `w3` | PhD | claude |
| `w4` | COUCOU | claude |

So the projects are the herdr workspaces, and the sessions inside them are the
panes. A project is therefore already a first-class thing in herdr; Coucou only
has to stop flattening it into a row of pills.

## What was wrong

- **The swarm.** `createMiniBot()` builds a canvas plus a `BotEngine` — a
  character — for every task. It ran once per task on the island strip (13 px)
  and again per pill in the expanded list (24 px). Six sessions meant six
  animated characters.
- **No project axis.** `reconcile()` already carries `workspace` and
  `workspaceLabel`, and the strip labels a run of pills with it, but the pills
  themselves are a flat list ordered by recency.
- **Mail was Windows-only.** `src/core/mail.ts` is a wrapper over classic
  Outlook COM (`src-tauri/src/mail/`), and `MAIL_PAGES` in the hub are gated to
  `platform === "windows"`. On Linux the Mail pill is inert.

## What is in place now (2026-11-27)

- `createSessionChip()` (`src/mochi/minibots.ts`) — a coloured dot with a state
  ring, no canvas, no engine. Used by the island strip and the session list.
  The single character stays: the island's own, which is the FFBE leader.
  Spotify's dancing mini stays: it is one, and it is the point of that pill.
- `labMail` hub page (`src/hub/pages/labmail.ts`) — reads
  `GET /api/mail?limit=N` from the dashboard, trying `127.0.0.1:8811` then
  BigMSI over the tailnet, remembering whichever answers. Rows: unread dot,
  sender, subject, account, time; an Unread filter and Refresh. Read-only,
  because the dashboard exposes a browse endpoint and no actions — no button is
  drawn that could not work.
- `LAB_PAGES` in the hub sidebar for every platform that is not Windows.
- **The project register** (`src-tauri/src/lab.rs`, `src/core/lab.ts`,
  `src/hub/pages/lab.ts`) — herdr's workspaces merged with a saved JSON
  (`~/.config/coucou/lab-projects.json`) holding each project's folder and note.
  The hub's **Projects** page lists them sorted by "waiting on you, then busiest",
  with live session counts from herdr. Verified against the real session:
  FFBE-COUCOU 2 sessions, COUCOU 1, PhD 1.

- **A Plasma widget** (`linux/plasma/org.coucou.lab`) — the same information in
  a KDE panel instead of a floating window: a dot and a count in the panel, and
  a popup with herdr's workspaces, their agents and unread mail. Installed with
  `kpackagetool6`; test it with `plasmawindowed org.coucou.lab`.
- **A herdr page in the hub** (`src/hub/pages/herdr.ts`) — workspaces, panes,
  agent and state, with Focus, the pane's screen text and a reply box, every
  action behind a click and showing its command.

## Next, in order

1. **Projects as the organising unit in the island.** A project = a herdr workspace (label +
   the folder its panes run in). The island's expanded list groups by project
   with a sticky header: project name, session count, worst state (anything
   waiting on the user floats up). Selecting a project filters the list.
2. **Folders the user actually cares about** in the register: today it holds a
   project's folder and note; next it should import `~/Dropbox/Research/NN_Topic`
   and the git repos under them, so a project can be created without waiting for
   a herdr workspace to exist.
3. **Mail, second pass.** Unread count on the island (a badge, not a character),
   the newest three in the card, and actions only if the dashboard grows them
   (`/api/mail/act` does not exist yet: `collect.py` on BigMSI can do it through
   mail-hub, so this is a backend addition first).
4. **KDE integration of the above**: the same tokens (`--kde-*`) in the mail
   rows and the project headers; no new colours.
5. **Tray and hotkey**: one keystroke opens the lab panel; `Esc` returns to the
   island.

## Rules that stay

- One character in the app: the leader. Everything else is a dot, a label or a
  number.
- Nothing runs that cannot work on this platform: no Outlook buttons on Linux,
  no mail action the dashboard cannot perform.
- No new user-facing strings without all 14 languages.
- Pill ids stay stable; the hub's page ids are internal.
