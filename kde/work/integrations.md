# Work package: integrations (GitHub and the phone, read-only first)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

Upstream shows "pills" for services (docs/kde/FEATURES.md 7.1–7.3, 8; code
`windows/src-tauri/src/github.rs`, `integrations.rs`, `phone_link/`). On this
desktop the natural pieces are the GitHub CLI (`gh`, logged in) and KDE
Connect (`kdeconnect-cli`; no phone paired right now).

1. **Daemon** `kde/daemon/src/integrations/`, interface
   `org.coucou.Integrations1` (contract 2.0, additive):
   - `Snapshot() -> s`: `{ "github": { "available": true, "login": "…",
     "reviewRequests": [ { "repo", "number", "title", "author", "url",
     "updatedAt" } ], "myPullRequests": [ { "repo", "number", "title",
     "checks": "passing|failing|pending|none", "reviewDecision", "url",
     "updatedAt" } ], "notifications": 3, "asOf": "…" }, "phone": {
     "available": true, "devices": [ { "id", "name", "reachable", "paired",
     "battery": 80 } ] } }`. A section whose tool is missing or not logged
     in says so (`available: false, "why": "…"`), never an invented number.
   - GitHub through `gh` only (`gh api`, `gh search prs`, `gh pr status
     --json …`; read their `--help`), read-only, at most every 5 minutes and
     only while a UI asked within 10 minutes, 20 s limit per command, results
     capped (30 items). Everything from GitHub is untrusted plain text: strip
     control characters, cap strings. `url` only if it starts with
     `https://github.com/`.
   - Phone through `kdeconnect-cli` (`-l`, `--id-name-only`, battery via its
     D-Bus `org.kde.kdeconnect` interface if the CLI lacks it). Plus
     `Ping(device s) -> b` (caller-checked): sends a KDE Connect ping, the one
     write this package does, so the user can find a pending approval on the
     phone. Approval notifications already reach the phone through KDE
     Connect's own notification sync; say in the report how to check that.
   - `Changed(json s)`; `OpenUrl(url s) -> b` (caller-checked; only
     `https://github.com/` URLs; `xdg-open`, detached, no shell).
   - Tests with fake `gh` and `kdeconnect-cli` scripts on PATH in a throwaway
     home: shapes, caps, not logged in, missing tools, URL checks, the poll
     gate.
2. **Widget** `contents/ui/IntegrationsPage.qml` (popup's language; read
   `LabPage.qml`, it is the closest): GitHub (review requests first, then my
   PRs with a check-state dot; a click opens the URL through `OpenUrl`), Phone
   (devices, battery, Ping). Calls through a new `IntegrationsBus.qml` the page
   instantiates (no change to `Daemon.qml`). `wantedHeight`. A header mark
   `"links"` (a chain link) added to `NavButton.qml`; the `main.qml` lines are
   not yours: exact diff in the report. Pure helpers in
   `contents/code/integrations.js` with `kde/widget/tests/integrations.test.mjs`.

## You own

`kde/daemon/src/integrations/**`, new `kde/dbus/org.coucou.Integrations1.xml`,
a new section "Added in 2.0: integrations" appended to `kde/dbus/CONTRACT.md`,
`contents/ui/IntegrationsPage.qml`, `contents/ui/IntegrationsBus.qml`,
`contents/code/integrations.js`, `kde/widget/tests/integrations.test.mjs`, the
one new mark in `NavButton.qml`. `main.rs`: exact diff in the report.

## Report

`kde/work/integrations.REPORT.md`, as README rule 9 says.
