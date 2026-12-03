# Work package "widget": the native Plasma widget, against the mock

## You own
`kde/widget/` (create it). Nothing else, except your report
`kde/work/widget.REPORT.md`.

## Context
Read `docs/kde/DESIGN.md` §4, §5.3, §7 and §10a; `kde/dbus/CONTRACT.md`;
`kde/spikes/3-qml-dbus/REPORT.md` (how QML talks D-Bus here: the
`org.kde.plasma.workspace.dbus` module, `new DBus.dbusMessage`, the
`dbus<Member>` property dispatch for signals, `DBusServiceWatcher`, JSON
snapshots); `kde/mock/README.md` (how to run the mock and its scenarios).

Existing QML to learn from and reuse (read-only; copy what you need into your
package): `linux/plasma/org.coucou.lab/contents/ui/` (`LeaderSprite.qml`,
`Companion.qml` draw the FFBE sprite companion and its reactions;
`TodayTab.qml`, `MailTab.qml`), `contents/code/lab.js` (sprite placement,
`frameMs`, `iconPlace`, `MOOGLES`). The current widget wraps a web page; yours
is **pure QML** on Plasma components, no web engine anywhere.

## Build: Plasma 6 applet `org.coucou.panel` in `kde/widget/org.coucou.panel/`

1. **Data layer** (`contents/ui/Daemon.qml` + one shared watcher file): takes a
   Snapshot on load and whenever `org.coucou.Daemon` (re)appears; applies
   `Sessions1.Changed/Removed/TopologyChanged`, `Approvals1.Requested/
   Resolved`, `Daemon1.Reaction`; registers as a presenter
   (`RegisterPresenter("widget")`, `Heartbeat` every 2 s, re-register after a
   restart); shows "Coucou is not running" with a Start button
   (`systemctl --user start coucoud.service` through the plasma5support
   executable engine) when the name is absent. Models: sessions grouped by
   machine → workspace; pending requests.
2. **Panel (compact)**: the companion sprite (Mog by default: unit dir
   `u206003007`, sheets from Mission Control `http://127.0.0.1:8811/static/
   companion/<dir>/manifest.json`, then the tailnet address as the existing
   widget does), a state dot and the count of sessions (or of those waiting).
   Acting out the overall state: working, waiting (alert), done (happy), idle,
   asleep after 10 minutes of nothing.
3. **Popup** (`PlasmaExtras.Representation`, Plasma surface, nothing painted
   over it), with a native header: Home, Chat, Drop, New session; then sound,
   pin, settings. Chat and Drop show a placeholder page saying "Phase 3" for
   now.
   - **Home**: a waiting card on top when a request is pending (below), then
     the sessions tree (machine → workspace → session rows: unit sprite, title,
     harness label, state, last step, a badge when done and unseen); a remote
     machine that is unreachable is shown dimmed with "last seen".
   - **Session detail** (click a row): steps, the screen tail (`ReadScreen`,
     refreshed every 4 s while open, plain text, monospace), reply box
     (`Reply`, submit on Enter), answer keys (↑ ↓ Enter Esc y n, `SendKeys`),
     Focus ("Open in herdr"), diffs list. Opening a done session calls
     `MarkSeen`.
   - **New session**: harness picker (from `Harnesses1.List`), machine,
     workspace, project folder, prompt → `Launch`.
4. **Approval card** (the most important piece; follow the contract exactly):
   on `Requested`, open the popup (`expanded = true`), show the card with the
   harness, session title, tool and the **command verbatim** (selectable,
   monospace, wrapped), Deny and Allow buttons (and "Reply in terminal" when
   `canHandBack`); call `Shown(token, id)` as soon as the card is visible.
   Clicks within 600 ms of the card appearing are ignored. `Decide` carries a
   ClickEvidence from the real mouse event (pointer type, ms since shown,
   position). Questions show their options as buttons (multi-select when
   `multiSelect`) and send `Answer`. On `Resolved` from anywhere, the card
   disappears at once. Several pending requests: oldest first, a "1 of 3"
   indicator. Keyboard: Y and N act **only** when the card has keyboard focus
   and more than 600 ms have passed (the old island showed these hints with no
   handler; this one must work or not be shown).
5. **Notifications**: when a request arrives and the popup cannot open, a
   KNotification (`org.kde.notification`) with one action, Open. Never Allow
   or Deny in a notification.
6. **Sounds**: the original Coucou sounds already copied to
   `~/.local/share/coucou-lab/sounds/*.wav` (play with `QtMultimedia`
   `SoundEffect`), for request, done, error, send; a mute toggle in the header
   saved in the widget's config.
7. **Look**: Plasma components and Kirigami only; colours from
   `Kirigami.Theme`; no hard-coded colours except the state dots (which use
   `Kirigami.Theme.positiveTextColor`, `neutralTextColor`,
   `negativeTextColor`). Popup about 42 × 44 grid units, resizable.
   English strings through `i18n()`.

## How to run (never on the user's panel)

```sh
dbus-run-session -- sh -c '
  /usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval &
  kpackagetool6 --type Plasma/Applet --upgrade kde/widget/org.coucou.panel 2>/dev/null ||
    kpackagetool6 --type Plasma/Applet --install kde/widget/org.coucou.panel
  QT_FORCE_STDERR_LOGGING=1 timeout 60 plasmawindowed org.coucou.panel'
```

(A private bus keeps the mock away from any real daemon.) Each windowed run
opens a window on the user's screen: keep runs short. Remove the package at the
end (`kpackagetool6 --type Plasma/Applet --remove org.coucou.panel`). Do not
add it to the panel and do not restart `plasmashell`. You may take screenshots
of **your own window only** with `spectacle -b -n -a -o <file>` right after
focusing it, to check the look; keep them out of the report folder if they
show anything but your widget.

## Tests
- `/usr/lib64/qt6/bin/qmllint` clean on every file.
- Pure logic (grouping, card queue, click guard, state → mood) in a `.js` file
  with a Node test (`node --test`), like `windows/tests/plasmoid.test.mjs` does
  for `lab.js`.
- A scripted run against each mock scenario (`calm`, `busy`, `approval`,
  `question`, `burst`, `restart`) with the mock's own presenter helper **not**
  running, checking from the mock's stderr log that the widget registered,
  heartbeats, called `Shown` within 800 ms of each request, and recovered after
  `restart`. Decisions in tests come from **outside** the widget: call the
  mock's `Decide` with `gdbus` (caller check off) using the widget's presenter
  token from the mock log, and check that the card closes on `Resolved`. The
  widget must contain **no** code path that decides without a real click: no
  test switch, no environment variable, no timer.

## Done when
qmllint clean, Node tests pass, every scenario runs with no QML errors in the
log, the approval flow works end to end against the mock (Shown < 800 ms,
600 ms guard, Resolved closes the card), and the report shows the evidence.
