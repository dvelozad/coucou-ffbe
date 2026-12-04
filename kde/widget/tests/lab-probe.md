# How the Mission Control page was checked

`kde/mock/coucoud-mock.py` serves contract 1.6 and has no `org.coucou.Lab1`,
so the page was checked two ways: in a plain `qml-qt6` window with a stub
`daemon` object holding synthetic data (the approach `kde/work/hookspage.REPORT.md`
describes), and inside a scratch copy of the widget with the two requested
diffs applied, against the mock (which answers `UnknownMethod` for `Lab1` and
so exercises the "not served" path).

Everything below is scratch: the probe QML and the driver live in
`/tmp/opencode/labui`, not in this repository, and the repository package was
never modified. No real Mission Control dashboard was contacted.

## 1. The page with a stub daemon

The copy of `LabPage.qml` in `/tmp` has one added `i18n` function (Plasma
injects it; a plain QML host does not), as `hookspage.REPORT.md` did for its
page. The driver is an `ApplicationWindow` with a `Loader` whose component is

```qml
LabPage { daemon: fake }
```

and a stub:

```qml
QtObject {
    id: fake
    property var lab: win.snapshot
    property string labState: "ok"
    property var labFolded: ({})
    function loadLab() { win.reloads += 1; }
}
```

The synthetic snapshot has every section, deliberately improbable text, and
times built relative to `Date.now()` (a meeting in an hour, tomorrow, a
weekday, a date beyond a week; a mail row with an ISO time and one with only
the dashboard's `when` label; two clusters, one with null counts and one not
answering; a goal with a percentage and one without; deadlines at -3, +1 and
+6 days). No text or time from this machine was used.

Command:

```sh
cd /tmp/opencode/labui
QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 \
  /usr/bin/qml-qt6 -I /usr/lib64/qt6/qml driver.qml
```

Result (`qml: PROBE {...}`; no QML error, warning or binding loop in the log):

| Check | Observed |
|---|---|
| The page instantiates and asks once | `reloads` 1 after `Component.onCompleted` |
| `wantedHeight` is a real height | 614 px with the snapshot |
| The section counts | today 2, mail 3, jobs 4, goals 2, deadlines 3 |
| Folding Goals | `wantedHeight` 545; `daemon.labFolded.goals === true` |
| A page switch keeps the fold | Loader deactivated and activated: the new page has `folded.goals === true` |
| Unreachable (`reachable: false`) | still draws the last sections, `reachable` false, 591 px |
| A snapshot with no sections | all five helpers are `null` and every count is -1 |
| `labState: "absent"` | page stays up, 288 px, no section rows |
| Refresh | one more `loadLab()` call |
| Every daemon string is plain | every `PlasmaComponents.Label` in `LabPage.qml` has `textFormat: Text.PlainText`; there is no link handler or Markdown call |

## 2. In the widget, with the requested diffs

A scratch copy of `org.coucou.panel` had the `Daemon.qml` and `main.qml` diffs
from the report applied, with `main.qml`'s startup page forced to `"lab"`
exactly as `page-probe.py` does. It was installed into a throwaway `HOME`,
started with `plasmawindowed` on a private bus against the mock's `calm`
scenario:

```sh
dbus-run-session -- /usr/bin/python3 /tmp/opencode/labui/widgetcheck.py
```

What this exercises: the header's `NavButton` (`mark: "lab"`), the `labLoader`
and its `LabPage` component, and `Daemon.loadLab()` with `applyLab()`. The page
opened, `loadLab()` ran (the daemon note `{"ev":"lab","reachable":false}`), and
there was no QML error, warning or binding loop in the viewer log.

One mock quirk decides what this run could not show: although the mock has no
`Lab1` handler, its dispatch falls back to `h_Snapshot`, so `Lab1.Snapshot`
answers with the *sessions* snapshot instead of an error. The page therefore
renders the "no sections" states — a useful check that a snapshot of entirely
the wrong shape raises no QML error — but the absent-interface path is not
reached against the mock. That path is covered by the stub's
`labState: "absent"` case above, and by the existing `isUnknownInterface`
branch in `Daemon.loadLab()`.

## What this does not cover

- **No live dashboard.** The daemon's own `lab` tests cover the HTTP path and
  the field mapping; this page only consumes the contract's JSON, which the
  stub reproduces.
- **No eye check.** The window was offscreen: heights and structure were
  checked, not the painted result. `spectacle` needs the desktop portal, which
  a private test bus does not have (the same limit the widget README records).
- **No clicking.** The driver calls `toggle()` and `refresh()` directly; a real
  header tap is a `TapHandler` with no other condition, and the page was not
  driven through an injected click (input injection into the user's session is
  out of bounds).
