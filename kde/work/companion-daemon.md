# Work package "companion-daemon": the character's state, reactions, units, settings

## You own
`kde/daemon/src/companion/` (create it) and `kde/daemon/src/dbus.rs` (the
Daemon1 interface lives there; you may rewrite it). Nothing else. You work in
your own git worktree (given in the prompt). If `main.rs` needs a line, put the
diff in your report.

## Context
`kde/dbus/org.coucou.Daemon1.xml` and CONTRACT.md: `Status`, `GetSettings`,
`SetSettings`, `SettingsChanged`, `Companion`, `Reaction`. The widget already
reacts to `Daemon1.Reaction` and reads `Companion()`:
`kde/widget/org.coucou.panel/contents/ui/Daemon.qml`, `contents/code/logic.js`
(`moodFor`, `MOODS`). Unit assignment rule to port from TypeScript:
`windows/src/mochi/units.ts` (`unitTiers`, `assignUnits`, `unitHash`) and its
tests `windows/tests/units.test.mjs`. The registry: `kde/daemon/src/registry.rs`
(subscribe to its changes; read sessions).

## Build
1. **Overall state** (`companion/state.rs`): from all sessions, the state the
   character acts out, by priority: blocked (any pending request or blocked
   session) > error > working > done-unseen > idle; `asleep` after 10 minutes
   with nothing working, blocked or new. Pure function plus a small timer.
2. **Reactions**: emit `Reaction(mood)` on transitions, debounced so a burst of
   events gives one reaction: a new request → `alert`; a session finished →
   `happy`; an error → `annoyed`; a request answered allow → `love`, deny →
   `gulp`, expired → `dizzy`; a session started → `greet`; going to sleep →
   `sleep`, waking → `wake`. Listen to the registry for sessions; for
   approvals, subscribe to the `Approvals1.Requested/Resolved` signals on the
   daemon's own connection (match rule on its own unique name) so you do not
   edit `approvals/`.
3. **Units**: assign each session a Camp unit with the ported rule (party
   first, minus the companion, then other units; a session keeps its unit for
   its lifetime; deterministic hash). The party and curated list come from
   Mission Control (`GET http://127.0.0.1:8811/api/party` and
   `/static/companion/party.json`, then the tailnet address configured in
   settings; 4 s timeout; refresh every 10 minutes; keep the last good list on
   failure). Write the unit into each session through `Update::Edit` (field
   `unit`). The companion itself: setting `companion` (`""` = Mog
   `u206003007`, `"u100008806"` = classic Moogle, `"leader"` = Mission
   Control's active leader, or a unit dir).
4. **Settings**: the daemon's own settings in
   `~/.config/coucou/kde.json` (not upstream's settings.json): `companion`,
   `sounds` (bool), `missionControl` (list of base URLs), `asleepAfterMin`,
   `cardTimeoutHint`. `GetSettings` returns them; `SetSettings` merges only
   known keys with type checks, writes atomically, emits `SettingsChanged`;
   caller-checked with `crate::caller::allowed`.
5. **Daemon1**: `Status` gains `herdr`, `relay`, `presenters` (read what is
   available; if a figure lives in another module, report `null` and list the
   missing accessor in your report), `Companion` returns
   `{state, mood, asleep, companion:{dir,name}, units:{session: dir}}`.

## Tests
Pure unit tests for the state priority, the debounce, the unit rule (port the
TypeScript tests' cases, results must match), settings validation. Mission
Control calls behind a trait so tests use fixtures; no network in tests.

## Done when
`build-daemon.sh test -p coucoud` passes; on a private bus
(`dbus-run-session`, `COUCOUD_BUS_NAME=org.coucou.Test`) `Companion` and
`GetSettings` answer, and a synthetic hook event (through the relay socket in a
throwaway runtime dir) produces the expected `Reaction` signals.
