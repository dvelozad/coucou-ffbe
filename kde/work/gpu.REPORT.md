# Work package "gpu": report

Date: 2026-12-05. Scope: `kde/widget/org.coucou.panel/contents/ui/` except
`Actor.qml`, `Companion.qml`, `DesktopCompanion.qml`, `LeaderSprite.qml`,
`SessionSprite.qml`, and `main.qml`'s popup-height glide. Nothing was committed
(no git write command was run). The widget measurements ran with a throwaway
`HOME`, a scratch copy of the package installed as `org.coucou.panel` in that
home, and a mock daemon on a private bus (`dbus-run-session`); the standalone
QML render checks used the session environment but only wrote PNGs under
`/tmp/opencode`. `plasmashell` was never restarted and the user's panel was
never changed. One cleanup mistake did kill the session's `kactivitymanagerd`;
it was restarted (section 4).

`main.qml` also shows one change that is not part of this work: `react()` now
leaves `asleep` alone for the `sleep` mood. That edit arrived in the working
tree from the emotes worker while this package ran (it is not in commit
8be9b5c7); it was left exactly as it was.

## 1. What was built

| File | Change |
|---|---|
| `NavButton.qml` | The seven header marks are now a set of `ShapePath`s in a 24-unit square (one `Shape` per mark, `Shape.CurveRenderer`), replacing the `Canvas`. The press scale is a `ScaleAnimator`. |
| `HomePage.qml` | The machine pointer and the space fold marker are `Shape`s; the fold marker turns with a `RotationAnimator`; the machine tab's press scale is a `ScaleAnimator`; the blinking space edge is an `OpacityAnimator` pair. |
| `SessionDetail.qml` | The back arrow is a `Shape`; three blinking opacities are `OpacityAnimator`s; a finished assistant answer gets `layer.enabled`/`layer.smooth` so its shaped rich text is cached as a texture. |
| `ChatPage.qml` | The send/stop mark is two `Shape`s; the streaming label blinks with `OpacityAnimator`s; the starter-row shift is an `XAnimator`; the press scale is a `ScaleAnimator`; a finished answer's rich text is cached with a layer. |
| `DropSheet.qml` | The dashed landing edge is a `ShapePath` with `strokeStyle: ShapePath.DashLine`, an animated `dashOffset`, and the same 7/5 px pattern (the pattern is in pen widths, so it is divided by the pen); the press scale is a `ScaleAnimator`. |
| `VoicePage.qml` | The microphone mark is a `Shape` (capsule, cradle and stand); the recording pulse uses `ScaleAnimator`/`OpacityAnimator` pairs; the press scale is a `ScaleAnimator`. |
| `BattleStrip.qml` | The ground image and its fall-off gradient are one layered texture (`layer.enabled`/`layer.smooth`); the entrance fade, the foe fade, the hit flash, the floating step's opacity/scale, the status dot and the foe-name fade are Animators; the frame's press scale is a `ScaleAnimator`. An unused PlasmaComponents import was dropped. |
| `LabPage.qml`, `SessionLine.qml`, `NewSessionPage.qml` | The three remaining opacity/scale `Behavior`s are Animators; an unused PlasmaComponents import was dropped from NewSessionPage. |
| `main.qml` | The two drop-strip lights use `OpacityAnimator`; the page-arrival fade (`arrive`) is an `OpacityAnimator`. The glide/letGo/afterResize/frameItem code was not touched. |

All other animations (colours, widths/heights, custom properties driving
transforms: `slide`, `dash`, `knock`, `rise`, `walk`, `nudge`, the companion's
`sy`/`sx`/`turn`/`tilt`) are left as `NumberAnimation`/`ColorAnimation`: an
Animator cannot drive layout or a colour, and those custom properties feed
`Translate`/scale transforms inside layouts, where replacing them would change
how the item is placed.

## 2. Measurements

Method: a scratch copy of the package in a throwaway home, `plasmawindowed`,
the mock daemon, `QSG_RENDER_TIMING=1` and
`QT_LOGGING_RULES="qt.scenegraph.time.*=true"`. After 5 s of settle the harness
marks the byte offset in the log, samples 10 s, and reads only the lines written
in that window. A frame time is the render thread's
`syncAndRender: start, elapsed since last call`; the render loop is Qt's threaded
one (`[render thread …]` lines). Gaps over 100 ms mean nothing asked for a
frame and are counted separately as idle gaps, never in the frame-time
distribution. CPU is from `/proc`, split into the main (GUI) thread,
`QSGRenderThread`, and the rest. Because `plasmawindowed` starts expanded, the
scratch copy sets `daemon.wantsTree = true`; without that the Home page never
builds its tree and there is nothing to measure. The repository package does
not carry that line.

The display refresh was not constant during the session: 100 Hz for the detail,
chat and busy batches, 144 Hz for the final Home pairs. Absolute fps is the
display rate, so compare within a pair, not across tables. Runs in which the
compositor stopped presenting the test window (render thread 0 %, 0 frames;
seen twice in the busy batch) were discarded, not counted as slow.

Commands (run from the repository root; each in a private bus and a throwaway
home, never on the user's bus):

```sh
# one 10 s measurement of one page; --package selects the before or after copy
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
  dbus-run-session -- /usr/bin/python3 /tmp/opencode/gpu/measure.py \
    --page home --seconds 10 --package /tmp/opencode/gpu/pkg-before \
    --out /tmp/opencode/gpu/home-1-before

# the "before" package is a copy of the current package with the files this
# package touched restored from HEAD:
git show HEAD:kde/widget/org.coucou.panel/contents/ui/NavButton.qml \
  > /tmp/opencode/gpu/pkg-before/contents/ui/NavButton.qml   # and the others

# lint, tests, card click
for f in kde/widget/org.coucou.panel/contents/{ui,ui/config,config}/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f"
done
node --test kde/widget/tests/*.test.mjs
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
  dbus-run-session -- /usr/bin/python3 kde/widget/tests/card-click.py
```

### 2.1 Home, 144 Hz, two interleaved pairs

| Run | Frames / 10 s | fps | median | p95 | worst | >33 ms | GUI CPU | Total CPU |
|---|---|---|---|---|---|---|---|---|
| before 1 | 1441 | 144.1 | 6 ms | 7 ms | 13 ms | 0 | 3.6 % | 28.0 % |
| after 1 | 1442 | 144.2 | 6 ms | 7 ms | 14 ms | 0 | 2.5 % | 26.3 % |
| before 2 | 1442 | 144.2 | 6 ms | 7 ms | 14 ms | 0 | 3.8 % | 29.6 % |
| after 2 | 1440 | 144.0 | 6 ms | 7 ms | 27 ms | 0 | 2.5 % | 25.9 % |

The GUI thread does 32 % less work (3.7 % → 2.5 % of a core); total process CPU
falls about 9 %. An earlier batch at 100 Hz, before the pointer-size fix below
and otherwise the same code, showed the same: GUI 3.33 % → 2.43 %, total
31.2 % → 28.0 %, all runs at 99.8 fps with no dropped frames.

### 2.2 Session page, 100 Hz, two interleaved pairs

| Run | Frames / 10 s | fps | median | p95 | worst | >33 ms | GUI CPU | Total CPU |
|---|---|---|---|---|---|---|---|---|
| before 1 | 990 | 99.0 | 10 ms | 13 ms | 28 ms | 0 | 3.0 % | 18.5 % |
| after 1 | 987 | 98.7 | 10 ms | 13 ms | 27 ms | 0 | 2.4 % | 19.4 % |
| before 2 | 988 | 98.8 | 10 ms | 12 ms | 33 ms | 0 | 3.2 % | 19.6 % |
| after 2 | 990 | 99.0 | 10 ms | 12 ms | 30 ms | 0 | 2.1 % | 17.9 % |

GUI thread 3.10 % → 2.25 % (−27 %); total CPU unchanged within noise
(19.05 % → 18.65 %). Frame pacing is at the display rate on both sides.

### 2.3 Chat while the mock streams answers, 100 Hz, two interleaved pairs

| Run | Frames / 10 s | fps | median | p95 | worst | >33 ms | >50 ms | GUI CPU | Total CPU |
|---|---|---|---|---|---|---|---|---|---|
| before 1 | 149 | 14.9 | 9 ms | 45 ms | 81 ms | 19 | 4 | 8.8 % | 11.1 % |
| after 1 | 195 | 19.5 | 10 ms | 10 ms | 19 ms | 0 | 0 | 8.4 % | 11.4 % |
| before 2 | 151 | 15.1 | 9 ms | 45 ms | 72 ms | 18 | 1 | 7.8 % | 10.0 % |
| after 2 | 195 | 19.5 | 10 ms | 11 ms | 29 ms | 0 | 0 | 8.3 % | 11.4 % |

This is the page where the user's complaint shows: with the answer streaming
the old build missed a frame every few words (19 and 18 frames over 33 ms per
10 s, worst 81 and 72 ms). With the animators and the cached finished answer,
none. "Frames / 10 s" is low on both sides because the page only asks for frames
while something moves; the after build produced 30 % more of them in the same
window because the blinking label no longer lost ticks. CPU is unchanged
(the streaming text still does the same work on the GUI thread); what changed
is that the animation no longer competes with it for that thread.

### 2.4 Home with the mock's `busy` scenario, 100 Hz, two valid pairs

| Run | Frames / 10 s | fps | p95 | worst | >33 ms | GUI CPU | Total CPU |
|---|---|---|---|---|---|---|---|
| before 1 | 999 | 99.9 | 11 ms | 19 ms | 0 | 6.1 % | 31.0 % |
| after 1 | 997 | 99.7 | 11 ms | 18 ms | 0 | 5.8 % | 33.4 % |
| before 2 | 953 | 95.3 | 10 ms | 94 ms | 2 | 8.1 % | 33.2 % |
| after 2 | 998 | 99.8 | 10 ms | 17 ms | 0 | 5.4 % | 30.4 % |

Under the busier fixture the before run dropped two frames over 50 ms and the
after run none; GUI CPU is 21 % lower on average. The busy fixture is
timing-dependent, so treat the dropped frames as an indication, not a rate.

## 3. Checks

- `qmllint -I /usr/lib64/qt6/qml` on every file in `contents/ui/`,
  `contents/ui/config/` and `contents/config/`: **no output, exit 0** for all 43
  of them (qmllint 6.11.2). No warnings, no Info lines.
- `node --test kde/widget/tests/*.test.mjs`: **203 tests, 203 pass, 0 fail**.
- `/usr/bin/python3 kde/widget/tests/card-click.py`: **ok**, the click answered
  the card (`decision|deny|{"surface":"widget","pointer":"mouse",…}`).
- `kde/widget/tests/page-probe.py` on Home, a session page, Chat, Drop, Voice,
  Mission Control, Recap, Integrations and New session (mock on a private bus):
  **`"ok": true` and `"qmlErrors": []` on all nine**. The only error lines in
  those logs come from the mock (the fixture answers two stats calls with
  `org.coucou.Error.Invalid`), not from QML.
- Visual check without touching the user's screen: a scratch QML window was
  rendered and saved with `grabToImage` (its own content, synthetic fixture
  data only). The seven NavButton marks were rendered side by side with the
  `Canvas` version from `HEAD`: mean absolute difference 0.69–1.03 of 255 over
  each button, and the differing pixels (20–116 of 16 384) are anti-aliased
  edges. The back arrow (0.86/255), the microphone (0.75/255) and the Chat send
  arrow are the same shape; the dashed edge shows the same 7/5 px dashes
  (measured 9–10 px on, 3–4 px off after the 1.5 px stroke's anti-aliasing).
  A same-size Home grab differs by 1.61/255 in the pointer region and 0.09/255
  across the machine-tab row. At a fixed device pixel ratio the Chat answer
  line is pixel-identical with the layer on and off (mean difference 0.0,
  at most 17/255 on five anti-aliased pixels), so caching the rich text does
  not change how it looks.
- Animator runtime check: a separate QML window on the threaded render loop,
  `SequentialAnimation on opacity { OpacityAnimator … }`, grabbed during the
  animation: the white pixel goes 128 → 0 → 255, so the pattern really animates
  and writes the final value back.
- One real bug was found and fixed by this check: a `Shape` with
  `implicitWidth` and paths bound to its own `width` fed the RowLayout 8.6 px
  instead of 10 px. The Home pointer now lives in an `Item` wrapper that owns
  the implicit size, and the tab row matches the old layout exactly.

## 4. What is not done, and what to know

- The frame numbers are measured with the widget in `plasmawindowed`, not in
  the user's panel; that is the agreed method. On a quiet desktop every page
  holds the display rate both before and after, so the visible gain is headroom
  (GUI CPU) and the absence of drops in the streaming case, not a higher fps.
- The display refresh moved between 100 and 144 Hz during the session and the
  compositor sometimes stopped presenting the test window (two busy runs, and
  a few earlier ones, had 0 frames). Those are environment effects of sharing
  the user's session; they were discarded, not hidden.
- Layer memory: a visible battle strip's layer is roughly 0.4 MB at 900 px wide
  (estimate; not measured). Layers are only allocated for items in the
  viewport, and the rich-text layer is enabled only on finished answers.
- `Behavior on width`/`height`/`implicitHeight` (NavButton's underline,
  SessionDetail's task gauge, the HP bars, DropSheet's landing height) stay
  `NumberAnimation`: an Animator cannot drive layout, and replacing them with
  a scale would change the geometry the neighbouring items see.
- Colour cross-fades stay `ColorAnimation`, by design.
- The Home pointer's nudge still runs on a `Translate` through a custom
  property: a `RowLayout` owns its `x`, so an `XAnimator` would be overwritten
  by the layout.
- The popup-height glide was left alone as instructed.
- No synthetic click was injected into the user's session; nav buttons and the
  shapes were checked by rendering and by loading every page, not by clicking
  in the real panel.
- One cleanup sweep went wrong: a grab run whose `before` process list had not
  been exported sent SIGTERM to every `kactivitymanagerd` on the machine at
  18:44, including the session's (PID 2823). It was started again with
  `systemctl --user start plasma-kactivitymanagerd`; the service is active
  again with a new PID. Everything else started on the private buses was
  killed as intended, and every measurement used a throwaway
  `HOME`/`XDG_DATA_HOME`.
- The measurement harness is in `/tmp/opencode/gpu/measure.py` and is not in
  the repository: this package owns only `contents/ui/`, so the script and its
  logs are left outside git. The method above is enough to rebuild it.

## 5. Files this package does not own

- `Actor.qml` (owned by the emotes worker): its two `Canvas` blocks (the anger
  cloud around line 574 and the sweat drop around 648) are the largest `Canvas`
  left in the widget and would gain most from `Shape`s. Its item-property
  animations (`flashLayer.opacity`, `heart.y/opacity`, `spark.x/y/opacity`,
  `alertMark.scale/opacity`, `angerMark.scale/opacity`, `emoteZed.y/opacity`,
  `sweat.y/opacity` and `NumberAnimation on rotation`) are direct candidates for
  the same Animators. The `lift`, `bob`, `rise` and sprite-frame properties feed
  transforms and should stay.
- `Companion.qml`: `Behavior on opacity { NumberAnimation }` at line 177 is a
  direct `OpacityAnimator`; `body.sy`/`sx`/`turn`/`tilt` feed a transform and
  would need restructuring to move.
- `LeaderSprite.qml`: `fadeIn` animates the custom `fade` property; if `fade`
  is only an opacity, it can become an `OpacityAnimator`.
- `DesktopCompanion.qml`: `fall` animates the window's `bottomMargin`, which is
  not an item property and cannot be an Animator.
- `SessionSprite.qml`: nothing of its own to convert.

No change to `kde/dbus/CONTRACT.md` is needed.
