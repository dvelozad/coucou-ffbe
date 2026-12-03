# Work package "widget": report

Date: 2026-12-03. Scope: `kde/widget/` only, plus this report. Nothing was
committed; nothing was added to the user's panel; `plasmashell` was not
restarted; `org.coucou.Daemon` was never claimed on the user's session bus (every
mock run was inside `dbus-run-session`); no file under `~/.config`,
`~/.local`, `~/.claude*` or any other user path was written (all runs used a
throwaway `HOME`).

## 1. What was built

`kde/widget/org.coucou.panel/` is a Plasma 6 applet written in QML only, on
Plasma components and Kirigami, with no web engine: 14 QML files, one pure-JS
module, a config, metadata and a notifyrc.

| File | Purpose |
|---|---|
| `metadata.json` | the applet `org.coucou.panel` |
| `contents/config/main.xml` | widget options `muted` (default true) and `pinned` |
| `contents/ui/main.qml` | `PlasmoidItem`: panel (companion, dot, count) and popup (header + pages + cards) |
| `contents/ui/Daemon.qml` | data layer: snapshot, all signals, presenter lifecycle, session/approval actions, service start |
| `contents/ui/Watcher.qml` | the single `DBus.SignalWatcher` subclass with `dbus<Member>` properties |
| `contents/ui/ApprovalCard.qml` | the card: command verbatim, questions, 600 ms guard, click evidence |
| `contents/ui/CardButton.qml` | a themed button that reports pointer type and scene position |
| `contents/ui/HomePage.qml` | sessions tree machine → workspace → session (dimmed, "last seen" when unreachable) |
| `contents/ui/SessionDetail.qml` | steps, screen tail every 4 s, reply box, answer keys, Focus, diffs |
| `contents/ui/NewSessionPage.qml` | harness, machine, workspace, project/folder, prompt → `Launch` |
| `contents/ui/PlaceholderPage.qml` | Chat and Drop: "Phase 3" |
| `contents/ui/Companion.qml`, `LeaderSprite.qml` | the FFBE companion: state animation and moods, particles |
| `contents/ui/Units.qml` | fetches sheets from Mission Control (127.0.0.1:8811, then the tailnet) |
| `contents/ui/StateDot.qml` | the four dot colours, as Kirigami theme colours |
| `contents/ui/Sounds.qml` | request/finish/error/send from `~/.local/share/coucou-lab/sounds` |
| `contents/code/logic.js` | grouping, ordering, queue, click guard, evidence, launch form, sprite maths |
| `coucou-panel.notifyrc` | the KNotification event `coucou-request` (needs installing, §4) |
| `README.md` | how to run and test it, and what it does not do |
| `tests/logic.test.mjs` | 22 Node tests for `logic.js` |
| `tests/card-click.py` | offscreen PySide6 test that clicks the card for real |
| `tests/run-scenario.py`, `tests/scenarios.sh` | scripted runs against the mock, decisions from outside |

Design points worth knowing:

- **One card per pending request, all on screen, oldest first** ("1 of 3" on
  each). A single card is not enough: the contract expects `Shown` for *each*
  request within 800 ms, so a second request sent while one card was up was
  resolved `terminal` by the mock within 800 ms. That was observed, then fixed
  by giving every request its own card, each acknowledging itself. Only the
  oldest card takes the keyboard, so Y/N always mean the request that waited
  longest.
- **Shown when really visible**: `ApprovalCard` calls `Shown` in `begin()`,
  which runs when the card is visible (popup open) and has a request; the
  daemon de-duplicates by request id.
- **The guard is enforced twice**: the buttons are disabled until 600 ms after
  the card went on screen, and `perform()`/`submitAnswer()` check
  `Logic.clickAllowed()` again before anything reaches the daemon. An early
  click is logged (`card_ignored`) and sends nothing.
- **Evidence comes from the click itself**: `TapHandler` supplies
  `eventPoint.device.type` (mouse/touch/pen) and the scene position; keyboard
  decisions report `pointer: "keyboard"`, (0,0). `msSinceShown` is measured from
  the card's own first appearance.
- **A rebuilt card inherits its arm time** from `Daemon.shownAt`, so a queue
  change does not restart the 600 ms wait for a card that was already armed.
- **Reactions** follow `Daemon1.Reaction` (alert, happy, gulp, dizzy, …) and the
  model: a request or a blocked session alerts, an unseen finish celebrates,
  ten quiet minutes put the companion to sleep. Sounds are per summary
  transition (request/done/error) plus the reply box.
- **No decision path without a click**: `grep` for `daemon.decide` /
  `daemon.answer` finds only the card's signals in `main.qml`; the card's only
  callers are `TapHandler.onTapped` and `Keys.onPressed`. There is no env
  variable, timer or test switch that decides.

## 2. How it was tested

### 2.1 qmllint

```sh
for f in kde/widget/org.coucou.panel/contents/ui/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f" || echo "FAIL $f"
done
```

Result: **14/14 files, zero warnings / zero errors, exit 0**, with
`/usr/lib64/qt6/bin/qmllint` 6.11.2. The only suppressed category is
`unqualified`, for `i18n` (a context property Plasma injects, not declared in
the file); the directive and the reason are in each file that needs it. Real
issues found this way and fixed: an inline `compactRepresentation` was reaching
an id from its enclosing component (now a signal; `pragma ComponentBehavior:
Bound` added where delegates read outer ids), `Daemon.focus` shadowed `Item.focus`
(now `focusSession`), and a bad icon property on the placeholder page.

### 2.2 Node tests

```sh
node --test kde/widget/tests/logic.test.mjs
# tests 22 / pass 22 / fail 0
```

They cover: contract major check, gone sessions, machine/workspace/session
grouping and order, the panel count modes, overall state, moods and dots, sleep,
last step and "last seen", queue order (`oldest first`), the 599/600 ms
boundary, the exact five fields of `ClickEvidence`, pointer mapping, question
options and answer assembly (single and multi-select), launch form validation,
reply sanitising, the named keys, sprite frame maths, three-slaps-dizzy, and
the sound map.

### 2.3 Against the mock

```sh
kde/widget/tests/scenarios.sh /tmp/opencode/coucou-final
```

Seven runs (`calm`, `busy`, `approval`, `queue`, `question`, `burst`,
`restart`), each on its own `dbus-run-session` bus, each installing the package
into a throwaway `HOME` and running `plasmawindowed` for 10–16 s. The mock's
presenter helper is never started: the widget is the only presenter. Decisions
are made from outside with `gdbus`, using the token the widget's `Heartbeat`
left in the mock log. Final run, all seven `"ok": true, "problems": []`:

| Run | Result |
|---|---|
| `calm` | 11 sessions; 5 heartbeats, max gap **2.010 s**; 0 QML errors |
| `busy` | 11 sessions; 5 heartbeats, gap **2.009 s**; 0 QML errors |
| `approval` | `Shown` in **13 ms** (13–17 ms across repeated runs); outside `Decide` accepted (`(true,)`); `Resolved(allow, by=widget)`; card gone; 0 QML errors |
| `queue` (2 at once) | two cards shown, **15 ms** and **8 ms**; both armed; answering the first left the second pending; no `terminal` fallback; 0 QML errors |
| `question` | `Shown` in **16 ms**; outside `Answer` accepted; `Resolved(answered)`; card gone; 0 QML errors |
| `burst` | model holds **200 sessions** at 50 changes/s; 5 heartbeats, gap 2.000 s; 0 QML errors |
| `restart` | name down 1, name up 2; **2 presenter tokens**, 2 registrations, 2 snapshots (the second `name-up`); heartbeat gap **2.000 s within each token**; 0 QML errors |

What the assertions are, per run: presenter registered, snapshot applied, at
least two heartbeats with no gap over 5 s **within one token** (a gap across a
token change is the daemon restarting, not a live presenter going quiet),
`Shown` under 800 ms, the card armed, a decision accepted from `gdbus`, the
matching `Resolved`, and the request leaving the card list. Every `Decide`/
`Answer` seen by the mock was sent by `gdbus`; the widget sent none.

Instrumentation is JSON lines: the widget writes `qml: COUCOU {...}` with ids,
kinds, counts, unit directories and durations only — never a title, a command, a
path or terminal text. Examples from the approval run:

```
qml: COUCOU {"ev":"cards","ids":["r-2"]}
qml: COUCOU {"ev":"requested","id":"r-2","kind":"permission","pending":1}
qml: COUCOU {"ev":"shown","id":"r-2","ms":13}
qml: COUCOU {"ev":"card_armed","id":"r-2","ms":615,"queue":1,"index":1}
qml: COUCOU {"ev":"cards","ids":[]}
qml: COUCOU {"ev":"resolved","id":"r-2","outcome":"allow","by":"widget","pending":0}
```

The limits of the test bus were visible in the logs (`xdg-desktop-portal-gtk:
cannot open display`), which is expected and harmless: the private bus has no
portal, and nothing in the widget needs one.

### 2.4 A real click on the card, off screen

The scenario runs decide through `gdbus`, so they never exercise the card's own
last inch. `tests/card-click.py` does, in an offscreen window with the card's
real QML (`PySide6`, Qt 6.11, `/usr/bin/python3`):

```sh
/usr/bin/python3 kde/widget/tests/card-click.py
# {"ok": true, "problems": [], "facts": {
#   "deny": "decision|deny|{\"surface\":\"widget\",\"pointer\":\"mouse\",
#             \"msSinceShown\":852,\"x\":423,\"y\":337}",
#   "options": ["kde","main","unit tests","QML"],
#   "answer": {"Which branch?": "kde", "Which checks?": "unit tests"}}}
```

It proves: a click 100 ms after the card appears sends nothing (the guard); a
click after the guard sends `Deny` with `pointer: "mouse"` and
`msSinceShown` ≥ 600 in the evidence; Reply in terminal emits the hand-back; the
question card offers all four option buttons and keeps Answer disabled until
both questions are answered, then answers with both labels.

### 2.5 Pieces no scenario clicks through

Three probes were run on a scratch copy of the package in `/tmp/opencode`
(never in the delivered tree):

- **Session page**: start on `page: "detail"` with a fixture session id.
  `ReadScreen` was called at 0 s, 4 s, 8 s (4 calls in the ~10 s run, the extra
  one at exit); no QML warnings.
- **Launch form**: start on `page: "new"`. `Harnesses1.List` arrives, no QML
  warnings. The D-Bus actions behind the pages were exercised with a scratch
  call hook in `Daemon.qml` (again scratch only). The mock log confirms the
  shapes: `Reply {textChars:5, submit:true}`, `SendKeys {keys:["esc"]}`,
  `Focus`, `MarkSeen`, `Launch {harness, machine, project:null,
  workspace:null, promptChars:2}`, and the new session appeared (11 → 12).
- **Compact panel**: force `preferredRepresentation: compactRepresentation` so
  `plasmawindowed` instantiates it; the Mog sheet loads and there is no QML
  warning. This is the only way the compact code ran without touching the panel.
- **Offline**: no mock at all. The widget starts, logs `registered:false`, shows
  the "Coucou is not running" banner with Start, no QML warnings.
- **Keyboard focus**: a scratch line showed `card-focus true` when the card
  appears, i.e. the card does take the keyboard, so the Y/N hint and handler
  are live. No key was actually injected: `wtype` would send to whatever window
  the user has focused, which is not mine to type into. The mouse path is
  covered by §2.4.

## 3. What is not done, and what does not work

1. **The notification fallback does not appear until its notifyrc is
   installed.** The branch runs and logs `{"ev":"notification"}` whenever the
   popup is not open 700 ms after a request, but `KNotification` logs
   `No event config could be found for event id "coucou-request" under notifyrc
   file for app "coucou-panel"` and displays nothing. With
   `coucou-panel.notifyrc` placed in `$XDG_DATA_HOME/knotifications6/` the
   warning disappears and the event was delivered (a notification daemon was
   activated on the test bus). See §4 for the install request. The panel still
   turns its dot red and shows the waiting count, so the request is not silently
   lost.
2. **The Start button cannot work yet**: it runs `systemctl --user start
   coucoud.service`, and there is no service unit in the tree. The click path
   itself was not exercised (starting a user service would touch the user's
   session, which is out of bounds here); it is the plain plasma5support
   `executable` call the old widget used.
3. **Y/N were not pressed end to end.** Mouse clicks are (§2.4); the keyboard
   handler needs active focus on the card, which was observed (`card-focus
   true`), but injecting a key would type into the user's focused window. The
   hint is only shown when that same focus and guard are true, so it is never
   offered without a working handler.
4. **No screenshot.** `spectacle -b -n -a` fails inside the private bus (it
   needs the desktop portal) and capturing the user's screen is not allowed.
   The look is verified structurally: every page instantiates with no QML
   warning, the card takes focus, sizes come from Kirigami units.
5. **Sounds were not heard.** In a throwaway home the four files do not exist
   (`{"ev":"sounds","files":0}`), so `SoundEffect` sources stay empty; the real
   files exist under `~/.local/share/coucou-lab/sounds` (checked by listing).
   The widget also starts muted by design.
6. **Chat and Drop are placeholders**, as briefed.
7. **CPU was not measured.** The burst run proves the model holds 200 sessions
   and the widget stays error-free, not that it stays under a CPU target.
8. **The popup's resizability is Plasma's**: minimum 24 × 26, preferred 42 × 44,
   maximum 60 × 60 grid units; the shell decides the window size.
9. **Remote machines** are only what the snapshot says: dimmed, "remote" or
   "unreachable · last seen X". No separate reachability logic lives in the
   widget.

## 4. Requests for files I do not own

### 4.1 Install the notification event (needed for §3.1)

The file is `kde/widget/org.coucou.panel/coucou-panel.notifyrc` (in this
package). KNotification only finds it as
`<data>/knotifications6/coucou-panel.notifyrc`:

```diff
--- /dev/null
+++ b/kde/integration/install-notifyrc.sh
@@ -0,0 +1,8 @@
+#!/bin/sh
+# KNotification looks for <componentName>.notifyrc in the data dir.
+set -eu
+install -Dm644 "$(dirname "$0")/../widget/org.coucou.panel/coucou-panel.notifyrc" \
+    "${XDG_DATA_HOME:-$HOME/.local/share}/knotifications6/coucou-panel.notifyrc"
```

and, for a distro build, the same file at
`/usr/share/knotifications6/coucou-panel.notifyrc`. Nothing else is needed: the
widget already sets `componentName: "coucou-panel"`, `eventId:
"coucou-request"`.

### 4.2 Confirm the service name

The Start button calls `systemctl --user start coucoud.service`. If Phase 1
settles on another unit name (`coucoud@…`, `coucou.service`), tell me and I will
change the one string in `Daemon.qml` (my file); nothing else depends on it.

### 4.3 A note, not a change: `Daemon1.Reaction`

The widget reacts to `Daemon1.Reaction` for gulp (a deny), dizzy (an expiry) and
love (an answer), and derives alert/happy from the model itself. If the real
daemon does not emit `Reaction` for resolutions, those three moods simply do not
play; nothing breaks. No contract change is requested: multiple pending requests
are handled with one card per request, which satisfies `Shown` per request.

## 5. Evidence

All logs are outside the repository, under `/tmp/opencode/coucou-final/` (the
final seven-run suite, plus `approval-queue-*`), `/tmp/opencode/notify3.log`
(the notification with and without the notifyrc; `final-*.log`,
`calls2*.log` for the page/action probes). They are synthetic fixture data only.
Nothing was committed; the only new paths are `kde/widget/` and this report.
