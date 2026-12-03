# Spike 3: can a pure-QML Plasma widget talk D-Bus well enough?

Read `../README.md` first (the rules), then `docs/kde/DESIGN.md` sections 4,
5.6 and 7.

## Background

The planned UI is QML only (a Plasma 6 widget and a Kirigami window) talking to
a daemon on the session bus. Plasma ships a QML module for D-Bus,
`org.kde.plasma.workspace.dbus` (files in
`/usr/lib64/qt6/qml/org/kde/plasma/workspace/dbus/`, including a `.qmltypes`
description). If it is good enough, the UI needs no compiled plugin. That is
what this spike decides.

Existing QML to learn the house style from (read-only):
`linux/plasma/org.coucou.lab/contents/ui/main.qml`.

## Task

1. **A mock daemon** in this folder (`/usr/bin/python3` with `gi.repository`
   Gio/GLib, which is installed; or Rust with `zbus`). It owns the bus name
   `org.coucou.Spike3` and serves, at `/org/coucou/Sessions`, an interface
   `org.coucou.Sessions1` with:
   - method `Snapshot() -> s`: a JSON string describing N sessions
     (`--sessions N`, default 50), each with id, machine, workspace, label,
     harness, state, three "step" strings, and a `rev` counter;
   - signal `Changed(s id, s json)`: emitted at a configurable rate
     (`--rate HZ`, default 10) for random sessions with a new state and `rev`;
   - method `Reply(s id, s text) -> b`;
   - method `Decide(s request, s decision) -> b`, which **logs the caller**:
     its unique bus name, its pid (`GetConnectionUnixProcessID`) and the path
     of its executable (`/proc/<pid>/exe`), and returns true only when that
     executable is in an allow-list given on the command line.
   It also needs a typed variant of the snapshot (for example `a(sssss)` or
   `aa{sv}`) under another method, to compare with the JSON string.
2. **A test widget** `org.coucou.spike3` (pure QML, no compiled code) that:
   - on load calls `Snapshot`, parses it and fills a `ListModel` shown in a
     `ListView` grouped by workspace;
   - subscribes to `Changed` and applies each update to the right row;
   - has a text field and button that call `Reply`, and two buttons that call
     `Decide`;
   - notices the daemon disappearing and reappearing (name owner changes) and
     recovers by taking a new snapshot;
   - logs timings with `console.log`: call round trip, snapshot parse and
     model fill, per-signal apply time, and a running count of signals
     received against the `rev` values (to detect drops).
3. **Run it** without touching the user's panel:
   - install for the user only: `kpackagetool6 --type Plasma/Applet --install <dir>`
     (or `--upgrade`), run with `plasmawindowed org.coucou.spike3` and
     `QT_FORCE_STDERR_LOGGING=1`, each run at most about 40 seconds, then close
     it (`timeout 40 plasmawindowed …`). It opens a window on the user's
     screen: keep runs few and short. **Remove the package at the end**
     (`kpackagetool6 --type Plasma/Applet --remove org.coucou.spike3`).
   - also try loading the same QML with `/usr/lib64/qt6/bin/qml` to learn
     whether the D-Bus module works outside the Plasma shell (the Kirigami
     window will be a separate process).
4. **Measure**, with the mock at 50 sessions / 10 Hz, then 200 sessions /
   50 Hz: round-trip time of a call; time from signal emission (put a
   timestamp in the payload) to the row being updated; dropped or reordered
   signals; CPU of the viewer process (`ps` or `/proc`), and of the mock.
5. **Security check:** call `Decide` from the widget, and from the command
   line (`busctl --user call …` or `gdbus call …`). Report what the mock logged
   as the caller executable in each case, and whether an allow-list on that
   path distinguishes them. Note what the caller's executable is when QML runs
   inside `plasmawindowed` versus what it would be inside the real panel
   (`plasmashell`), and any way a third program could pass itself off as
   allowed.

Do not take screenshots. Judge behaviour from logs.

## What the report must answer

1. The module's real API as you used it: how to call a method with arguments,
   read a reply, subscribe to a signal, watch a name owner; with the working
   QML. Its limits (argument types, variants, async only?, error reporting).
2. JSON string versus typed reply: which works, which is simpler in QML.
3. The numbers from step 4.
4. Does it work outside the Plasma shell (`qml` runtime)?
5. The security check's result.
6. Your judgement, labelled: is pure QML over this module adequate for a
   widget that shows about 50 live sessions and approval cards, or is a small
   compiled QML plugin needed, and for what exactly?

## Pass condition

At 50 sessions and 10 changes per second: no dropped updates over a 30-second
run, a call round trip under 20 ms, a signal applied to its row within 50 ms,
and the viewer's CPU under a few percent. The caller of `Decide` can be told
apart by executable.
