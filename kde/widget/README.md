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
| `contents/config/main.xml` | two widget options: `muted` (default **true**) and `pinned` |
| `contents/ui/main.qml` | the panel (companion, dot, count) and the popup (header, pages) |
| `contents/ui/Daemon.qml` | the data layer: snapshot, signals, presenter, actions |
| `contents/ui/Watcher.qml` | the one `DBus.SignalWatcher` subclass (see below) |
| `contents/ui/ApprovalCard.qml` | the card: verbatim command, questions, 600 ms guard, evidence |
| `contents/ui/CardButton.qml` | a button that reports the real pointer and position |
| `contents/ui/HomePage.qml` | machine → workspace → session tree |
| `contents/ui/SessionDetail.qml` | steps, screen tail (4 s), reply, answer keys, diffs |
| `contents/ui/NewSessionPage.qml` | harness/machine/workspace/project/folder/prompt → Launch |
| `contents/ui/PlaceholderPage.qml` | Chat and Drop, "Phase 3" |
| `contents/ui/Companion.qml`, `LeaderSprite.qml` | the FFBE sprite and its reactions |
| `contents/ui/Units.qml` | fetches sheets from Mission Control at run time |
| `contents/ui/StateDot.qml` | the only fixed palette: four Kirigami theme names |
| `contents/ui/Sounds.qml` | the four `coucou-lab` sounds, honouring `muted` |
| `contents/code/logic.js` | grouping, queue order, guard, evidence, sprite maths |
| `coucou-panel.notifyrc` | the KNotification event (must be installed, see below) |
| `../tests/logic.test.mjs` | `node --test` for `logic.js` |
| `../tests/run-scenario.py`, `scenarios.sh` | scripted runs against the mock |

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

# the pure half
node --test kde/widget/tests/logic.test.mjs

# the card's last inch: a real mouse click, off screen (needs PySide6;
# on this machine /usr/bin/python3 has it, the miniforge python3 does not)
/usr/bin/python3 kde/widget/tests/card-click.py

# the widget against every mock scenario, each on its own private bus
kde/widget/tests/scenarios.sh /tmp/opencode/coucou-widget-tests
```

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
- **Screenshots** were not possible: `spectacle` needs the desktop portal, which
  a private test bus does not have, and capturing the user's screen was not
  acceptable. The look was checked structurally (which items exist, sizes from
  the logs, no QML warnings), not by eye.
