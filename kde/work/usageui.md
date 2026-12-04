# Work package: usageui (plan usage on screen, and a second source)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

`Usage1.Snapshot` exists (`kde/dbus/CONTRACT.md` "Added in 1.6: plan usage",
`kde/work/usage.REPORT.md`) but on this machine it returns no plan: the
status-line relay that feeds Claude's numbers is not installed in the user's
own status line, and it must stay that way (do not touch their status line).

1. **A second source, daemon side.** The daemon already reads each session's
   screen and parses the user's status lines (`kde/daemon/src/screen.rs`
   `read_status`: `provider`, `quotaPct`, `quotaLabel` such as `7d`,
   `contextPct`). In `kde/daemon/src/usage/` add
   `note_screen(provider: &str, label: &str, used_pct: f64)`: a reading for the
   Claude plan (source `"screen"`) when the provider is Anthropic's own
   (`"Anthropic"`; not a gateway such as "FCC …", whose quota is not the
   plan's), with the window label from the status line (`5h`, `7d`), `asOf`
   now, no `resetsAt` (unknown: leave the field out), stale after 15 minutes
   without a new reading. The status-line relay source stays preferred when it
   has numbers. Unit tests. The call site is in files you do not own
   (`kde/daemon/src/herdr/iface.rs`, in `transcript` after the screen is parsed
   and in `sweep`): give the exact diff in your report.
2. **The gauge, widget side.** `ui/Daemon.qml` has `usagePlans` and
   `loadUsage()`. Build `contents/ui/UsageGauge.qml`: for each plan a compact
   gauge (label, one thin bar per window, the percentage, "resets in 3 h" when
   known; amber from 75 %, red from 90 %, dimmed with "as of 20 min ago" when
   stale), in the visual language of the session page's status chips
   (`SessionDetail.qml`, "What its status lines say"). It takes `plans` as a
   property and draws nothing when the list is empty. Pure helpers in
   `contents/code/usage.js` with `kde/widget/tests/usage.test.mjs`. Where it is
   shown (Home's tools row) and the `Changed` signal's wiring are in files you
   do not own: give exact diffs for `HomePage.qml`, `main.qml`, `Daemon.qml`,
   `Watcher.qml` in your report.

## You own

`kde/daemon/src/usage/**`, `contents/ui/UsageGauge.qml`,
`contents/code/usage.js`, `kde/widget/tests/usage.test.mjs`. Run the daemon
suite as README rule 4 says and `node --test kde/widget/tests/*.test.mjs`;
lint the QML. State the counts.

## Report

`kde/work/usageui.REPORT.md`, as README rule 9 says.
