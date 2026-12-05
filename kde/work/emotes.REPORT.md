# Work package "emotes" — report

Status: **finished**, with the limits listed at the end. A previous worker had
already written the emote table, the Actor layer, the Companion wiring and the
first tests; I reviewed those edits, corrected two defects (§5), finished the
remaining wiring and tests, and ran the checks. Only the five files this brief
owns were changed, plus this report; no `main.qml`, contract, daemon, mock or
`docs/` file was touched. No git write command was run (the working tree already
contained the previous worker's edits). The probes and their logs live outside the repository,
under `/tmp/opencode/emotes/`; the repository package was never copied or
modified for them.

## 1. Files

| File | State | What changed |
|---|---|---|
| `kde/widget/org.coucou.panel/contents/code/actor.js` | extended | `EMOTES`, `emoteNames`, `emotePlan`, `emoteMarks` (previous worker) and `emoteHead` (added here): the pure timing, choice and placement rules. No existing function changed. |
| `kde/widget/org.coucou.panel/contents/ui/Actor.qml` | extended | `emoteName`, `emoteToken`, `emoteMovesBody`, `emotePlan`, `emoteShown`, `emote(name)`, `endEmote()`, the self-clearing timer, and the QML mark layer (hearts, sparkles, gold "!", dizzy stars, anger vein, "z"s, sweat drop). |
| `kde/widget/org.coucou.panel/contents/ui/Companion.qml` | changed | Every mood now also calls the emote layer; the body keeps the original motion (hop, squash, gulp, roll); `wake` is handled explicitly; the old orbit/particle copies of the marks are gone; the permanent "!" badge hides while the alert emote plays. |
| `kde/widget/org.coucou.panel/contents/ui/DesktopCompanion.qml` | one comment | Its `react()` already forwards to the Companion, whose emote layer draws the marks; the comment now says so. |
| `kde/widget/tests/actor.test.mjs` | extended | 6 emote tests (14 in the file now), including the layer's origin in a clipped box. |

`LeaderSprite.qml` and `SessionSprite.qml` were read and **not** changed: they
draw a `LeaderSprite`, not an `Actor`, so they have no emote layer and no
`react()` to call one from. `BattleStrip.qml`, `ChatPage.qml`, `DropSheet.qml`
and `NewSessionPage.qml` do host an `Actor` and can call `emote()`, but no
daemon reaction reaches a session in this phase (moods are the panel and
desktop companion's), so nothing was wired there.

## 2. The nine moods

Each is drawn in QML only — text glyphs and two small `Canvas` shapes, never an
image or game art. All marks are measured in body heights, so they scale with
the unit and the emote level.

| Mood | Mark over the head | Body |
|---|---|---|
| `love` | 3 small pink hearts (`#ff7aa8`) fan out, rise and fade | hop |
| `happy` | 7 sparks (`#ffe9a3`) burst outward, rise and fade | hop; the win sheet / the Actor's `win` strip |
| `alert` | one gold disc (`#f5c542`) with a dark "!", popped in with an overshoot | hop |
| `gulp` | one blue sweat drop (`#9ad8ff`), drawn on a `Canvas`, sliding down the temple | squash |
| `sleep` | 2 "z"s, staggered 500 ms, rising and fading | none (the resting state is the widget's own) |
| `wake` | none: it is a hop, not a mark | hop |
| `dizzy` | 3 stars (`#ffe066`) on a squashed ring, the ring turns for 2 s | roll (existing) |
| `annoyed` | the red anger vein (`#ff5a3c`), drawn on a `Canvas`, throbbing twice | squash |
| `greet` | 3 sparks (`#ffe9a3`) | hop / the win sheet |

One at a time: `emote(name)` sets `emoteName`, bumps `emoteToken` (which
rebuilds the mark models, so even a repeated emote restarts) and restarts a
single-shot timer. A new call replaces the one playing; when the timer fires,
`endEmote()` clears it. The same `Actor` entry serves the panel companion, the
desktop companion and any battle/chat unit.

**Levels.** `full` is the table above. `calm` multiplies the duration by 0.6
(never below 300 ms), halves the mark count (never below one, and never adds one
to `wake`), scales the marks to 0.72, narrows the fan and shortens the rise.
`off` draws nothing and returns before touching the token. `playing: false`
also draws nothing, and turning `playing` or the level to `off` mid-emote ends
it at once. An unknown mood is ignored (as it was before, so an old name such
as `surprised` cannot leave a stray mark).

**Where it is wired.** `main.qml` already sends every `Daemon1.Reaction` through
its `reaction` signal; the panel and the desktop companion both listen to it.
`Companion.react(name)` now calls `emotes.emote(name)` for every mood, and
`DesktopCompanion.react(name)` forwards to its `Companion`. `wake` is special
because `logic.js` has no `MOODS.wake` (it has no sheet of its own): the
Companion clears the mood, hops, and still calls the emote, which has no mark.
A `happy` or `greet` gets its win pose from the existing mood sheet; the Actor's
own `playOnce("win")` is used in hosts that let the emote move the body
(`emoteMovesBody`, true by default, false in the Companion, which owns its hop).

**Headroom.** The emote layer starts at the top of the body. A host that gives
the body the whole item — the panel companion (clipped by design) and the
desktop window (character-sized) — has no room above the head, so
`emoteHead()` moves the origin down to 0.38 of the body height; the tallest mark
(the alert "!", 0.34 of the body) then stays inside and nothing is cut off. In a
roomy host (the battle field) the marks sit above the head as intended.

## 3. How it was tested

All commands were run in the main checkout, with the checks the brief asks for.

### 3.1 Lint

```sh
for f in Actor.qml Companion.qml DesktopCompanion.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
    kde/widget/org.coucou.panel/contents/ui/$f
done
```

**All three files: exit 0, no output** (`qmllint` 6.11.2).

### 3.2 Node tests

```sh
node --test kde/widget/tests/actor.test.mjs
# tests 14  pass 14  fail 0

node --test kde/widget/tests/*.test.mjs
# tests 203 pass 203 fail 0
```

The six emote tests cover: all nine daemon moods present and named; `off` and an
unknown name give no plan; every kind; `calm` shorter, smaller and thinner but
never empty, with the same kind and an unrecognised level equal to `full`; the
deterministic fan/ring placement, stagger, size and rise; no mark still being
sent after half the emote's life; and the layer's origin in a box with no
headroom.

### 3.3 Approval card

```sh
/usr/bin/python3 kde/widget/tests/card-click.py
# {'ok': True, 'problems': [], ..., 'msSinceShown': 859, 'pointer': 'mouse'}
```

Unchanged and still passing, so the actor/companion work did not disturb the
card's own tap path.

### 3.4 A `qml-qt6` window with a stub unit

Both probes are offscreen (`QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
QT_FORCE_STDERR_LOGGING=1 /usr/bin/qml-qt6 -I /usr/lib64/qt6/qml <file>`), use
generated transparent PNG sheets as the unit's art, and grab each emote during
its life. No QML error, warning about these files, or binding loop appeared in
either log.

**Actor probe** (`/tmp/opencode/emotes/driver.qml`, 120 × 140 box, body
140 px): **21 checks, 0 failures**. It exercises the initial state (no emote, no
plan); each of the nine moods (name, token, kind, count, duration);
replacement of a playing emote; self-clearing; `calm` (two hearts, 1020 ms,
scale 0.72); `off` (no name, no token); `playing: false` (nothing); the same emote
again when playing; an unknown mood (ignored); `endEmote()`; and, for `happy`,
that the `win` strip follows. The grabs were counted in pixels (Pillow): hearts
pink (1791 px; calm 945), alert gold plus the dark "!" (≈5500 px), dizzy gold
(1006 px), annoyed red (2176 px), gulp blue (918 px), sparks (≈460 px at the
grab instant), "z"s grey (485 px); `wake` is 0 px because it has no mark (only
the hop).

**Companion probe** (`/tmp/opencode/emotes/companion.qml`, the real
`Companion` in a tight 120 × 120 clipped box, driven through its own `react()`):
**14 checks, 0 failures**. Every mood was accepted, one at a time; the tight box
kept every mark (alert 3435 px gold, annoyed 1295 red, love 2107 pink / calm
694, dizzy 729 gold, gulp 779 blue, sparks ≈565, "z"s 679); `wake` and `off`
are 0 px; `asleep` still shows the existing particle "z"s (312 px) without
starting an emote; and `dizzy` still runs its course and ignores another mood
until it ends (the model's existing rule).

Logs and shots: `/tmp/opencode/emotes/run.log`, `companion.log`, `shots/`.

## 4. What does not work / was not verified

1. **Nothing was seen by eye.** The probes are offscreen and the marks were
   verified structurally (colour, count, position in the box) and in pixel
   grabs, not on a real panel or desktop. `spectacle` needs the desktop portal,
   which a private environment does not have; no screenshot of the user's
   session was taken.
2. **In the panel and desktop companions the emotes sit over the crown, not
   floating in free air.** Those boxes are exactly character-sized and clip, so
   §2's headroom rule moves the marks down to keep them visible. In a roomy host
   (the battle field) they start above the head. Making them float in the panel
   would need a taller companion box or a non-clipping parent — a layout change
   outside this brief.
3. **`dizzy` still locks other moods out for its 3.3 s** (`Companion.react`'s
   pre-existing "dizzy runs its course"). A new mood during that window does
   not replace the stars; `Actor.emote()` itself does replace, and the emote
   ends after 2 s. I kept the model's rule rather than change behaviour the
   brief did not ask about.
4. **`sleep` as a reaction sets the mood sheet for only 400 ms** because
   `logic.js` says `MOODS.sleep.ms = 0`. The "z"s last 3.2 s as intended, but
   the lying sheet is the widget's own `asleep` state, not the reaction. See
   request 1 for the one-line `main.qml` change that makes the two agree.
5. **The happy/greet win pose in the companion comes from the existing mood
   sheet**, not from `Actor.playOnce`; `emoteMovesBody: false` keeps the body
   motion with the Companion. Battle units calling `emote("happy")` do get the
   win strip from the Actor.
6. **Session rows and battle units do not receive daemon moods.** They host
   `Actor` (BattleStrip, ChatPage, DropSheet, NewSessionPage) and `emote()` is
   available there, but the daemon's `Reaction` is a companion signal; the brief
   does not ask for per-session reactions.
7. **Level changes mid-emote are partial**: the scale and mark set change at
   once, the remaining timer keeps the duration it started with. This reads as a
   smaller version of the same mark, but it is not a replay at the new level.
8. **No CPU measurement.** Emotes are short and event-driven: one single-shot
   timer plus per-mark animations that end. Nothing runs while no emote plays.
   The panel's idle budget was measured by the animations package and was not
   re-measured here.
9. **The marks use font glyphs** (`♥ ✦ ★`) and two `Canvas` drawings; the
   glyphs were rendered by this machine's fonts in the probe. A system without
   those glyphs would show boxes, and no fallback font was added.

## 5. Review of the previous worker's edits

Two defects were found and fixed before finishing:

1. **The alert "!" and the anger vein were invisible in the panel and desktop
   companions.** They were placed above the item's top edge
   (`y: -0.34 · body`), but those hosts give the body the whole box and clip, so
   the marks were outside the visible area (the pixel grabs showed only a
   handful of stray pixels). Fixed with `emoteHead()` and tested.
2. **The plan's `rise` was computed and tested but not used by the QML**: the
   marks rose by fixed fractions, so `calm` did not shorten the rise. The
   heart, spark and "z" animations now take `modelData.rise`.

Everything else in the previous edits (the nine-row table, the level maths, the
mark fan/ring, the Companion and `main.qml` wiring chain) was kept as written.

## 6. Requests for files I do not own

### 1. `kde/widget/org.coucou.panel/contents/ui/main.qml` — do not wake on `sleep`

One line, so a `Reaction("sleep")` from the daemon does not stand the companion
up again. Today the widget's own idle timer may already have set `asleep`, then
the reaction sets it back to false; the companion stands for up to the next 30 s
tick while the daemon says it is asleep. The new z-emote makes that visible.
This is not needed for the emote layer itself, but it is the correct reading of
the sleep/wake pair.

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/main.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/main.qml
@@ -234,6 +234,9 @@
     signal celebrate()
 
     function react(mood) {
-        root.asleep = false;
+        // The daemon's sleep is the character resting; waking it here would
+        // stand it up until the next idle tick.
+        if (String(mood) !== "sleep")
+            root.asleep = false;
         reaction(String(mood));
     }
```

Nothing else is requested: the reaction signal already reaches the panel and
desktop companions, and the contract is untouched (this package uses only the
nine moods `Companion1.Reaction` already names).
