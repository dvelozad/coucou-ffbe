# Work package: gpu (animations on the render thread, shapes on the GPU)

Rules: `kde/work/README.md` (read it first; it binds you). Main checkout, only
the files under "You own". English only.

## Why

The widget runs inside plasmashell. Qt Quick already draws it on the GPU, but
all of its ~108 animations are `NumberAnimation`/`ColorAnimation`/`Behavior`s
stepped on plasmashell's **GUI thread**, which every panel widget shares, so
any busy moment drops frames. Seven files draw with `Canvas`, which paints on
the CPU and re-uploads a texture on every repaint. The user sees stutter.

## Do

1. **Measure first.** Run the widget in `plasmawindowed` (see how earlier
   packages did it: a scratch copy installed as `org.coucou.paneltest`, never
   the user's `org.coucou.panel`, removed afterwards) with
   `QSG_RENDER_TIMING=1` and `QT_LOGGING_RULES="qt.scenegraph.time.*=true"`,
   on Home, a session page and Chat, for ~10 s each; record frame times
   (median, 95th percentile, the worst) and which render loop is used. Do it
   again at the end. Put both in the report.
2. **Animators.** Wherever an animation targets an Item's `opacity`, `x`, `y`,
   `scale` or `rotation`, use `OpacityAnimator`, `XAnimator`, `YAnimator`,
   `ScaleAnimator`, `RotationAnimator` (they run on the render thread). A
   `Behavior on opacity { NumberAnimation {} }` becomes `Behavior on opacity {
   OpacityAnimator {} }`. Keep the same durations and easing. Animations of
   other properties (`width`, colours, custom properties, `Translate`
   values) stay as they are, unless the same look can be had by moving the
   item with `x`/`y`/`scale` instead: do that when it is simple and identical
   on screen. Do not change any behaviour or timing the user can notice.
   Mind that an Animator's target must be an Item and that it writes the
   final value back only at the end.
3. **Shapes.** Replace `Canvas` drawings with `QtQuick.Shapes` (`Shape` +
   `ShapePath` + `PathLine`/`PathArc`/`PathQuad`), same geometry and colours,
   `preferredRendererType: Shape.CurveRenderer` where available. Includes the
   header marks in `NavButton.qml` (each mark a set of ShapePaths), the tab
   plates and pointer in `HomePage.qml`, the back arrow in `SessionDetail.qml`,
   the send mark in `ChatPage.qml`, the dashed landing edge in `DropSheet.qml`
   (a `ShapePath` with `strokeStyle: ShapePath.DashLine` and an animated
   `dashOffset`), and any in `VoicePage.qml`.
4. **Textures for still things.** `layer.enabled: true` (with `layer.smooth`)
   on subtrees that are expensive and mostly still while something moves over
   or around them: a battle strip's background band (`BattleStrip.qml`, the
   ground image plus its fall-off gradient), the rendered rich text of a
   finished conversation item in `SessionDetail.qml` and `ChatPage.qml`. Not
   on things that change every frame.

Check every page in the test window for errors; lint every QML file you touch
(`/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml <file>`, no warnings); run
`node --test kde/widget/tests/*.test.mjs` and `/usr/bin/python3
kde/widget/tests/card-click.py`.

## You own

`contents/ui/` every file **except** `Actor.qml`, `Companion.qml`,
`DesktopCompanion.qml`, `LeaderSprite.qml`, `SessionSprite.qml` (another
worker is in them now) and `main.qml`'s popup-height glide (leave the
`glide`/`letGo`/`afterResize`/`frameItem` code alone: it animates a window
frame, not an item). Note in the report what in those files would gain from
the same treatment.

## Report

`kde/work/gpu.REPORT.md`, as README rule 9 says, with the before/after numbers.
