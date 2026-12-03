# Work package "mock": report

Date: 2026-12-03. Scope: `kde/mock/` only; no git writes; no agent started; no
hook installed; nothing written outside `kde/mock/`.

## Verdict

Done. `dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py` passes
(20 tests, OK), and `kde/mock/README.md` explains every scenario for UI work.

## Files

| File | What it is |
|---|---|
| `kde/mock/coucoud-mock.py` | the mock daemon: four interfaces, scenarios, approvals state machine, harness plans, call log |
| `kde/mock/fixtures/default.json` | synthetic SessionsSnapshot (3 machines, 6 workspaces, 12 sessions, all states) plus harnesses, settings, companion and history |
| `kde/mock/test_mock.py` | 20 tests: bus integration under `dbus-run-session` and pure unit tests of the approval logic |
| `kde/mock/presenter.py` | throwaway presenter for approval work: heartbeat, `Shown`, optional `Decide`/`Answer` after the click guard |
| `kde/mock/README.md` | how to run each scenario, the approval flow, QML notes, tests, limits |

## What was built

- `/usr/bin/python3` + Gio/GLib only. The introspection XML is read from
  `kde/dbus/*.xml` at startup and all four interfaces are registered from it;
  the mock refuses to start if one is missing. `ContractVersion` is `1.0`.
- Fixture data is synthetic: three machines (`local` reachable, `atelier`
  remote reachable, `vieux-portable` remote unreachable), six workspaces, 12
  sessions across `claude`, `fcc-claude`, `codex`, `opencode`, `agy`, in every
  state, with steps, diffs, usage, unit dirs `u206003007` / `u100008806` and a
  provisional `pane:` session id.
- Scenarios: `calm`, `busy`, `approval`, `question`, `burst`, `restart`, plus
  `none` for a static snapshot. Timings are adjustable with `--request-after`,
  `--request-every`, `--expires`, `--burst-sessions`, `--seed`.
- Approvals behave as the contract promises: presenters with a 5 s heartbeat,
  `Shown` deadline 800 ms else `Resolved(id, "terminal", "terminal")`, a 600 ms
  click guard on `Decide`, one answer wins, `Resolved` exactly once, request
  expiry, per-request `Requested`/`Resolved`, and `Changed` per session.
- `Harnesses1`: `List` from the fixture; `PreviewInstall` returns a HookPlan with
  a real `sha256:` fingerprint and a small unified diff; `ApplyInstall` refuses a
  stale fingerprint (`org.coucou.Error.Stale`) and otherwise flips only the
  in-memory fixture state (no file is read or written); `PreviewRemove` /
  `ApplyRemove` mirror it. `Changed` is emitted.
- Every method call is one JSON line on stderr with method, caller pid/executable
  and arguments where text bodies are only lengths (Reply `textChars`,
  ReadScreen line count, DropFiles file count, History query length, Launch
  prompt length, SetSettings keys). No pane text, title or environment value is
  logged.
- `--name` serves a second mock; `--fixture` loads another fixture; taking a name
  that is already owned exits 1 instead of fighting the owner.

## How it was tested

1. **Done criterion**

   ```sh
   dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
   ```

   Result: `Ran 20 tests in 19.016s — OK`. Coverage: Snapshot/Status/Harnesses
   shape against the contract keys; fixture coverage (all states, harnesses,
   units, provisional id); request with no presenter resolves `terminal` in
   under 1 s; presenter without `Shown` goes terminal; `Shown` + `Decide` at
   200 ms is refused and at 700 ms resolves `allow` once, a second `Decide`
   returns false; question answering; expiry; the 4 s restart; the 200-session
   burst; harness install/remove with a wrong and a right fingerprint; settings;
   plus pure-clock unit tests of the 800 ms deadline, 600 ms guard, one-answer,
   expiry, stale presenters and request JSON.

2. **Scenario smoke runs** (4 s each, `gdbus monitor` counting signals):

   | Scenario | Changed | Requested | Resolved |
   |---|---|---|---|
   | `calm` | 1 | 0 | 0 |
   | `busy` | 11 | 0 | 0 |
   | `approval` | 2 | 1 | 1 (terminal: no presenter) |
   | `question` | 2 | 1 | 1 (terminal: no presenter) |

3. **Burst**: Snapshot returned 200 sessions; the mock's 5 s report line showed
   248 changes (~49.6/s), and the bus tests confirmed each `Changed` payload
   parses and matches its session id.

4. **Restart**: log timestamps show `drop_name` at +6.0 s and `name_acquired`
   (first=false) at +10.0 s; the bus test observes the name disappear and
   return, then a Snapshot with revision 8.

5. **Caller check** (`--allow` the gdbus executable): gdbus reached the handler
   and got `NotFound` for a bogus request; a Python caller got
   `org.coucou.Error.Refused: caller /usr/bin/python3.14 is not allowed`.

6. **Presenter helper**: `presenter.py --decide allow` produced
   `requested → decide accepted=True → resolved allow (by dev-presenter)`;
   `--answer kde` produced `resolved answered`.

## Choices where the contract is silent

- `Settings`, `Companion` and the JSON returned by `ApplyInstall`/`ApplyRemove`
  are not specified in `CONTRACT.md`. The mock uses a flat settings object
  (only keys already in the fixture are settable), a Companion of
  `{state, mood, companion, units}`, and returns the updated `Harness` from an
  apply. All are additive JSON, so a UI written against them is not blocked by
  the real daemon choosing a different internal shape.
- `Requested` is emitted even when no presenter is alive, immediately followed
  by `Resolved(…, "terminal", "terminal")`. The contract only requires the
  request to go back at once; emitting both makes the transition observable in
  tests and logs.
- Presenter liveness is exactly 5.0 s after the last heartbeat, per
  `Approvals1.xml`. The helper heartbeats every 2 s.
- `HandBack` resolves with outcome `terminal` and `by` = surface name.
- The caller check is **off by default** (every caller is accepted and its
  executable logged), because UI work happens through `plasmawindowed`, `qml`,
  `gdbus` and test scripts; `--allow EXE` enforces the contract's allow-list for
  the caller-checked methods. This is documented in the README and is a
  development switch, not a security boundary.

## What does not work

- No herdr, relay, agents or transcripts: sessions change only because a
  scenario changes them.
- `ReadScreen` returns synthetic text built from the fixture's steps; there is no
  terminal behind it.
- `Focus` only logs; `Launch` and `Resume` add a fixture session but start no
  process.
- `Answer` relays the labels it receives without checking them against the
  question's options.
- `burst` replaces the fixture sessions with 200 local fake sessions (the old
  ids are signalled `Removed` first) and drives one signal every 20 ms.
- `restart` keeps the same data across the outage; the UI must take a new
  Snapshot and re-register its presenter, as the contract says.
- The mock was not run against the QML widget: that is UI work and outside this
  package. The QML notes in the README come from spike 3.

## Requests for files I do not own

None. No change to `kde/dbus/`, the daemon or the docs is needed for this
package.
