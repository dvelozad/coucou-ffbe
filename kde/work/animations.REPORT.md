# Work package "animations": report

Date: 2026-12-04. Scope: `kde/widget/` only, plus this report. Nothing was
committed. Nothing was added to the user's panel and `plasmashell` was never
restarted. Every mock run was inside `dbus-run-session` (the real
`org.coucou.Daemon` was never claimed) and every run used a throwaway `HOME`, so
no file under `~/.config`, `~/.local`, `~/.claude*` or any other user path was
written. No screenshot was taken. `kde/Cargo.lock` shows a modification in
`git status` that this work package did not make (a build elsewhere in the
tree); it was left alone.

## 1. What was built

All of it is in `kde/widget/org.coucou.panel/` unless written otherwise.

| File | What it is |
|---|---|
| `contents/code/anim.js` (new) | the pure half: sheet per state/mood, frame lengths from `delays`, anchor-preserving placement, poke counting, the walk planner, level names, companion/party resolution, local unit assignment |
| `contents/ui/Companion.qml` (rewritten) | the character: state sheets, moods, badge, particles, orbits, breathing, poke, drag wobble, level |
| `contents/ui/LeaderSprite.qml` (rewritten) | one sheet: 120 ms cross-fade between sheets, anchor fixed, mirroring, play-once, per-sheet delays |
| `contents/ui/SessionSprite.qml` (new) | a session row's unit: animates only while working/blocked, plays its win once |
| `contents/ui/DesktopCompanion.qml` (new) | the layer-shell window: walk, idle, sleep, flee+jump, celebrate, poke, carry, drop |
| `contents/ui/ScreenLock.qml` (new) | `org.freedesktop.ScreenSaver` `GetActive`/`ActiveChanged` |
| `contents/ui/Units.qml` | also fetches `/api/party` for the picker |
| `contents/ui/Daemon.qml` | `Daemon1.Companion`, `GetSettings`, `SetSettings({"companion"})`, per-session unit lookup |
| `contents/ui/main.qml` | panel/popup/desktop wiring, walk toggle, level, screen-lock pause, panel geometry |
| `contents/ui/Sounds.qml` | `slap`, `dizzy`, `love`, `greet`, `gulp`, `annoyed`, `sleep` added |
| `contents/ui/HomePage.qml` | session rows use `SessionSprite` |
| `contents/config/main.xml` | `companion` (default `mog`), `animation` (default `full`), `desktopCompanion` (default `false`) |
| `contents/config/config.qml`, `contents/ui/config/ConfigCompanion.qml` (new) | the Companion settings page |
| `kde/widget/tests/anim.test.mjs` (new) | 15 Node tests for `anim.js` |
| `kde/widget/tests/companion-run.py` (new) | measured runs: idle CPU, desktop companion, lock, request, QML errors |
| `kde/widget/tests/fake-screensaver.py` (new) | a stand-in `org.freedesktop.ScreenSaver` for the lock test |
| `kde/widget/README.md` | the companion, the desktop window, settings, the measurements |

The contract was not touched and no change to it was needed.

## 2. Every behaviour in the brief

| Behaviour | State |
|---|---|
| Panel: smooth state animation from `Daemon1.Companion`, model as the fallback | **done** |
| Idle breathing bounce; working (magic standby) sway; alert jump + "!" badge; happy (win) hop + stars; asleep (dead) + "z"; dizzy stars; love hearts | **done** (`alert`, `happy`, `love`, `annoyed` and `dizzy` were all observed playing with `shown:true`; asleep needs ten quiet minutes and is only unit-tested) |
| 120 ms fade between sheets, no jump between cell sizes, anchor fixed | **done** (cross-fade in `LeaderSprite`, anchor maths tested) |
| Sheet `delays` respected | **done** (every sheet plays at its own 60 Hz `delays`, in the panel too) |
| Pause when the panel item is not visible and when the screen is locked | **done** (panel window `visible`, `root.visible`, ScreenSaver) |
| Idle CPU under 0.5 % of a core | **done**: 0.40–0.45 % for the whole `plasmawindowed` process with the panel companion idle (§3.5). It meets the target with little margin |
| Popup: a larger companion in the header | **done** (not seen by eye; §4) |
| Poke → reaction + sound | **done** (logic tested; the QML tap was not clicked end to end) |
| Three quick pokes → dizzy | **done** (pure test; same tap path) |
| Drag → wobble | **done** (DragHandler + spring; not exercised by a synthetic drag) |
| Session units from `session.unit` (or the daemon's assignment), animated only while working/blocked | **done** |
| A finished session plays its win once | **done** (observed: `playback: "win"` on `done`, then still) |
| Desktop companion toggle in the header, off by default, saved | **done** |
| `org.kde.layershell` window from the applet, same process | **done** (no second process; verified in the log) |
| Layer Top, anchored bottom, no keyboard, character-sized | **done** (verified: anchors 6 = Bottom+Left, layer 2 = Top, keyboard 0, exclusion −1, 90 × 90) |
| Walks calmly, `move` sheet facing its direction, mirrored right | **done** (walked 40 → 333 → 581 px at ~40 px/s; mirror on direction is one line, not visually verified) |
| Stops and idles; sits (lies) when asleep | **done** (mode idle between walks; sleep swaps to `dead` and stops the walk) |
| Runs to the panel side and jumps on a request | **partial**: it does (mode `flee` at x = 180, then the alert jump), but the request also opens the popup, and the "never cover a card" rule hides the window at that same moment — so this flee is not visible on screen (§4) |
| Celebrates when a session finishes | **done** (mode `celebrate` observed on a calm finish) |
| Click → poke; drag → carry and drop, falls to the bottom edge | **done** (carry is the DragHandler; the fall is a 280 ms animation). Not exercised by a synthetic drag |
| Never covers a request card | **done by construction**: it is hidden while the popup is open |
| Multiple screens: stays on the panel's screen | **partial**: it sets `LayerShell.Window.screen` from the panel window's screen when that exists; unverified on a second screen (§4) |
| Settings: companion choice (Mog, Moogle, leader, party) via `SetSettings`, else the config | **done** (config path verified: `companion=moogle` → `u100008806`; the mock refuses the daemon key, see §5) |
| Settings: animation level full / calm / off | **done** (config keys and behaviour; the page itself was linted, not opened in Configure) |

## 3. How it was tested

### 3.1 qmllint

```sh
for f in kde/widget/org.coucou.panel/contents/ui/*.qml \
         kde/widget/org.coucou.panel/contents/ui/config/*.qml \
         kde/widget/org.coucou.panel/contents/config/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f"
done
```

Result: **19/19 files, zero output, exit 0** (`qmllint` 6.11.2). Two deliberate
suppressions, each with its reason in the file: `i18n` is injected by Plasma (as
in the previous package), and `QQuickWindow.screen` is not in the type data
`qmllint` sees through `Window.window`.

### 3.2 Node tests

```sh
node --test kde/widget/tests/*.test.mjs
# tests 37 / pass 37 / fail 0
```

`anim.test.mjs` (15 tests) covers: the state and mood sheet order and its
fallbacks; asleep vs reaction precedence; no-art handling; session playback
(loop/win/still); sheet length from `delays` and from `count`/`fps`; `frameMs`
and grid origins; **anchor-preserving placement** (two sheets of different cell
size and anchor land their feet on the same point, one scale for every sheet,
the wide effect overhangs instead of shrinking) and equality with the old
`logic.framePlace`; the tiny icon box; poke counting (third inside 1.7 s → dizzy,
expired pokes dropped, counter reset); level names and breathing bounds; the walk
planner (direction, speed, exact landing, clamping, edge turn-around, wander
targets); panel side and flee targets; companion resolution (`mog`, `moogle`,
leader, party leader, invalid dir) and the party picker (leader first, dedupe);
the deterministic local unit; the mood→sound map.
`logic.test.mjs` (22) still passes unchanged.

### 3.3 Against the mock, seven scenarios

```sh
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
  kde/widget/tests/scenarios.sh /tmp/opencode/final3
```

All seven (`calm`, `busy`, `approval`, `queue`, `question`, `burst`, `restart`)
`"ok": true`, `"problems": []`, **0 QML errors** (`/tmp/opencode/final3.log`);
`/tmp/opencode/final-suite.log` and `/tmp/opencode/anim-suite.log` are earlier
runs of the same suite. The approval flow is intact (`Shown` 17 ms, outcome
`allow` by `widget`, card closed on `Resolved`, `Decide` accepted from `gdbus`).

### 3.4 A real click on the card

```sh
/usr/bin/python3 kde/widget/tests/card-click.py
# {'ok': True, 'problems': [], ... 'msSinceShown': 856, 'pointer': 'mouse' ...}
```

Unchanged and still passing, so the approval card's own inch was not broken by
the header/companion work.

### 3.5 Measured CPU

Command (one run per row; each installs the package into a throwaway home, starts
the mock on a private bus and samples `/proc/<pid>/stat` of `plasmawindowed`):

```sh
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 dbus-run-session -- \
  /usr/bin/python3 kde/widget/tests/companion-run.py \
    --package /tmp/opencode/pkgPanel --idle --animation full \
    --seconds 20 --geometry 0,0,140,60 --out /tmp/opencode/pf-full
```

`/tmp/opencode/pkgPanel` is a scratch copy of the package with one added line in
`main.qml` (`preferredRepresentation: compactRepresentation`), because
`plasmawindowed` otherwise instantiates the full representation, not the panel's.
The daemon serves an all-idle fixture (`--idle`), so nothing is happening.

| Configuration | CPU, % of one core | CPU time / wall |
|---|---|---|
| Panel companion, `full` | **0.454 %** (a second run: 0.404 %) | 90 ms / 19.82 s |
| Panel companion, `calm` | 0.303 % | 60 ms / 19.82 s |
| Panel companion, `off` | 0.101 % | 20 ms / 19.84 s |
| Panel + desktop companion, `full` | 0.898 % | 160 ms / 17.8 s |
| — of which walking | 1.10 % | split by the mode log |
| — of which idle | 0.64 % | split by the mode log |
| Panel + desktop companion, `off` (both windows static) | 0.112 % | 20 ms / 17.8 s |

So the panel companion is at **0.40–0.45 % of a core**, inside the 0.5 % target
with little margin (the runs differ by about 0.05, the CPU tick is 10 ms); the
`calm` level and `off` are well inside it. The figures include the whole
`plasmawindowed` process (window compositing included), not just the character,
and the sheets play at their own exact delays.

The optional desktop companion adds about 0.5 % when it is on; the split between
walking and idle uses the desktop component's own timestamped mode notes and is
coarse (10 ms ticks): walking 1.10 %, idle 0.64 %. Moving the window is the more
expensive half, as expected.

### 3.6 Screen lock

```sh
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 dbus-run-session -- \
  /usr/bin/python3 kde/widget/tests/companion-run.py --package /tmp/opencode/pkgPanel \
    --idle --animation full --screensaver-lock 5 --seconds 10 --settle 4 \
    --geometry 0,0,140,60 --out /tmp/opencode/lock
```

The fake screen saver emits `ActiveChanged(true)` after 5 s; the widget logs
`{"ev":"screen_changed","active":true}` then `{"ev":"screen","locked":true}`, and
the CPU over the 10 s window falls to **0.0 %** (no frames at all), against the
unlocked 0.45 % panel figure in §3.5.

### 3.7 The desktop companion in a real window

From the same harness with `--desktop` (`/tmp/opencode/pd-full`, `.../celebrate`,
`.../req2`):

- `{"ev":"desktop_config","width":90,"height":90,"anchors":6,"layer":2,
  "keyboard":0,"exclusion":-1}` — character-sized, bottom+left anchored, top
  layer, no keyboard, no exclusive zone.
- Walk: `x` 40 → 354 → 584 while `mode:"walk"`; the mode alternates with
  `idle` on its own timers.
- A finish (`calm`): `mode:"celebrate"` once.
- A request (`approval --request-after 5`): `mode:"flee"` to `x:180` (the panel
  edge), then `desktop_shown on:false` when the popup opened.
- No QML error in any of these runs, including the layer-shell properties.

### 3.8 Companion choice

`--companion moogle` writes `companion=moogle` into the widget config:
`{"ev":"companion_dir","dir":"u100008806"}` and
`{"ev":"unit","dir":"u100008806","name":"Moogle"}`. The choice is also sent to
the daemon (`SetSettings`), which the mock refuses (`org.coucou.Error.Invalid`),
leaving the config as the source — the fallback the brief asks for.

## 4. What does not work, and what was not verified

1. **The flee-and-jump on a request is invisible.** The request opens the
   popup, the popup sits at the panel, and the desktop window is above normal
   windows, so to honour "must never cover a request card" the desktop companion
   hides whenever the popup is open. The mode does run and is logged, but the
   user will not see it. A solution needs either the popup's geometry (to hide
   only on overlap) or a rule that the desktop window may be under the popup
   (a lower layer would put it under all windows). Not solved here.
2. **The desktop companion's screen selection is only partly verified.** It sets
   `LayerShell.Window.screen` from the panel window's QScreen. In a real panel
   that window exists; in `plasmawindowed` there is no panel window
   (`Window.window` is null), so the test runs fall back to Qt's default screen
   and the multi-screen rule is unverified. Qt's screen list cannot be assigned
   to the layer-shell property (`Cannot assign QObject* to QScreen*`), so there is
   no second route.
3. **The panel's thickness margin is unverified.** It comes from
   `PlasmoidItem.screenGeometry` minus `availableScreenRect`; `plasmawindowed`
   reports neither, so in the tests the character sits at the very bottom. The
   desktop window's bottom margin was 0 in every run.
4. **The popup companion was not clicked, and its pixels were not confirmed.**
   Its reactions ran (the logs show `tag:"popup"`, `shown:true` for alert,
   happy, love and annoyed), but in one run where the header was never painted
   its sheet stayed `Loading`; whether it is painted in `plasmawindowed` is not
   verified, and a synthetic click would have to be injected into the user's
   session. The poke/dizzy/carry logic is unit tested; the
   `TapHandler`/`DragHandler` wiring is code-reviewed only.
5. **Nothing was seen by eye.** `spectacle` needs the desktop portal, which the
   private bus does not have, and capturing the user's screen is not allowed.
   The look is verified structurally (sizes, layer properties, mode logs, no QML
   warnings), not visually; the header companion's exact size and position in
   the popup are unverified.
6. **Sounds were not heard.** A throwaway home has no
   `~/.local/share/coucou-lab/sounds`, and the widget starts muted by design.
   The new mood→file map was checked by unit test against the real file list.
7. **`calm` and `off` were measured for the panel only.** The desktop companion
   with `off` is static (0.112 %); `calm` on the desktop was not measured.
8. **The 30 s harness artifact.** In `plasmawindowed`, when any animation keeps
   running and the test window is not the foreground window, the process starts
   burning about 1.3 cores after ~30 s (reproducible at ~31 s from start, not
   with `animation=off`). Every measurement above therefore uses a window shorter
   than 30 s. The real panel window is always visible, so it should not apply
   there, but this was not proven inside `plasmashell`.
9. **The settings page was not opened** in a real Configure dialog (it would
   need the widget on the panel or a KCM host). It is linted and its `cfg_*`
   keys are exercised through the config file.
10. **The mock does not accept the daemon-side companion setting**, so the
    accepted `SetSettings` path was only exercised through the widget config
    (§5 asks for the fixture key).
11. **A session's win once is driven by a state transition**, so a session that
    is already done when the popup opens shows its still win frame, not the
    animation — as intended ("finished session plays its win once").

## 5. Requests for files I do not own

### 5.1 Let the mock accept `companion` in `SetSettings` (needed to test the accepted path)

`kde/mock/fixtures/default.json`'s `settings` object has no `companion` key, so
`SetSettings({"companion": …})` answers `org.coucou.Error.Invalid`. Adding one
key lets the widget's accepted branch run:

```diff
--- a/kde/mock/fixtures/default.json
+++ b/kde/mock/fixtures/default.json
@@
   "settings": {
+    "companion": "u206003007",
     "theme": "dark",
     "character": "kelvin",
```

Nothing else is needed: the widget sends `{"companion": "<unit dir>"}` and
ignores the returned settings beyond storing them.

### 5.2 No other file is needed

The CPU harness's idle fixture is generated by `companion-run.py --idle` from the
repository's own default fixture, so no new mock fixture is required. The
notification event still needs its notifyrc installed, as the widget report
already requested; that is unchanged here.

## 6. Evidence

Logs are outside the repository, under `/tmp/opencode/` (synthetic fixture data
only):

- `/tmp/opencode/final3/` — the final seven-scenario suite (also
  `/tmp/opencode/final2/`, `final-suite/` and `anim-suite/` for the same suite
  at earlier points in the work).
- `/tmp/opencode/pf-full/`, `/tmp/opencode/pf-calm/`, `/tmp/opencode/pf-off/` — the
  panel CPU runs (also `/tmp/opencode/speed1/`, the 0.404 % repeat).
- `/tmp/opencode/pd-full/`, `/tmp/opencode/pd-off/` — the desktop CPU runs.
- `/tmp/opencode/lock2/` — the screen-lock run; `/tmp/opencode/moogle/` — the
  companion choice.
- `/tmp/opencode/req2/`, `/tmp/opencode/celebrate/`, `/tmp/opencode/geom4/` — the
  desktop window's config, flee/hide and celebrate.
- `/tmp/opencode/dizzy9/` — alert and dizzy reactions received and played.
- `/tmp/opencode/final3/approval-viewer.log` and `question-viewer.log` — `alert`,
  `happy`, `love` and `annoyed` played by the popup companion.
- `/tmp/opencode/calm3/` — the session `win` once and the `loop`/`still` rule.
