# Work package: emotes (the companion's reactions, drawn on the FFBE units)

Rules: `kde/work/README.md` (read it first; it binds you). Main checkout, only
the files under "You own". English only.

## Goal

Upstream's Mochi has emotes and reactions (docs/kde/FEATURES.md 2.2: blink,
eyes, poke, dizzy, sleep, celebration, wave, love, annoyed…). The widget's
companion is now an FFBE unit drawn by `contents/ui/Actor.qml` (state machine
in `contents/code/actor.js`). The daemon emits `Daemon1.Reaction(mood)` with
mood `greet | happy | alert | gulp | sleep | wake | dizzy | love | annoyed`;
`main.qml` has `react(mood)` and `Companion.qml`/`DesktopCompanion.qml` have
`react(name)`: read how they handle it today.

1. In `Actor.qml`, an emote layer above the unit's head, drawn in QML (no
   images, no art from the game): `love` (two or three small hearts rising
   and fading), `happy` (a short sparkle burst and the unit's win pose for a
   moment), `alert` (the gold "!" pops in with a bounce), `dizzy` (stars
   circling the head for 2 s), `annoyed` (a small anger mark that throbs),
   `sleep` (the existing "z"s), `wake` (a quick hop), `gulp` (a sweat drop
   sliding), `greet` (the existing greet). Each plays once and ends by itself;
   a new one replaces the one playing. `Actor.emote(name)` is the entry;
   respect `level` ("calm": shorter, smaller; "off": nothing) and `playing`.
2. Wire it where a companion is drawn: `Companion.qml`, `DesktopCompanion.qml`
   and `LeaderSprite.qml`/`SessionSprite.qml` if they host an `Actor` (read
   them; call `actor.emote(...)` from their `react`).
3. Pure timing/choice helpers in `contents/code/actor.js` (new functions only)
   with tests added to `kde/widget/tests/actor.test.mjs`.
4. Check in a `qml-qt6` window with a stub unit as earlier packages did; lint
   every QML file you touch (`/usr/lib64/qt6/bin/qmllint -I
   /usr/lib64/qt6/qml <file>`, no warnings); run `node --test
   kde/widget/tests/*.test.mjs` and `/usr/bin/python3
   kde/widget/tests/card-click.py`.

## You own

`contents/ui/Actor.qml`, `contents/ui/Companion.qml`,
`contents/ui/DesktopCompanion.qml`, `contents/ui/LeaderSprite.qml`,
`contents/ui/SessionSprite.qml`, additions to `contents/code/actor.js` and
`kde/widget/tests/actor.test.mjs`. Not `main.qml`: an exact diff in your report
if it needs one.

## Report

`kde/work/emotes.REPORT.md`, as README rule 9 says.
