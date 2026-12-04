# Work package: labui (the Mission Control page of the widget)

Rules: `kde/work/README.md` (read it first; it binds you). Main checkout, only
the files under "You own". English only.

## Goal

`org.coucou.Lab1` exists (`kde/dbus/CONTRACT.md` "Added in 1.7: Mission
Control", `kde/work/lab.REPORT.md`, `kde/daemon/src/lab/`): `Snapshot()` and
`Changed(json)` give the user's dashboard sections (mail, calendar, jobs,
goals, deadlines) as untrusted plain text. Build the widget page that shows
them.

- `contents/ui/LabPage.qml`: one page in the popup's visual language (read
  `HomePage.qml`, `SessionDetail.qml`, `FFWindow.qml`, `NewSessionPage.qml`'s
  `Step` and `Choice` components, and reuse `Actor.qml` for the companion if it
  helps). Sections, each folded or open (remembered while the popup lives):
  **Today** (the next calendar items, with times and places), **Mail** (unread
  count, the newest items: sender, subject, when), **Jobs** (per cluster: how
  many run, wait, failed; then the jobs with name, state, elapsed; failed ones
  marked), **Goals** (title and a progress bar), **Deadlines** (title, days
  left; amber under 7 days, red under 2). Empty and unreachable states in
  words ("Mission Control does not answer", with when it last did). Every
  string from the daemon is shown with `textFormat: Text.PlainText`, never as
  rich text, and never becomes a link.
- The page says how tall it wants to be: `readonly property real wantedHeight`
  (see how `ChatPage.qml` and `DropSheet.qml` do it).
- It takes `daemon` (the widget's `Daemon.qml` object) and reads
  `daemon.lab` (the parsed snapshot object or null) and calls
  `daemon.loadLab()`; neither exists yet, they are in a file you do not own:
  give the exact code for `Daemon.qml` (a `lab` property, `loadLab()`,
  `applyLab(json)`, a `Watcher` for `org.coucou.Lab1` like the `usageWatch`
  one) in your report. The daemon only polls while a UI asked in the last five
  minutes, so the page calls `loadLab()` when it becomes visible and every 60 s
  while visible.
- `contents/code/lab.js` (`.pragma library`): pure helpers (grouping jobs per
  cluster and counting states, deadline tone, "in 3 h" / "tomorrow 09:00"
  labels from the fields the daemon gives, capping lists) with
  `kde/widget/tests/lab.test.mjs`.
- A header button: `NavButton.qml` draws marks by name; add a mark `"lab"` (a
  small tower or flag with a star; same 24-unit canvas and stroke style as the
  others). `NavButton.qml` is yours for that one addition. The lines for
  `main.qml` (the button, the page loader with its `Component`, the page name
  `"lab"`) are not yours: give the exact diff.

Test against the mock is not possible (the mock has no Lab1): write
`kde/widget/tests/lab-probe.md` saying how you checked, and check the page in
a plain `qml-qt6` window with a stub `daemon` object holding synthetic data
(as `kde/work/hookspage.REPORT.md` describes for its page). Lint with
`/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml <file>` (no warnings); run
`node --test kde/widget/tests/*.test.mjs`.

## You own

`contents/ui/LabPage.qml`, `contents/code/lab.js`,
`kde/widget/tests/lab.test.mjs`, `kde/widget/tests/lab-probe.md`, and the one
new mark in `contents/ui/NavButton.qml`.

## Report

`kde/work/labui.REPORT.md`, as README rule 9 says.
