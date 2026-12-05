# Work package "gpu2": report

Date: 2026-12-05. Scope: `kde/widget/org.coucou.panel/contents/ui/Actor.qml`,
`Companion.qml`, `LeaderSprite.qml`, plus this report. Nothing was committed (no
git write command was run). The measurement copies were installed as
`org.coucou.paneltest` in a throwaway `HOME` and removed afterwards; the page
and card probes used their own throwaway `HOME`. The user's installed
`org.coucou.panel` was never replaced, and the repository package was not
modified for any probe. The private bus ran with a configuration whose only
service directory is empty, so no daemon was activated on it; the harness
recorded and stopped only the two PIDs it started (the mock and
`plasmawindowed`). No process was ever selected by name. `plasmashell` was not
restarted and nothing under the user's config was changed.

## 1. What was built

| File | Change |
|---|---|
| `Actor.qml` | The anger vein and the sweat drop are `QtQuick.Shapes` (four `PathMove`/`PathQuad` veins; a two-quad teardrop plus a filled `PathAngleArc` highlight), same geometry and colours, `Shape.CurveRenderer`. All the named item-property animations are Animators: the hit flash, the asleep "z"s, the hearts (`YAnimator`, `OpacityAnimator`), the sparks (`XAnimator`, `YAnimator`, `OpacityAnimator`), the alert mark (`ScaleAnimator` ×3, `OpacityAnimator`), the dizzy stars (`RotationAnimator`), the anger mark (`ScaleAnimator` ×3, `OpacityAnimator`), the emote "z"s and the sweat drop. `lift`, `bob`, `rise` and the sheet frames stayed `NumberAnimation`/timer-driven exactly as they were. One visibility binding was adjusted (below). |
| `Companion.qml` | The badge's `Behavior on opacity` is an `OpacityAnimator` (120 ms). |
| `LeaderSprite.qml` | The 120 ms sheet cross-fade: `fade`, which was only ever used as the two layers' opacities, is gone. The incoming sheet and the outgoing layer are now faded by two `OpacityAnimator`s (`sheet.opacity` 0→1, `oldLayer.opacity` 1→0), both InOutQuad, same duration; `oldLayer.visible` follows `fading` instead of `fade < 1`, and `fading` is cleared when the incoming fade finishes. |

The one behavioural care point: `flashLayer.visible` used to read
`opacity > 0`, which is stale while an Animator runs (an animator writes the
property back only at its end). It now reads `flash.running || opacity > 0.01`,
so the hit flash stays visible for the whole 40 ms + 140 ms it did before.

`Companion.qml`'s sleep-particle burst (the "z" particles at the bottom of the
file) still uses `NumberAnimation` on `x`/`y`/`opacity`; the brief listed only
the badge `Behavior`, so it was left. It is the next candidate if wanted.

## 2. Measurements

Method, as `gpu.REPORT.md`: a scratch copy of the package installed as
`org.coucou.paneltest`, `plasmawindowed` showing the **compact
representation** (the scratch copy adds `preferredRepresentation:
compactRepresentation`, which the repository package does not carry), a mock
daemon, `QSG_RENDER_TIMING=1`, `QT_LOGGING_RULES="qt.scenegraph.time.*=true"`,
5 s of settle, a 10 s window read by byte offset from the log. Frame time is
the render thread's `syncAndRender: start, elapsed since last call`; gaps over
100 ms are idle gaps, counted separately. CPU is from `/proc`, split into the
main (GUI) thread, `QSGRenderThread`, and the rest. The render loop is Qt's
threaded one throughout. The burst runs produced frames at the display rate
(median interval 6 ms, 144 Hz); the idle panel asks for a frame only on the
sheet's own clock (median 132 ms), by design.

The emote burst is injected in the scratch copy only: a `Timer` in the compact
representation calls `panelCompanion.react()` every 900 ms with
`love, happy, alert, gulp, annoyed, dizzy, greet, sleep` in turn.

Command (each run in a private bus and a throwaway home):

```sh
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
  dbus-run-session --config-file=/tmp/opencode/gpu2/session-noservice.conf -- \
  /usr/bin/python3 /tmp/opencode/gpu2/panel-measure.py --burst \
    --package /tmp/opencode/gpu2/pkg-before --seconds 10 \
    --out /tmp/opencode/gpu2/burst-1-before
```

The "before" package is a copy of the current package with the three files
restored from `HEAD`.

### 2.1 Panel companion idle, three interleaved pairs

| Run | Frames / 10 s | fps | GUI CPU | Render CPU | Total CPU |
|---|---|---|---|---|---|
| before 1 | 75 | 7.5 | 0.5 % | 0.4 % | 1.1 % |
| after 1 | 75 | 7.5 | 0.9 % | 0.7 % | 1.9 % |
| before 2 | 75 | 7.5 | 0.4 % | 0.4 % | 0.9 % |
| after 2 | 75 | 7.5 | 0.5 % | 0.4 % | 0.9 % |
| before 3 | 74 | 7.4 | 0.5 % | 0.4 % | 1.1 % |
| after 3 | 74 | 7.4 | 0.6 % | 0.5 % | 1.2 % |

The idle companion is unchanged: its 132–135 ms sheet clock (median 132 ms,
worst 135 ms) and its ~1 % of a core are the same before and after (the two
1.9 % / 0.9 % runs are the 10 ms tick noise). No QML error in any run.

### 2.2 Emote burst, five runs per side, interleaved

| Run | Frames / 10 s | fps | median | p95 | worst | GUI CPU | Render CPU | Other CPU | Total CPU |
|---|---|---|---|---|---|---|---|---|---|
| before 1 | 1306 | 130.6 | 6 ms | 7 ms | 32 ms | 31.7 % | 34.8 % | 51.9 % | 118.4 % |
| after 1 | 1319 | 131.9 | 6 ms | 7 ms | 32 ms | 6.8 % | 36.5 % | 30.9 % | 74.2 % |
| before 2 | 1304 | 130.4 | 6 ms | 7 ms | 31 ms | 32.4 % | 35.2 % | 52.1 % | 119.7 % |
| after 2 | 1317 | 131.7 | 6 ms | 7 ms | 32 ms | 2.4 % | 39.1 % | 28.6 % | 70.1 % |
| before 3 | 1310 | 131.0 | 6 ms | 7 ms | 33 ms | 32.5 % | 34.9 % | 51.6 % | 119.0 % |
| after 3 | 1319 | 131.9 | 6 ms | 7 ms | 97 ms | 11.3 % | 36.8 % | 34.8 % | 82.9 % |
| before 4 | 1307 | 130.7 | 6 ms | 7 ms | 96 ms | 32.3 % | 35.1 % | 51.9 % | 119.3 % |
| after 4 | 1316 | 131.6 | 6 ms | 7 ms | 100 ms | 2.8 % | 28.7 % | 21.7 % | 53.2 % |
| before 5 | 1307 | 130.7 | 6 ms | 7 ms | 93 ms | 31.9 % | 34.9 % | 52.3 % | 119.1 % |
| after 5 | 1322 | 132.2 | 6 ms | 7 ms | 100 ms | 7.2 % | 32.8 % | 28.6 % | 68.6 % |

Averages: **GUI 32.2 % → 6.1 % (−81 %)**, total **119.1 % → 69.8 % (−41 %)**;
the render thread is unchanged (35.0 % → 34.8 %) and the other threads (Wayland
event, pixmap reader, the driver's threads) fall from 52.0 % → 28.9 %. The
emote burst is a heavy synthetic load (a mood change every 0.9 s, 12 emotes
over a run, at 144 Hz), not everyday use; the point is where the work went, and
the GUI thread – the one plasmashell shares with every panel widget – now does
almost none of it. Frames stay at the display rate, with the same p95 of 7 ms.
A ~95–100 ms gap appears in two of five before runs and three of five after
runs (a one-off on both sides, not investigated: sheet/pixmap loading or a GC),
so it is not a regression. One extra run on the finished files (after the last
line of the fade cleanup) gave 73.9 % total and 5.2 % GUI, in the same range.

## 3. Checks

- `qmllint -I /usr/lib64/qt6/qml` on the three files: **no output, exit 0**;
  also on all 36 `contents/ui/*.qml` files: no output.
- `node --test kde/widget/tests/*.test.mjs`: **203 tests, 203 pass, 0 fail**.
- `/usr/bin/python3 kde/widget/tests/card-click.py`: **ok**, the click answered
  the card (`decision|deny|…msSinceShown 849`).
- The emotes package's own probes, re-run against the new files:
  - **Actor probe** (`/tmp/opencode/emotes/driver.qml`, offscreen, stub unit):
    **21 checks, 0 failures**, 11 grabs. The `wake`, `alert` and `alert-again`
    shots are pixel-identical to the old ones. The moving marks' shots differ
    only by animation phase: at the same scripted instant the old and new marks
    are at slightly different points of their rise/pop/throb (e.g. `love` 1823
    vs 1823 pink pixels at rest; `dizzy` 1071 vs 1072; moving `happy` 768 vs 506
    because the sparks are at a different point of their fade). Durations and
    easings in the code are unchanged.
  - **Companion probe** (tight clipped box, 14 checks): **14 checks,
    0 failures** on both builds; `off` and `wake` shots pixel-identical, the
    other moods differ only by mark phase, as above.
- Static geometry: the old `Canvas` and the new `Shape` rendered side by side
  at 160 px (anger) and 72 × 108 (sweat), at the same size, and compared:
  - with the software scene graph: anger mean 0.00/255 (max 17 on a few
    anti-aliased edge pixels; the same coloured-pixel count), sweat 0.07/255
    (2 pixels);
  - on the real threaded renderer with `Shape.CurveRenderer`: anger
    0.56/255 (121 of 25 600 pixels over 60, anti-aliased edges), sweat
    1.07/255 (34 of 7 776).
- Sheet cross-fade: the end state is pixel-identical (0 difference); at a
  nominal 60 ms into the 120 ms fade the two builds' centre pixel was the same
  in some runs and one frame apart in others (both produced
  `(154,202,147)` in the same runs, one `(133,238,167)`), so the fade is within
  sampling jitter. The duration and easing are unchanged.
- Animator timing, event-started `XAnimator` vs `NumberAnimation` (same
  duration/easing): at 150 ms the animated item was 1 px from the classic one;
  at 50 ms, 5 px, because the animator starts on the next render frame. The
  durations match.

## 4. What is not done, and what to know

- The emote burst's saved frames were not compared pixel by pixel as "same
  look" evidence: an Animator and a `NumberAnimation` sampled at the same
  wall-clock instant can be a frame apart, and a frame is a large fraction of
  a 110 ms throb or a 500 ms sparkle. The static geometry, the still marks and
  the code's own durations/easings are the evidence used above; the moving
  shots are phase, not shape.
- `Companion.qml`'s sleep-particle burst still animates `x`/`y`/`opacity` with
  `NumberAnimation` (not in this brief's list).
- `body.sy`/`sx`/`turn`/`tilt` and the `lift`/`bob`/`rise`/`walk` properties
  still drive transforms through custom properties, as the brief says they
  must.
- Nothing was seen on the user's real panel or desktop: the probes are
  offscreen or our own small window, with generated sheets; no screenshot of
  the user's screen was taken.
- `LeaderSprite.fade` was removed; no other file or test referred to it (grep
  over `contents/` and `tests/`). A future host that set it would need the two
  animators instead.
- The emote burst's total CPU is high on both sides (about 1.2 cores before,
  0.7 after, at 144 Hz); that is the stress fixture, not the idle panel's
  ~1 %.
- The private bus configuration is in `/tmp/opencode/gpu2/`; no file was added
  to the repository for the probe.

No change to `kde/dbus/CONTRACT.md` is needed, and no request for a file this
package does not own.
