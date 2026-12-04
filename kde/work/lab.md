# Work package: lab (Mission Control in the daemon: mail, calendar, jobs, goals)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

The user runs a personal dashboard, "Mission Control", whose pages this fork
used to show in Coucou's own window (docs/kde/FEATURES.md sections 6.2 and
11.6; the old client is `windows/src-tauri/src/lab.rs` and `windows/src/lab/`).
Give the native daemon a read-only interface to it, `org.coucou.Lab1`, so the
widget can show the same things.

1. Find out what the dashboard serves. Its address is in the daemon's settings
   (`missionControl`, a list of base URLs; see `kde/daemon/src/companion/` for
   how settings are read; on this machine the first is a loopback address).
   Read `windows/src-tauri/src/lab.rs` for the endpoints the old client used
   and their shapes, and check them read-only with `curl` against the local
   address only (GET, no credentials added by you, nothing written). Do not
   read the dashboard's own source tree or data files; treat it as a service.
2. Build `kde/daemon/src/lab/`: `Lab1.Snapshot() -> s` with
   `{ "reachable": true, "asOf": "…", "mail": { "unread": 3, "items": [ {
   "from", "subject", "at", "id" } ] }, "calendar": { "items": [ { "title",
   "start", "end", "where" } ] }, "jobs": { "items": [ { "cluster", "name",
   "state", "id", "since" } ] }, "goals": { "items": [ { "title", "done",
   "total" } ] } }`. A section the dashboard does not serve is absent, never
   invented. `Lab1.Changed(json s)` at most every 60 s, polled every 60 s
   only while some UI asked within the last 5 minutes (so an idle desktop
   makes no requests). Everything from the dashboard is **untrusted plain
   text**: strip control characters, cap every string (200 chars; 40 items per
   section), never interpret markup. Only GET, only to the configured
   addresses, 5 s timeout, no redirects to other hosts.
3. Tests with a tiny local HTTP server on a loopback port serving synthetic
   JSON (std or tokio only; no new dependency unless one is already in the
   workspace): shapes, caps, absent sections, an unreachable dashboard
   (`reachable: false`, last good data kept and marked with its `asOf`), the
   polling pause.

## You own

`kde/daemon/src/lab/**`, a new `kde/dbus/org.coucou.Lab1.xml`, a new section
"Added in 1.7: Mission Control" appended to `kde/dbus/CONTRACT.md` (append
only). Registering it needs `main.rs`: exact diff in your report. No widget
work in this package.

## Report

`kde/work/lab.REPORT.md`, as README rule 9 says. List the endpoints you found,
which sections exist on this machine, and anything in the old client you did
not carry over.
