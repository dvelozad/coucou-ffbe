# coucoud-mock: a stand-in daemon for UI work

`coucoud-mock.py` serves the frozen D-Bus contract (`kde/dbus/CONTRACT.md`) so
the Plasma widget and the Coucou window can be written before `coucoud` is
complete. It owns `org.coucou.Daemon` (or `--name`), object
`/org/coucou/Daemon`, and every interface of contract 1.0:

| Interface | What it serves |
|---|---|
| `org.coucou.Daemon1` | `Status`, `ContractVersion`, `GetSettings`, `SetSettings`, `SettingsChanged`, `Companion`, `Reaction` |
| `org.coucou.Sessions1` | `Snapshot`, `Get`, `ReadScreen`, `Focus`, `Reply`, `SendKeys`, `DropFiles`, `Launch`, `Resume`, `History`, `MarkSeen`, `Changed`, `Removed`, `TopologyChanged` |
| `org.coucou.Approvals1` | `Pending`, `RegisterPresenter`, `Heartbeat`, `UnregisterPresenter`, `Shown`, `Decide`, `Answer`, `HandBack`, `Requested`, `Resolved` |
| `org.coucou.Harnesses1` | `List`, `PreviewInstall`, `ApplyInstall`, `PreviewRemove`, `ApplyRemove`, `Changed` |

The introspection XML is read from `kde/dbus/*.xml` at every start, so the mock
cannot drift from the contract: if an interface or method changes, the mock
either serves the new shape or refuses to start.

It is `/usr/bin/python3` with `gi.repository` Gio/GLib only. Nothing is
installed, no agent is started, no hook is touched, and it writes no files.

## Start it

On your own session bus (the widget can then see it):

```sh
/usr/bin/python3 kde/mock/coucoud-mock.py                    # static snapshot
/usr/bin/python3 kde/mock/coucoud-mock.py --scenario busy    # moving sessions
```

On a throwaway bus, if you do not want it visible in your desktop yet:

```sh
dbus-run-session -- /usr/bin/python3 kde/mock/coucoud-mock.py --scenario calm
```

Useful flags:

| Flag | Meaning |
|---|---|
| `--name BUS` | bus name, default `org.coucou.Daemon`; use a second name for a second mock |
| `--scenario NAME` | `none` (default), `calm`, `busy`, `approval`, `question`, `burst`, `restart` |
| `--fixture PATH` | fixture JSON, default `kde/mock/fixtures/default.json` |
| `--request-after S` | seconds before the first approval/question (default 20, question 2) |
| `--request-every S` | seconds between requests (default 20, question 30) |
| `--expires S` | request lifetime (default 60 s) |
| `--burst-sessions N` | sessions in `burst` (default 200) |
| `--seed N` | seed for the random walks (default 7) |
| `--allow EXE` | enforce the caller check for that executable (repeatable); see below |

Stop it with Ctrl-C. If the name is already taken, it logs `name_lost` and
exits 1 rather than fighting the owner.

## Scenarios

All scenarios keep serving `Snapshot`; they differ only in what changes.

| Scenario | Behaviour | Use it for |
|---|---|---|
| `none` | the fixture exactly as written, revision unchanged | layout, list and detail views, first paint |
| `calm` | one state change every 4–9 s: idle→working, working→done (unseen), done→idle | badges, the ticker, "done and not looked at" |
| `busy` | five sessions working, a step every 250–550 ms, diffs and usage drift, occasional finish | streaming text, ordering, CPU while the widget is open |
| `approval` | a permission request every 20 s (first after `--request-after`), expires after 60 s | approval cards, presenter lifecycle, one-answer-wins |
| `question` | an AskUserQuestion-style request with two questions (one multi-select), first after 2 s, every 30 s, expires with `--expires` | question cards, option lists, `Answer` |
| `burst` | 200 sessions, `Changed` at 50 Hz, a `TopologyChanged` and `Removed` for the fixture sessions first | performance, model limits, drop detection |
| `restart` | the bus name disappears at 6 s and returns at 10 s (a 4 s outage), revision bumped | `DBusServiceWatcher`, re-Snapshot, re-registering the presenter |

Timings can be moved for a demo:

```sh
/usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval \
  --request-after 2 --request-every 15 --expires 30
/usr/bin/python3 kde/mock/coucoud-mock.py --scenario burst --burst-sessions 200
```

`burst` logs one line every 5 s with the number of `Changed` signals emitted, so
a UI developer can compare it with what the widget received.

### Seeing approval cards

Without a presenter every request is resolved `terminal` at once (contract
behaviour 1), so nothing stays on screen. Either let your widget register as
`RegisterPresenter`, or use the throwaway presenter in this folder:

```sh
/usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval --request-after 2 &
/usr/bin/python3 kde/mock/presenter.py --decide allow
/usr/bin/python3 kde/mock/presenter.py --answer kde        # question scenario
```

It heartbeats every 2 s, marks each card `Shown` immediately, prints the
request and then clicks after `--after` seconds (never below 0.65 s, the click
guard). `--surface` changes the name in `Resolved`.

## The approval flow, step by step

1. **Register a presenter.** `RegisterPresenter(surface) -> token`; keep the
   token, call `Heartbeat(token)` at least every 5 s. A token older than 5 s is
   dead: `Heartbeat` and `Shown` answer `org.coucou.Error.Stale`, while `Decide`
   and `Answer` return `false`.
2. **A request arrives.** `Requested(json Request)` to every surface. If no
   presenter is alive, the mock emits `Requested` and immediately
   `Resolved(id, "terminal", "terminal")`.
3. **The card is on screen.** `Shown(token, request)` within 800 ms. Missing
   that deadline resolves the request `terminal` and the agent's own prompt
   takes over.
4. **A click.** `Decide(token, request, "allow" | "deny", ClickEvidence)` after
   the card has been visible for 600 ms; earlier calls return `false` and do not
   resolve. `Answer(token, request, {question: label}, evidence)` for a question.
   `HandBack(token, request)` gives it back to the terminal.
5. **One answer wins.** The first accepted call emits `Resolved(id, outcome, by)`
   exactly once; every later `Decide`/`Answer`/`HandBack`, the terminal and
   expiry all see the request resolved and do nothing.
6. **Outcomes.** `allow`, `deny`, `answered`, `terminal`, `expired`, `gone`.
   `by` is the surface name, `"terminal"`, or `""`.

`ClickEvidence` is `{"surface","pointer","msSinceShown","x","y"}`. The mock
parses and logs it; it never acts on it.

The queue is also visible without a card: `Pending()` returns every unresolved
`Request`, and `Snapshot().pending` carries the same list.

## Harness installation

`List()` returns the fixture's registry. `PreviewInstall(harness)` returns a
`HookPlan` with a deterministic `sha256:` fingerprint and a small unified diff.
`ApplyInstall(harness, fingerprint)` refuses a fingerprint that does not match
with `org.coucou.Error.Stale`; a match flips the fixture entry to
`"hooks": "installed"`, emits `Changed`, and returns the updated `Harness`. The
reverse pair (`PreviewRemove`, `ApplyRemove`) restores `"missing"`. Nothing is
written to disk and no real hook file is read.

```sh
gdbus call --session --dest org.coucou.Daemon --object-path /org/coucou/Daemon \
  --method org.coucou.Harnesses1.PreviewInstall codex
```

## Reading the log

Every call is one JSON line on stderr:

```json
MOCK {"ev":"call","iface":"org.coucou.Approvals1","method":"Decide",
      "caller":{"sender":":1.42","pid":1234,"exe":"/usr/bin/plasmashell"},
      "args":{"token":"p-2-…","request":"r-3","decision":"allow",
              "evidence":{"surface":"widget","pointer":"mouse","msSinceShown":1840}}}
MOCK {"ev":"decide","request":"r-3","decision":"allow","accepted":true,
      "exe":"/usr/bin/plasmashell"}
```

Text bodies are never logged: `Reply` logs `textChars`, `ReadScreen` logs the
line count, `DropFiles` the number of files, `History` the query length,
`Launch` the prompt length, `SetSettings` the changed keys. Scenario events
(`name_acquired`, `name_lost`, `rate`) and `Resolved` outcomes are logged too,
so a UI developer can see what the UI sent and what won.

**Caller check.** By default the mock accepts every caller and logs its
executable, because UI work is done from `plasmawindowed`, `qml`, `gdbus`,
`busctl` and test scripts. To exercise the contract's allow-list, start it with
`--allow /usr/bin/plasmashell` (repeatable); caller-checked methods (`Decide`,
`Answer`, `SetSettings`, `Reply`, `SendKeys`, `DropFiles`, `Launch`,
`ApplyInstall`, `ApplyRemove`) then answer `org.coucou.Error.Refused` to anyone
else. This is a development switch, not a security boundary.

## The fixture

`kde/mock/fixtures/default.json` is synthetic: no real pane, path, title or
environment value. It holds

- three machines — `local` reachable, `atelier` remote and reachable,
  `vieux-portable` remote and unreachable — with six workspaces and their tabs;
- 12 sessions across `claude`, `fcc-claude`, `codex`, `opencode` and `agy`, in
  every state (`idle`, `working`, `blocked` on terminal, `done`, `error`,
  `gone`), with steps, diffs, usage, unit directories (`u206003007`,
  `u100008806`) and one provisional `pane:` id;
- the harness registry (7 entries including `claude-omni` and `gemini`),
  settings, a companion, and three history items.

To try another shape, copy the file and pass `--fixture`. Keep
`snapshot.pending` empty: the mock derives pending requests from its live
approval queue.

## QML notes (from spike 3)

The details that cost time there and apply here:

- Build the message with `new DBus.dbusMessage({service, path, interface,
  member, arguments})`; the key is `interface`, not `iface`.
- Snapshots, sessions, requests and plans are JSON strings: `JSON.parse` the
  single out argument. Small values (`ContractVersion`, `Decide`'s boolean) are
  typed.
- Signals need the undocumented property dispatch: a `DBus.SignalWatcher`
  subclass with `property var dbusChanged: function (a, b) { … }`, one property
  per member (`dbusRequested`, `dbusResolved`, `dbusTopologyChanged`, …). D-Bus
  string arguments arrive as `{value: "…"}`; unwrap them.
- Watch the name with `DBus.DBusServiceWatcher` and take a new `Snapshot` on
  `onRegisteredChanged`; the `restart` scenario is the test for that.
- See `kde/spikes/3-qml-dbus/REPORT.md` and `SessionsWatcher.qml` for working
  code and the measured costs.

## Tests

```sh
dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
```

Twenty tests: the contract shape of `Snapshot`/`Status`/`Harnesses`, fixture
coverage, harness install/remove and fingerprint staleness, settings, the
terminal fallback within 1 s, the 800 ms `Shown` deadline, the 600 ms click
guard, one-answer-wins, question answering, expiry, the 4 s restart, the 200
session burst, and the approval state machine as pure unit tests with a fake
clock. The bus tests spawn the mock as a child on the private bus; the file
must run under `dbus-run-session`.

## Deliberately not done

- No herdr, no agents, no relay, no transcripts: sessions only change because a
  scenario says so.
- `ReadScreen` returns synthetic text built from the fixture's steps, not a
  terminal.
- `Launch`/`Resume` add a fixture session; no process is started. `Resume`
  creates a new native id for the resumed session.
- `SetSettings` only accepts keys already in the fixture's settings object.
- `Answer` relays the labels it is given; it does not validate them against the
  question's options.
- `Focus` only logs; there is no window or pane to raise.
- `ApplyInstall`/`ApplyRemove` change the in-memory harness entry only.
