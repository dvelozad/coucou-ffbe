# Spike 3 report: a pure-QML Plasma widget over D-Bus

Date: 2026-12-03. Scope: `kde/spikes/3-qml-dbus/` only; no git writes; the
installed test package was removed afterwards.

## Verdict

**Pass condition: MET**, with margin, on every clause:

| Clause | Result |
|---|---|
| No dropped updates, 50 sessions / 10 Hz, 30 s | **299 received of 299 expected**, 0 sequence gaps, 0 reordered, 0 `rev` gaps |
| Call round trip < 20 ms | **1–3 ms** (avg 2.1 ms, 10 samples) |
| Signal applied to its row < 50 ms | **avg 1.28 ms, window max 3.8 ms** (whole-run max 11.3 ms) |
| Viewer CPU "under a few percent" | **1.62 % of one core** steady state (2.8 % including start-up) |
| Caller of `Decide` told apart by executable | **Yes**: `/usr/bin/plasmawindowed` vs `/usr/lib64/qt6/bin/qml` vs `/usr/bin/busctl` / `/usr/bin/gdbus`; but see the security caveats in §6 |

**Judgement (labelled [A]):** pure QML over
`org.kde.plasma.workspace.dbus` is adequate for a panel widget showing ~50 live
sessions and approval cards, and for the popup at that scale. No compiled QML
plugin is needed for the measured workload. What a plugin would buy is not
speed: it would buy a *documented, stable* signal API, and headroom far beyond
200 sessions at 50 Hz. See §7.

## 1. What was run

Environment (read-only facts): plasma-workspace 6.7.4, Qt 6.11.2, Wayland
session, module at
`/usr/lib64/qt6/qml/org/kde/plasma/workspace/dbus/` (plugin + `.qmltypes`).

Components in this folder:

- `mockd.py` — `/usr/bin/python3` + Gio/GLib daemon on `org.coucou.Spike3`,
  object `/org/coucou/Sessions`, interface `org.coucou.Sessions1`:
  `Snapshot() -> s`, `SnapshotTyped() -> aa{sv}`, `Reply(s,s) -> b`,
  `Decide(s,s) -> b` (logs caller unique name, pid, `/proc/<pid>/exe` and
  returns true only for an executable in `--allow`), `Stats()`, `Log(s)`,
  `AddInt(i,i) -> i`, `EchoVariant(v) -> v`, `EchoDict(a{sv}) -> a{sv}`;
  signals `Changed(s id, s json)` and `ChangedTyped(a{sv})`, at `--rate`,
  over `--sessions` random sessions, with a global `seq` and per-session `rev`.
- `org.coucou.spike3/` — the applet package. `main.qml` is only a
  `PlasmoidItem` wrapper; all logic and UI are in `DbLive.qml`, which has **no
  Plasma imports**, plus `SessionsWatcher.qml` (the API workaround, §2).
- `qml/standalone.qml`, `qml/standalone-typed.qml` — the same `DbLive` loaded
  by the plain `qml` runtime (§5), the way a separate Kirigami host would.
- `qml/probe*.qml` — the API discovery probes; `qml/decide-once.qml` — the
  security probe.
- `measure.py` — starts the mock, starts the viewer, samples
  `/proc/<pid>/stat` for both, parses the QML's own counter lines, and can kill
  and restart the daemon mid-run.
- `logs/` — raw evidence (viewer stderr, mock JSONL, `result-*.json`).

Commands (viewer runs; each ≤ 38 s, six windowed runs total, no screenshots):

```sh
kpackagetool6 --type Plasma/Applet --install org.coucou.spike3
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
QT_QPA_PLATFORM=wayland QT_FORCE_STDERR_LOGGING=1 \
  plasmawindowed org.coucou.spike3          # wrapped in timeout by measure.py

/usr/bin/python3 measure.py --tag r1b --sessions 50 --rate 10 --seconds 38 \
  --viewer "plasmawindowed org.coucou.spike3" --allow /usr/bin/plasmawindowed --platform wayland
/usr/bin/python3 measure.py --tag r2  --sessions 200 --rate 50 --seconds 25 \
  --viewer "plasmawindowed org.coucou.spike3" --allow /usr/bin/plasmawindowed --platform wayland
/usr/bin/python3 measure.py --tag r3b --sessions 50 --rate 10 --seconds 32 \
  --viewer "plasmawindowed org.coucou.spike3" --allow /usr/bin/plasmawindowed --platform wayland \
  --restart-at 10 --restart-delay 4
/usr/bin/python3 measure.py --tag r4q --sessions 50 --rate 10 --seconds 25 \
  --viewer "/usr/lib64/qt6/bin/qml qml/standalone.qml" --allow /usr/lib64/qt6/bin/qml --platform offscreen
```

`kpackagetool6 --type Plasma/Applet --remove org.coucou.spike3` was run at the
end and verified (`--list` no longer shows it, the directory is gone).

## 2. The module's real API, as used

Working call (this is exactly what `DbLive.qml` does):

```qml
import org.kde.plasma.workspace.dbus as DBus

var msg = new DBus.dbusMessage({
    service: "org.coucou.Spike3",
    path: "/org/coucou/Sessions",
    interface: "org.coucou.Sessions1",   // key is "interface", NOT "iface"
    member: "Snapshot",
    arguments: []
})
DBus.SessionBus.asyncCall(msg, function (reply) {   // resolve
    if (reply.isError) {
        console.warn(reply.error.name + ": " + reply.error.message)
        return
    }
    var value = reply.value                  // single out arg, wrapped: {value: ...}
    if (value && value.value !== undefined)
        value = value.value
    var data = JSON.parse(String(value))
    // ...
}, function (reply) {                        // reject: same DBusPendingReply shape
    console.warn(reply.error ? reply.error.name : "?")
})
```

Findings, all from running the probes:

- **Types.** `dbusMessage` is lower-case and must be constructed with `new`
  (`DBus.DBusMessage` does not exist). Typed wrappers (`string`, `int32`,
  `uint32`, `variant`, `dict`, …) also require `new`; calling `DBus.int32(2)`
  without `new` throws `TypeError: Function can only be called with |new|.`
- **Construction keys.** `service`, `path`, `interface`, `member`,
  `arguments`. Using `iface` leaves the interface empty and the call fails with
  `org.freedesktop.DBus.Error.UnknownMethod` (the concrete symptom seen).
  `signature` exists but empty arguments were inferred correctly.
- **Reply.** The callback receives a `DBusPendingReply`
  (`isFinished`, `isError`, `isValid`, `error`, `value`, `values`, `finished`).
  `value` is the *first* out argument, still wrapped for scalar types
  (`AddInt` returned an object printing as `{"value":5}`, `String(value)`
  gives `5`). For multi-out methods use `values`. The one-argument form
  `var pending = SessionBus.asyncCall(msg)` also works and emits `.finished`;
  both forms were verified.
- **Errors.** Rejections arrive on the reject callback (or a later
  `finished`) with `error.name` / `error.message`; a handler that throws on the
  daemon side produced `org.freedesktop.DBus.Error.NoReply` after the bus
  timeout, and a missing method produced
  `org.freedesktop.DBus.Error.UnknownMethod`. Reporting is asynchronous only;
  there is no per-call timeout knob.
- **Argument types accepted.** JS strings, numbers and plain objects are
  coerced: `Reply("s-000", …)` → `true`; `Decide("x","allow")` → `b`;
  `AddInt(40, 2)` → `42`; `EchoDict({hello:"world", n:7})` accepted. A
  variant argument is **not** coerced: a plain string for `v` was rejected
  (`InvalidArgs: Type of message, “(s)”, does not match expected type “(v)”`)
  while `new DBus.variant("boxed")` worked. Explicit `new DBus.string(...)`,
  `new DBus.dict({...})`, `new DBus.int32(...)` also accepted.
- **Signals: the documented-looking API does not work.** `SignalWatcher` has no
  `onReceivedSignal` property in QML; declaring it fails to load:
  `Cannot assign to non-existent property "onReceivedSignal"` (the `.qmltypes`
  lists it as a *method*, and the plugin's warning is
  `No signal handler for "dbusChanged"`). What actually works is a
  property-name dispatch: for a D-Bus signal `Changed`, the watcher looks up a
  property named **`dbusChanged`** on itself and calls it with one JS argument
  per D-Bus argument. Properties cannot be added to an instance, so this needs
  a one-file subclass (the pattern is in `SessionsWatcher.qml`):

```qml
DBus.SignalWatcher {
    signal changed(string id, string json)
    function plain(a) { return (a && a.value !== undefined) ? String(a.value) : String(a) }
    property var dbusChanged: function (id, json) { changed(plain(id), plain(json)) }
}
```

- **Signal argument shapes.** D-Bus `s` arguments arrive as objects with a
  `value` property (`{value:"s-001"}`), not as JS strings. `a{sv}` arrives as a
  plain object whose scalar members are wrappers (`{value:…}`) and whose `as`
  member is array-like but `Array.isArray() === false`. The handler receives
  only the signal arguments — not sender, path or member.
- **Name owner watching.** `DBusServiceWatcher` works as expected:

```qml
DBus.DBusServiceWatcher {
    busType: DBus.BusType.Session
    watchedService: "org.coucou.Spike3"
    onRegisteredChanged: { if (registered) takeSnapshot("name-up") }
}
```

  Binding `enabled: registered` on the `SignalWatcher` made it re-subscribe
  after the daemon returned; without that, a restarted service would not
  resume updates (§4, restart run).
- **Async only.** There is no synchronous call in the module's type
  description or in practice; every call is a callback/`DBusPendingReply`.
  This is right for the UI but means a dead daemon surfaces as a late error,
  not a fast failure.

## 3. JSON string versus typed reply

Both directions work. The difference is real and favours JSON for this data.

Snapshot cost, same daemon, same 50/200 sessions (`qml/probe11.qml`, repeat
loops with `Date.now`):

| Sessions | JSON bytes | JSON `JSON.parse` | JSON model fill | typed iterate | typed model fill (with unwrap) |
|---|---|---|---|---|---|
| 50 | 8 950 | 0.166 ms | 0.031 ms | 0.205 ms | 0.324 ms |
| 200 | 36 048 | 0.748 ms | 0.119 ms | 0.825 ms | 1.333 ms |

- **JSON is simpler in QML and was faster.** `JSON.parse` yields ordinary JS
  objects and arrays in one step. The normal runs showed the same order:
  parse 0.19 ms / 0.96 ms at 50 / 200 rows; model fill 1–4 ms including the
  real `ListModel`.
- **The typed snapshot needs unwrapping everywhere.** `SnapshotTyped() ->
  aa{sv}` returns an array of dicts, but each scalar is `{value:…}` and each
  `as` member is array-like without array methods. Code that fills the model
  must call a `val()`/`unwrap()` helper per field (and `Number()`/`String()`
  where a number or text is needed). That is more code and, at 200 rows,
  ~11× the bare fill cost (1.33 ms vs 0.12 ms), about 2.5× once the JSON
  parse is included. It is also *not* self-describing: no shared schema, just
  D-Bus types.
- **Typed updates do work.** Applying `ChangedTyped` instead of `Changed`
  (`qml/standalone-typed.qml`) gave 151 updates in 15.2 s at 10 Hz, 0 gaps,
  0 reorders, 0 `rev` gaps, typed latency 1.83 ms avg, row apply 0.073 ms.
- **If typed is ever wanted,** it should be only for small hot values, not for
  the session list. The design's "snapshots as versioned JSON strings; small
  values typed" matches what the module is good at.

## 4. The numbers (step 4)

Viewer is `plasmawindowed` on Wayland (the same `DbLive.qml` also ran under
`qml` offscreen). Latency is measured inside QML from the mock's emission
timestamp in the payload (`Date.now() - payload.ts`, same host clock) to after
the row's `setProperty` calls. CPU is from `/proc/<pid>/stat` deltas, i.e. % of
one core, sampled every 0.5 s; "steady" excludes the first 3 s.

### Run r1b — 50 sessions, 10 Hz, 38 s (pass-condition run)

- 30 s window (5.1 s → 35.1 s): **299 received, 299 expected**, `seqGaps` 0,
  `outOfOrder` 0, `revGaps` 0.
- Latency: avg **1.28 ms**, whole-run max 11.3 ms, last-5-s window max
  **3.8 ms**; buckets: 349 < 5 ms, 1 in 10–20 ms, none above 20 ms.
- Row apply: avg 0.24 ms, max 2 ms (integer-clock resolution). Every
  update found its row: `unknown_row`, `parse_fail` and `rev_gap` events were
  0 in all measured runs.
- Snapshot `Call` round trip: 1, 1, 2, 1, 3, 2, 3, 1, 2, 2 ms (avg 2.1).
- CPU: **1.62 %** steady (2.80 % including start-up; peak 78 % in the first
  sample, i.e. window/view creation). Mock: 1.54 %. RSS 207 MB
  (plasmawindowed + Plasma libs; the QML runtime alone is 81 MB, §5).

### Run r2 — 200 sessions, 50 Hz, 25 s (headroom check)

- 996 updates by 20 s (≈50/s), **0 gaps, 0 reordered, 0 `rev` gaps** while
  running.
- Latency: avg **1.29 ms**; last-5-s window max 2.36 ms; row apply 0.105 ms.
- Seven startup transients only: 23–91 ms in the first 0.2 s (`seq` 17–25,
  `elapsed_s` 0.1–0.2), while the 200-row model and the window were being
  built. They are before the steady state, not missed updates.
- CPU: **7.65 %** steady (9.33 % including start-up), mock 5.78 %, RSS 208 MB.

### Run r3b — daemon disappears and returns (50/10, 32 s)

- `name_down` at 9.7 s, `name_up` at 13.8 s (4 s outage), immediately followed
  by `snapshot reason:"name-up"` with 50 rows.
- Updates resumed at full rate: cumulative `recv` 51 → 98 → 110 → 160 → 209 →
  259. `regained` 2 (initial + after restart), `lost` 1.
- The `outOfOrder` counter rose (100) after the restart, but only because the
  new mock's global `seq` starts again at 1; the per-session `rev` gaps stayed
  0 because a fresh snapshot reset the expected revisions. This is expected,
  not lost data.

## 5. Outside the Plasma shell (Qt `qml` runtime)

The same `DbLive.qml` loaded with `/usr/lib64/qt6/bin/qml qml/standalone.qml`
(offscreen, 50 sessions / 10 Hz, 25 s) — the separate-process case the
Kirigami window will be:

- 200 updates in 20 s, 0 gaps, 0 reorders, 0 `rev` gaps.
- Latency avg 1.43 ms, window max 2.73 ms, apply 0.29 ms.
- Round trip 1–3 ms, avg 2.0.
- CPU 1.35 % steady (2.04 % including start-up), RSS 81 MB; mock 1.71 %.
- The typed-mode run under the same runtime also worked (§3).

So the module does **not** depend on the Plasma shell. It needs only the
module on the QML import path, which is a normal runtime dependency of the
Kirigami host.

One environment quirk: with a `Window` root in this Qt 6.11 `qml` runtime,
`console.log` was silently dropped even with `QT_FORCE_STDERR_LOGGING=1`,
while `console.warn` printed (a minimal `Item` root printed `console.log`
normally). The instrumentation therefore uses `console.warn("SPIKE3 …")`,
still `console.*`, and the same lines are also mirrored every 5 s through the
mock's `Log()` so the evidence is in `logs/mock-*.jsonl`. This is a runtime
logging quirk, not a D-Bus finding. Under `plasmawindowed` + 
`QT_FORCE_STDERR_LOGGING=1` the lines appeared on stderr as expected.

## 6. Security check (step 5)

The mock resolves `invocation.get_sender()` → `GetConnectionUnixProcessID` →
`readlink /proc/<pid>/exe`, compares the resolved path with `--allow`
(`os.path.realpath` on both sides), logs the result, and returns it. Observed:

| Caller | Logged `exe` | Logged pid / unique name | Allowed |
|---|---|---|---|
| widget in `plasmawindowed` (r1b) | `/usr/bin/plasmawindowed` | pid 299741, `:1.683` | **true** (in list) |
| widget in `plasmawindowed` (smoke, not in list) | `/usr/bin/plasmawindowed` | pid 297566, `:1.670` | false |
| `qml` runtime, 50/10 run | `/usr/lib64/qt6/bin/qml` | pid 297010, `:1.668` | **true** (in list) |
| `busctl --user call … Decide ss cli-busctl allow` | `/usr/bin/busctl` | pid 303734, `:1.721` | **false** |
| `/usr/bin/gdbus call … Decide cli-gdbus deny` | `/usr/bin/gdbus` | pid 303736, `:1.722` | **false** |
| `./qml-link …` where `qml-link -> /usr/lib64/qt6/bin/qml` | `/usr/lib64/qt6/bin/qml` | pid 303743, `:1.723` | **true** |

The executable does distinguish a normal CLI tool from the UI processes. The
limits matter more than the success:

- **Inside the real panel the executable would be `/usr/bin/plasmashell`**
  (read-only check: pid 12176 → `/usr/bin/plasmashell`). `plasmawindowed` is a
  different executable, so a dev/test allow-list must include it, and the panel
  allow-list must name `plasmashell`. The panel itself was not touched or
  tested, per the rules.
- **All Plasma widgets share `plasmashell`'s executable and (normally) its
  bus connection [A].** An executable check therefore cannot tell Coucou's
  widget from any other installed widget or scripted QML running in the shell.
  This is defence in depth against unrelated programs, not isolation.
- **Exec of an allowed binary passes.** The symlink run above is a concrete
  bypass: any program that can execute an allowed path (directly or through a
  symlink) is judged on the resolved target. A copy elsewhere would not pass
  (different `/proc/exe`; inference, not separately tested), but a symlink does.
- **A generic host in the allow-list is the dangerous case.** If the Kirigami
  window is launched as `qml main.qml` and `qml` is allowed, any user process
  can run `/usr/lib64/qt6/bin/qml evil.qml` and be allowed — demonstrated in
  principle by the symlink run, which executed our own QML and was accepted.
  The real UI host must be a dedicated, non-scriptable binary; the allow-list
  must not contain an interpreter.
- **Fail-closed on lookup errors.** In the code, a failed
  `GetConnectionUnixProcessID` or unreadable `/proc/<pid>/exe` yields
  `pid-err:`/`exe-err:` strings that cannot equal an allow-list entry, so the
  call is refused. Not triggered in the runs.
- **Race [A], not tested.** The pid is resolved and then `/proc/<pid>/exe` is
  read; a caller that `exec`s another image between the call and that read
  could be judged on the new image. The window is small, but the check is not
  atomic with message delivery.
- **Not a sandbox.** Anything that can already drive the desktop can click the
  real buttons; the design doc says this, and the measurements support treating
  `Decide` as "defence in depth + an audit log", never as an authentication
  boundary. Nothing in the widget auto-approves in production; the spike's
  automatic `Decide` calls are test hooks and only log the returned boolean.

## 7. Judgement (labelled)

**[A] Pure QML is adequate for the widget and popup at the planned scale.**
At 50 sessions / 10 Hz the pass condition is met with an order of
magnitude of latency margin and 1.6 % CPU; at 200 / 50 Hz it is still comfortable (2.4 ms window max, 7.7 %
CPU). Snapshot parse and fill are sub-millisecond to a few milliseconds, and
the call round trip is 1–3 ms. A compiled QML plugin is **not** needed for
rendering, model updates, JSON or calls.

**What is not adequate is the signal API as an interface.** The only working
subscription is the undocumented `dbus<Member>` property dispatch, which
requires a subclass file per watcher and is not described by the `.qmltypes`
(which advertises `onReceivedSignal`, which QML rejects). It works and was
stable across all runs, including a daemon restart, but it is the one place
where "pure QML" rests on an implementation detail rather than a contract.
The realistic mitigation is one small shared QML file (`SessionsWatcher.qml`
here) plus a note to re-test on Plasma upgrades — not a compiled plugin.

**A compiled plugin would be justified only if:** (a) the daemon starts
pushing much more than ~200 sessions at 50 Hz, or full session bodies rather
than small deltas — then per-signal JS parsing and per-field unwrapping become
the cost; (b) the project wants typed, self-describing snapshots instead of
JSON (the typed path needs unwrapping and is slower here); or (c) the
`dbus<Member>` dispatch is deemed too fragile for a shipping product and a
stable `QDBusMessage`-based receiver is wanted. None of these is true for the
current design.

**Costs observed that are not in the pass condition:** `plasmawindowed` uses
~207 MB RSS because it loads the Plasma stack; the `qml` runtime uses 81 MB.
Start-up peaks at ~80 % of a core for one sample while the window and view are
created, and the first ~0.2 s can see 20–90 ms applies at 200 sessions. Neither
affects steady-state use.

## 8. Limits of this report

- The widget was **not** installed into the user's panel (rule 3/4); all
  windowed runs used `plasmawindowed`, which is a different executable from
  `plasmashell`. The panel CPU is therefore not measured; the separate-process
  numbers are the conservative case.
- Six windowed runs were made (10 s smoke, two 38 s 50/10, 25 s 200/50, 34 s
  and 32 s restart runs); two early runs were invalidated by harness/daemon
  bugs and are kept in `logs/` but not used for the verdict.
- CPU is elapsed CPU time over wall time (% of one core), not `ps %cpu`; both
  viewer and mock were sampled from `/proc`.
- Latency uses the wall clock at both ends on the same machine; the resolution
  is 1 ms and the JSON timestamp is a float, so averages below 1 ms are
  meaningful to ~0.1 ms, not better.
- Drop detection is by the mock's global `seq` and per-session `rev`; it
  detects losses but cannot prove the bus never duplicated a signal. No
  duplicate was observed.
- No screenshots; visual grouping by workspace is asserted by the QML
  (`section.property: "workspace"`) and by 50/200 rows in the model, not by
  looking at the window.

## 9. Evidence index

- `logs/result-r1b.json`, `logs/viewer-r1b.log`, `logs/mock-r1b.jsonl` —
  pass-condition run (window line, CPU, decide lines).
- `logs/result-r2.json`, `logs/viewer-r2.log` — 200/50 run and the
  `slow` events that localise the startup outliers.
- `logs/result-r3b.json`, `logs/viewer-r3b.log`, `logs/mock-r3b*.jsonl` —
  restart/recovery.
- `logs/result-r4q.json`, `logs/viewer-r4q.log` — `qml` runtime, outside
  Plasma.
- `logs/result-r5typed.json`, `logs/viewer-r5typed.log` — typed-update mode.
- `logs/security.jsonl` (busctl, gdbus, symlink) plus the `decide` lines in
  `logs/mock-r1b.jsonl` and `logs/probe-mock.jsonl` — the six caller records
  in §6.
- `logs/probe11-50.*`, `logs/probe11-200.*`, `logs/probe12.*` — JSON vs typed
  cost and argument-type probes.
- `mockd.py`, `measure.py`, `org.coucou.spike3/**`, `qml/*.qml` — the code
  that produced all of the above.
