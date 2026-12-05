# Work package: gpu2 (the same treatment for the companion files)

Rules: `kde/work/README.md`. Main checkout, only the files under "You own".

Read `kde/work/gpu.md` (the method) and `kde/work/gpu.REPORT.md` section 5,
which lists exactly what is left in the companion files. Do that list:

- `Actor.qml`: the two `Canvas` blocks (anger mark, sweat drop) become
  `QtQuick.Shapes` with the same geometry and colours; the item-property
  animations named there become Animators (`OpacityAnimator`, `YAnimator`,
  `XAnimator`, `ScaleAnimator`, `RotationAnimator`), same durations and
  easing; `lift`, `bob`, `rise` and the sprite frames stay as they are.
- `Companion.qml`: the `Behavior on opacity` becomes an `OpacityAnimator`.
- `LeaderSprite.qml`: `fadeIn` becomes an `OpacityAnimator` if `fade` is only
  an opacity.

Keep every emote looking and timing exactly as now (`kde/work/emotes.REPORT.md`
describes them). Measure the panel companion and an emote burst before and
after as `gpu.REPORT.md` did (a scratch copy as `org.coucou.paneltest`, never
the user's `org.coucou.panel`). When cleaning up processes, kill only PIDs you
started yourself and recorded; never kill by name (the last package killed the
session's `kactivitymanagerd` that way). Lint, `node --test
kde/widget/tests/*.test.mjs`, `card-click.py`.

## You own

`contents/ui/Actor.qml`, `contents/ui/Companion.qml`,
`contents/ui/LeaderSprite.qml`.

## Report

`kde/work/gpu2.REPORT.md`.
