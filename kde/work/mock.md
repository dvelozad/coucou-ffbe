# Work package "mock": a mock coucoud for UI work

## You own
`kde/mock/` (any files inside). Nothing else.

## Context
UI work (the Plasma widget, the Coucou window) starts before the daemon is
complete. It needs a stand-in that serves the exact contract:
`kde/dbus/*.xml` and `kde/dbus/CONTRACT.md`. Spike 3 built a smaller mock you
can learn from: `kde/spikes/3-qml-dbus/mockd.py` and its REPORT.md (how QML
calls methods and receives signals; JSON strings preferred).

## Build
`kde/mock/coucoud-mock.py`, `/usr/bin/python3` with `gi.repository` Gio/GLib
only (no pip installs). It:
1. Serves all four interfaces of contract 1.0 on `org.coucou.Daemon` (or
   `--name`), object `/org/coucou/Daemon`, with the introspection XML loaded
   from `kde/dbus/` (so the mock cannot drift from the contract), including
   `ContractVersion`.
2. Loads a fixture (`kde/mock/fixtures/*.json`, a SessionsSnapshot plus
   harnesses) with **synthetic** data: three machines (local reachable, two
   remote, one unreachable), several workspaces, 8–12 sessions across harnesses
   claude, fcc-claude, codex, opencode, agy, in every state, with steps, diffs,
   usage and units (use unit dirs such as `u206003007`, `u100008806`).
3. Runs scenarios (`--scenario NAME`), each a timed script: `calm` (occasional
   state changes), `busy` (several sessions working, steps streaming),
   `approval` (a permission request every 20 s that expires after 60 s unless
   decided), `question` (an AskUserQuestion-style request with options),
   `burst` (200 sessions, 50 changes/s, for performance), `restart` (drops the
   bus name for 4 s and comes back).
4. Implements the contract's behaviour faithfully: presenters with heartbeat,
   `Shown` within 800 ms or `Resolved(…,"terminal","")`, the 600 ms click guard
   on `Decide`, one answer wins, `Resolved` once, `Changed` per session in
   order. Errors as `org.coucou.Error.*`.
5. Logs every call (method, caller exe, arguments without text bodies) to
   stderr, so a UI developer can see what the UI sent.
6. `Harnesses1`: `List` from the fixture; `PreviewInstall` returns a plausible
   HookPlan with a small fake diff; `ApplyInstall` checks the fingerprint and
   only flips the fixture's state (writes nothing to disk).

## Tests
`kde/mock/test_mock.py` (stdlib `unittest`) that runs the mock on a private bus
(`dbus-run-session`) and checks with `gdbus`/Gio: Snapshot parses and matches
the contract keys; a request with no presenter resolves "terminal" within 1 s;
with a presenter + Shown + Decide after 600 ms it resolves "allow" once; a
second Decide returns false.

## Done when
`dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py` passes, and
`kde/mock/README.md` explains how to run each scenario for UI work.
