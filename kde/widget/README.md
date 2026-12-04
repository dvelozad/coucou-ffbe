# `org.coucou.panel`: the native Plasma widget

Phase 2's widget: pure QML on Plasma components and Kirigami, no web engine
anywhere. It shows the companion, the sessions tree and the approval cards, and
it talks to `coucoud` only through the frozen contract in `kde/dbus/`.

The widget is thin on purpose: it keeps no state of its own beyond what the
daemon last sent, and it cannot answer an approval except through a real click
on a card (or the card's focused Y/N keys).

## The package

| Path | What it is |
|---|---|
| `org.coucou.panel/metadata.json` | the applet (`org.coucou.panel`, Plasma 6) |
| `contents/config/main.xml` | widget options: `muted` (default **true**), `pinned`, `companion`, `animation`, `desktopCompanion` |
| `contents/config/config.qml`, `contents/ui/config/ConfigCompanion.qml` | the Companion settings page |
| `contents/ui/main.qml` | the panel (companion, dot, count) and the popup (header, pages) |
| `contents/ui/Daemon.qml` | the data layer: snapshot, signals, presenter, actions |
| `contents/ui/Watcher.qml` | the one `DBus.SignalWatcher` subclass (see below) |
| `contents/ui/ApprovalCard.qml` | the card: verbatim command, questions, 600 ms guard, evidence |
| `contents/ui/CardButton.qml` | a button that reports the real pointer and position |
| `contents/ui/HomePage.qml` | machine → workspace → session tree |
| `contents/ui/SessionDetail.qml` | steps, screen tail (4 s), reply, answer keys, diffs |
| `contents/ui/NewSessionPage.qml` | harness/machine/workspace/project/folder/prompt → Launch |
| `contents/ui/PlaceholderPage.qml` | Chat and Drop, "Phase 3" |
| `contents/ui/Companion.qml`, `LeaderSprite.qml` | the FFBE sprite, its reactions, fade and anchor |
| `contents/ui/SessionSprite.qml` | a session row's unit, animated only while it works |
| `contents/ui/DesktopCompanion.qml` | the layer-shell companion that walks on the desktop |
| `contents/ui/ScreenLock.qml` | pauses every animation while the screen is locked |
| `contents/ui/Units.qml` | fetches sheets (and the party) from Mission Control at run time |
| `contents/ui/StateDot.qml` | the only fixed palette: four Kirigami theme names |
| `contents/ui/Sounds.qml` | the four `coucou-lab` sounds, honouring `muted` |
| `contents/code/logic.js` | grouping, queue order, guard, evidence, sprite maths |
| `contents/code/anim.js` | sheet choice, frame placement, pokes, the walk planner, settings names |
| `coucou-panel.notifyrc` | the KNotification event (must be installed, see below) |
| `../tests/logic.test.mjs`, `anim.test.mjs` | `node --test` for the two pure modules |
| `../tests/run-scenario.py`, `scenarios.sh` | scripted runs against the mock |
| `../tests/companion-run.py` | a measured run: idle CPU, desktop companion, QML errors |

## What the data layer does

- A `DBusServiceWatcher` on `org.coucou.Daemon`: on every appearance it takes a
  `Snapshot`, asks `Harnesses1.List`, and registers as the presenter `widget`;
  on disappearance it clears the model and says "Coucou is not running".
- `Heartbeat` every 2 s with the token. A `Stale` heartbeat means the daemon was
  replaced: the widget takes a new token and a new snapshot immediately.
- Applies `Sessions1.Changed/Removed/TopologyChanged`, `Approvals1.Requested/
  Resolved` and `Daemon1.Reaction`. JSON is parsed inside `try`/`catch`; a
  snapshot whose contract major is not 1 is refused with a message, not guessed.
- Counts are refreshed on every change; the grouped tree is only built while the
  popup shows it (a 200-session burst stays cheap).

### The signal API workaround

`org.kde.plasma.workspace.dbus` has no QML signal handlers: it dispatches a
D-Bus signal `Changed` to a property named `dbusChanged` on the watcher. Property
names cannot be added to an instance, so `Watcher.qml` declares one property per
member the widget needs and re-emits ordinary QML signals. This is the same
finding as spike 3; re-test that file on Plasma upgrades (it is the only place
that relies on an undocumented API).

## The companion

The character is a sprite unit from Mission Control, fetched at run time (no art
ships). Its state picks the sheet, and the original's motion plays on top of it:

| State | Sheet | Motion |
|---|---|---|
| idle | `idle` | breathing bounce (and the unit's own idle strip) |
| working | `magic_standby` (else `magic_atk`, `standby`) | a slow sway |
| blocked | `standby` | a hop on arrival, and a "!" badge while it waits |
| done | `win` | a hop and stars |
| error | `dying`/`dead` | a squash |
| asleep (10 quiet minutes) | `dead` | slower breathing and "z" particles |

`Daemon1.Reaction` adds the transient moods: `alert` jumps, `happy` wins,
`love` throws hearts, `dizzy` rolls with orbiting stars, `gulp` and `annoyed`
squash. A sheet change fades over 120 ms; every sheet is drawn at the idle
frame's scale with its anchor fixed, so a wide effect never resizes the
character. Frame lengths are the sheet's own 60 Hz `delays`; `count`/`fps` is the
fallback.

The overall state comes from `Daemon1.Companion` when it answers and from the
model otherwise. `done` and `error` always come from the model: the Companion
shape has only three states. The state dot and counts are unchanged.

All animation stops when the panel item is not on screen (the panel window is
hidden), when the screen is locked (`org.freedesktop.ScreenSaver` `GetActive` /
`ActiveChanged`), and when the animation level is `off`. Breathing is driven by
the sheet's own frame changes (one repaint per frame), and the panel's idle
companion was measured at 0.4 % of a core with the sheets at their exact
delays.

### The popup companion and pokes

The popup's header holds a larger companion. A left click pokes it (squash,
`annoyed` face, the `slap` sound); three pokes inside 1.7 s make it dizzy
(`dizzy` sound). Dragging it tilts it and it wobbles back on release.

### Session units

Every session row draws its unit (the daemon's assignment from
`Companion.units` first, then the session's `unit`). A row animates only while
that session is working or blocked; a session that finishes plays its `win` once
and then holds the last frame. Idle and finished rows are still.

### Walking on the desktop

"Walk on the desktop" in the popup header (off by default, saved as
`desktopCompanion`) creates a layer-shell window **from this same process**:
layer Top, anchored bottom-left, no keyboard, no exclusive zone, only as large as
the character, on the panel's screen. It walks the bottom edge (the `move` sheet,
mirrored when walking right) at 22–40 px/s, stops to idle, lies down when asleep,
runs to the panel's edge and jumps when a request arrives, and celebrates a
finish. A click pokes it; dragging carries it and it falls back to the bottom
edge where released. It hides itself while the popup is open, so it can never
cover a request card, and it keeps the panel's thickness as a bottom margin so it
does not sit on the panel.

### Settings

The Companion page offers Mog, the classic Moogle, the Mission Control leader
and (once the dashboard answers) every party member, plus the animation level
`full` / `calm` / `off`. The choice is written to the widget config and sent to
the daemon as `SetSettings({"companion": dir})`; a daemon that refuses the key
(the mock does) leaves the widget config as the source.

## Approvals

- Every pending request gets its **own card**, all visible at once, oldest
  first, each showing "1 of 3", "2 of 3"… This is not cosmetic: `coucoud`
  expects `Shown` for each request within 800 ms, so a single card for the queue
  sends the second request back to the terminal (observed against the mock, then
  fixed). Each card calls `Shown(token, id)` when it becomes visible.
- No `Decide`/`Answer` is sent until 600 ms have passed since the card became
  visible. The buttons are disabled until then, and `perform()` checks the same
  guard again; an early click is ignored and logged (`card_ignored`).
- `Decide`/`Answer` carry a `ClickEvidence` built from the real click:
  `TapHandler` gives the pointer type (`mouse`/`touch`/`pen`) and the scene
  position; a keyboard decision reports `keyboard` with (0,0).
- `Resolved` from any surface removes the request from the model, so the card
  disappears at once.
- Questions list their options as buttons; multi-select ones toggle, and
  `Answer` needs every question answered. Answers are `{question: label}`; a
  multi-select answer joins the chosen labels with ", ".
- Y and N act only when that card holds the keyboard focus (only the oldest
  card asks for it) and the 600 ms guard is over. The hint is shown only under
  the same conditions, so it is never a promise the widget cannot keep.
- The card shows the harness, the session title, the tool and the command
  verbatim in a selectable, wrapping monospace box; "Reply in terminal" appears
  when the request has `canHandBack`.
- When a request arrives and the popup cannot open, a `Notification`
  (`org.kde.notification`) with a single **Open** action is sent. Allow and Deny
  do not exist in a notification.

## Running it without touching the panel

`plasmawindowed` with a private bus and a throwaway home: the mock owns
`org.coucou.Daemon` only inside that bus, and nothing is written under the
user's `~/.config` or `~/.local`.

```sh
T=$(mktemp -d); mkdir -p "$T/config" "$T/share" "$T/cache" "$T/state"
export HOME="$T" XDG_CONFIG_HOME="$T/config" XDG_DATA_HOME="$T/share" \
       XDG_CACHE_HOME="$T/cache" XDG_STATE_HOME="$T/state"
kpackagetool6 --type Plasma/Applet --install kde/widget/org.coucou.panel

dbus-run-session -- sh -c '
  /usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval --request-after 5 &
  QT_FORCE_STDERR_LOGGING=1 timeout 20 plasmawindowed org.coucou.panel
'
```

(Those exports affect the shell you run them in; wrap them in a subshell if you
prefer. `WAYLAND_DISPLAY`/`DISPLAY` must stay the real session's.)

Remove the throwaway home afterwards; the package was never installed for the
real user.

## Tests

```sh
# every QML file, with the system QML modules
for f in kde/widget/org.coucou.panel/contents/ui/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f" || echo "FAIL $f"
done

# the pure halves
node --test kde/widget/tests/*.test.mjs

# the card's last inch: a real mouse click, off screen (needs PySide6;
# on this machine /usr/bin/python3 has it, the miniforge python3 does not)
/usr/bin/python3 kde/widget/tests/card-click.py

# the widget against every mock scenario, each on its own private bus
kde/widget/tests/scenarios.sh /tmp/opencode/coucou-widget-tests

# a measured run (idle CPU, the desktop companion), on a private bus
XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-0 \
  dbus-run-session -- /usr/bin/python3 kde/widget/tests/companion-run.py \
  --idle --animation full --seconds 20 \
  --geometry 0,0,140,60 --out /tmp/opencode/cpu
```

`companion-run.py --idle` derives an all-idle fixture from the default one, so
"nothing is happening" really means it. It writes `companion=/animation=/desktopCompanion=` into
`$XDG_CONFIG_HOME/plasmawindowedrc` and samples `/proc/<pid>/stat`. To measure
the *panel* companion (plasmawindowed shows the full representation by default)
it installs a scratch copy of the package with one added line,
`preferredRepresentation: compactRepresentation`; pass it with `--package`.

`scenarios.sh` runs `calm`, `busy`, `approval`, `queue` (two requests at once),
`question`, `burst` and `restart`. Each run installs the package into a
throwaway home, starts the mock and `plasmawindowed`, and asserts from the two
stderr logs that the widget registered, heartbeated within 5 s per token, called
`Shown` within 800 ms, recovered after a restart, and produced no QML error.
Decisions always come from outside the widget: `run-scenario.py` reads the
presenter token from the mock's `Heartbeat` log and calls `Decide`/`Answer` with
`gdbus`, then checks that the card leaves the popup on the `Resolved`. The
widget has no test switch, environment variable or timer that decides anything.

The logs are JSON lines: the mock's `MOCK {...}` and the widget's `qml: COUCOU
{...}`. The widget logs ids, kinds, counts, unit directories and durations only,
never a title, a command, a path or terminal text.

`card-click.py` loads `ApprovalCard` in an offscreen window with a fake request
and clicks it with `QTest`: a click 100 ms after the card appears must send
nothing (the guard), a click after 600 ms must send a decision whose evidence
says `pointer: "mouse"` and `msSinceShown` over 600, Deny and Reply in terminal
must fire, and Answer must stay disabled until every question is answered.

Three pieces are not covered by a scenario script and were probed with a scratch
copy of the package (kept out of the tree): the session page (patch `page` to
`"detail"` and `detailId` to a fixture id: the 4 s `ReadScreen` was observed),
the launch form (page `"new"`: `Harnesses1.List` arrives, no QML error), and the
compact panel representation (`preferredRepresentation: compactRepresentation`,
so `plasmawindowed` instantiates it: the Mog sheet loads, no QML error).

## Known limits

- **The notification needs its notifyrc installed.** `coucou-panel.notifyrc`
  must be at `~/.local/share/knotifications6/coucou-panel.notifyrc` (or the
  system equivalent). Without it `KNotification` logs `No event config could be
  found …` and shows nothing; with it the event is delivered (checked with a
  notification daemon on the private bus). Installing it belongs to
  `kde/integration/`.
- **Chat and Drop are placeholders** saying Phase 3, as briefed.
- **Sounds start muted.** The config default is `muted = true`, so a fresh
  widget makes no noise; the header's sound button turns it on. The four WAVs
  are read from `~/.local/share/coucou-lab/sounds`; missing files simply do not
  play.
- **Art is remote.** The sprite sheets come from Mission Control
  (`http://127.0.0.1:8811`, then the tailnet address). If neither answers, there
  is no character; the dot and count still work.
- **The Start button** runs `systemctl --user start coucoud.service`. The unit
  does not exist in the tree yet (Phase 1); until it does, the click reports the
  failure in the popup.
- **The popup's size** is declared as 24–60 grid units with 42 × 44 preferred;
  Plasma decides how large the popup actually is.
- **CPU** was measured in `plasmawindowed`, not inside the user's panel: see
  `kde/work/animations.REPORT.md` for the figures and for the harness artifact
  past ~30 s.
- **Screenshots** were not possible: `spectacle` needs the desktop portal, which
  a private test bus does not have, and capturing the user's screen was not
  acceptable. The look was checked structurally (which items exist, sizes from
  the logs, no QML warnings), not by eye.
