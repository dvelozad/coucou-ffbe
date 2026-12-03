# Work package "animations": the companion comes alive, in the panel and on the desktop

## You own
`kde/widget/` (the applet). Nothing else, except your report.

## Context
`kde/work/widget.REPORT.md` (what exists), `docs/kde/DESIGN.md` §7.2 and
§10a (spike 6: layer-shell from QML; `kde/spikes/6-layershell/companion.qml`
and REPORT.md — set attached `LayerShell.Window` properties from a function of
the window, not from a Timer). The original character's behaviour to match:
`windows/src/mochi/engine.ts` (bounce, squash and stretch, tilt, roll, badge,
particles, reactions, sleep, poke, slap → dizzy) and `windows/src/mochi/
sprite.ts` (which sheet plays for which state and mood, anchors, frame
delays). The FFBE sheet format: `kde/spikes` brief notes and
`/home/deo/dashboard/public/companion/u206003007/manifest.json` (Mog) and
`u100008806` (classic Moogle): strips, `anchor`, `charH`, `delays` in 60 Hz
ticks, `cols`/`rows`. Do not ship any sprite art: it is fetched at run time.

## Build
1. **Panel companion**: smooth state animations driven by the overall state
   (from `Daemon1.Companion` when available, else computed from the model as
   today), with the original's motion on top of the sheet: idle breathing
   bounce, working (magic standby), alert (jump + badge "!"), happy (win),
   asleep (dead/lying frame, "z" particles), dizzy (stars), love (hearts).
   Transitions blend (fade 120 ms, no jumps between sheets of different cell
   size: keep the anchor fixed). Respect frame `delays`. Pause all animation
   when the panel item is not visible and when the screen is locked; idle CPU
   target: **under 0.5 % of a core** with nothing happening (only the breathing
   bounce at a low frame rate), measured.
2. **Popup companion**: a larger one in the popup header, with poke (click →
   a reaction + sound), three quick pokes → dizzy, drag → wobble.
3. **Session units**: each session row shows its unit's sprite (from the
   session's `unit` field, or the existing local assignment until the daemon
   provides it), animated only while that session is working or blocked; a
   finished session plays its `win` once.
4. **Desktop companion** (new): a toggle in the popup header ("Walk on the
   desktop"), off by default, saved in the widget config. When on, a
   `org.kde.layershell` window created from the applet (same plasmashell
   process, no new process): layer Top, anchored bottom, no keyboard, sized to
   the character only so the rest of the screen stays clickable. Behaviour:
   walks along the bottom edge at a calm pace with the `move` sheet facing its
   direction (mirror for right), stops and idles, sits when asleep, runs to
   the side of the screen where the panel is and jumps when a request arrives,
   celebrates when a session finishes. Click → poke; drag (left button) →
   carry and drop where released (it falls to the bottom edge). It must never
   cover a request card. Multiple screens: stays on the screen of the panel.
5. **Settings**: companion choice (Mog, Moogle, Mission Control leader, party
   members) through `Daemon1.SetSettings({companion})` when the daemon answers,
   else the widget config; animation level (full / calm / off) for people who
   find motion distracting.

## How to run and check
As in `kde/work/widget.md`: a private bus with the mock
(`dbus-run-session`), the package in a throwaway HOME, `plasmawindowed`, short
runs. The desktop companion is a real window on the user's screen: keep runs
under 30 s, at most a few. Never add the applet to the user's panel, never
restart plasmashell. The mock already emits `Reaction` and serves `Companion`
(see `kde/mock/README.md`).

## Tests
qmllint clean; Node tests for the pure parts (sheet choice per state/mood,
anchor-preserving placement, delays, poke/dizzy counting, walk planner:
direction, speed, edge turn-around, flee-to-panel target); a measured idle CPU
figure for the panel companion and for the desktop companion while walking and
while idle, with the command used.

## Done when
qmllint clean, tests pass, the CPU figures meet the target or the report says
by how much they miss it and why, and the report lists every behaviour above
as done / partial / not done.
