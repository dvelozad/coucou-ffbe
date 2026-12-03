# Spike 4 report: the approval path, next to another tool's permission hook

Run by the coordinating session on 2026-12-03. Verdict: **pass.**

## Setup

- `coucou-hook` (the upstream relay, built 30 Nov) as Claude Code's
  `PermissionRequest` hook, given to a throwaway session only, with
  `claude --model haiku --permission-mode default --settings settings.json`
  (the user's own settings untouched).
- The user's settings already carry a third-party `PermissionRequest` hook
  (Orca). Outside its own app it prints `{}` and exits, so it never decides.
  Both hooks ran on every request.
- No Coucou app: `fakeapp.py` played the app's side of
  `$XDG_RUNTIME_DIR/coucou.sock`, answering one word per request after 0.4 s.
- The agent ran in a scratch herdr pane; the commands only wrote a marker file
  into a scratch folder.

## Results

| Case | Seen | Pass |
|---|---|---|
| App answers `deny` | Claude Code: "Error: Denied from Coucou · Denied by PermissionRequest hook"; marker not written | yes |
| App answers `allow` | Command ran; marker written | yes |
| No app listening (stale socket file) | Relay exits in **2 ms** printing nothing; Claude Code shows its own prompt; Esc cancels; marker not written | yes |
| Two permission hooks | Orca's `{}` is "no opinion"; Coucou's decision applies | yes |

## Findings that change the design

1. **The protocol for a decision is one word on the socket** (`allow`, `deny`,
   or JSON for an answered question); the relay converts it into the agent's
   own format. The daemon can keep `coucou-hook` unchanged.
2. **The relay already sends the herdr pane id** (`herdr_pane: w4:pB` in the
   payload). Matching a request to its pane needs no guessing.
3. **Claude Code shows its own terminal prompt while the hook waits**, and herdr
   marks the pane `blocked` during that time. Whoever answers first wins: the
   panel card, or the user in the terminal. The daemon must therefore treat
   "relay connection closed" as "answered elsewhere" (upstream already does)
   and clear the card on every surface at once.
4. Commands on the user's allow list (here `echo`) never reach the hook. Tests
   must use a command that needs permission.
5. Not tested here: questions (`AskUserQuestion`), Codex, OpenCode, Antigravity.
   They go through the same relay; each gets the same three cases in Phase 1.
