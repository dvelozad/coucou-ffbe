# Work package: labui — report

Status: **done**, with the limits at the end. Only the files the brief lists
were created or edited; `main.qml` and `Daemon.qml` were not touched, and the
exact diffs for them are below. No git writes were made.

## What was built

| File | State | What it is |
|---|---|---|
| `kde/widget/org.coucou.panel/contents/code/lab.js` | new | Pure helpers: which sections exist, list caps, ages, calendar labels ("in 3 h", "tomorrow 09:00", "Fri 14:00", "2026-12-20 09:00"), mail rows and their when, calendar rows (next first, ended ones out), jobs grouped per cluster with the dashboard's own counts and tones, goal percentages, deadline tones ("urgent" under 2 days, "soon" under 7) and their labels, and nearest-first ordering. `.pragma library`. |
| `kde/widget/org.coucou.panel/contents/ui/LabPage.qml` | new | The Mission Control page: five foldable sections (Today, Mail, Jobs, Goals, Deadlines), `wantedHeight`, plain-text rendering, empty/unreachable/not-served states, a Refresh button, and the 60 s ask. |
| `kde/widget/org.coucou.panel/contents/ui/NavButton.qml` | +18 | One new mark, `"lab"`: a flag on a pole with a five-point star, on the same 24-unit canvas, 2 px stroke, drawn with the same `ink` and hover/current handling. |
| `kde/widget/tests/lab.test.mjs` | new | 9 `node --test` tests for `lab.js`. |
| `kde/widget/tests/lab-probe.md` | new | How the page was checked without a `Lab1` mock. |
| `kde/work/labui.REPORT.md` | new | This file. |

### The page

- Sections are folded open by default. A header click toggles one; the map
  (`{ "today": true, … }`) is written to `daemon.labFolded`, which is why a page
  switch and return keeps it while the popup lives (a `Loader` destroys the
  page on the way out; a property on the page would not survive).
- **Today** lists the next calendar rows, earliest first, with the label from
  `lab.js` and the place; ended events are left out. **Mail** shows the unread
  count when the dashboard gave one, then sender, subject and when (the ISO
  time when present, else the dashboard's own `when` label). **Jobs** are
  grouped by cluster: the summary's running/pending/failed counts (a `null`
  count is drawn as `—`, never as 0), `not answering` when `ok` is false, then
  the jobs with name, lowercased state coloured by tone (failed bold red,
  running green, waiting amber), elapsed, and "… more" per cluster. **Goals**
  show a progress bar when `done`/`total` say a percentage, plus the current
  and ideal text. **Deadlines** are nearest first; the label is colour-coded
  amber under 7 days and red under 2, and the days-left text is
  "3 d overdue" / "today" / "tomorrow" / "in 6 d" (the dashboard's `dueLabel`
  when it gave no number).
- Every string from the daemon is a `PlasmaComponents.Label` with
  `textFormat: Text.PlainText`; there is no `onLinkActivated`, no Markdown and
  no rich text anywhere on the page. A scan of the file finds no Label without
  the plain setting.
- States in words: "Waiting for Mission Control's first answer…", "Mission
  Control does not answer. The last answer was 12 min ago." (the last good
  sections stay, at 55 % opacity), "This Coucou does not have Mission Control
  yet.", and per section "The dashboard does not serve …" versus "Nothing on
  the agenda." / "No mail to show." / "No jobs." / "No goals." / "No
  deadlines.".
- `wantedHeight` is the content column's height clamped between 16 and 38 grid
  units, so a folded page is short and a full one is not a wall; it reacts to
  folding, to a new snapshot and to the states above.
- The page asks `daemon.loadLab()` in `Component.onCompleted`, whenever it
  becomes visible, when the daemon registers again, and once a minute while
  visible (the timer's `running` is `visible`). That is what keeps the
  daemon's five-minute attention gate open; nothing asks while the page is not
  shown. Refresh asks at once and updates the clock used by the labels.

### The daemon side (requested, not mine)

`Daemon.qml` gains `lab`, `labState`, `labFolded`, `loadLab()` and
`applyLab(json)`, plus a `Lab1.Changed` watcher; `main.qml` gains the header
button, the loader and its component. The exact diffs are under Requests.
`labState` is additive to the brief's list: it is how the header button hides
on a daemon without `Lab1` without polling a dashboard nobody is looking at.

## How it was tested

```
$ node --test kde/widget/tests/lab.test.mjs
# tests 9  # pass 9  # fail 0

$ node --test kde/widget/tests/*.test.mjs
# tests 158  # pass 158  # fail 0

$ /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
    kde/widget/org.coucou.panel/contents/ui/LabPage.qml \
    kde/widget/org.coucou.panel/contents/ui/NavButton.qml
no warnings on either
```

`kde/mock/coucoud-mock.py` has no `Lab1`, so the page was checked in a plain
`qml-qt6` window against a stub `daemon` object (the method
`kde/work/hookspage.REPORT.md` describes), offscreen, with a synthetic
snapshot: a meeting in an hour, one tomorrow, one on a weekday and one beyond
a week; a mail row with an ISO time and one with only `when`; two clusters,
one with `null` counts and one `ok: false`; a goal with and without a
percentage; deadlines at -3, +1 and +6 days. Details and the exact command are
in `kde/widget/tests/lab-probe.md`. Observed:

| Check | Result |
|---|---|
| Page loads, asks once | `loadLab()` called once at completion |
| `wantedHeight` with the full snapshot | 614 px |
| Section counts | today 2, mail 3, jobs 4, goals 2, deadlines 3 |
| Fold Goals | height 545 px, `daemon.labFolded.goals === true` |
| Loader off/on (a page switch) | the new page comes back with Goals folded |
| Unreachable snapshot | last sections still drawn, `reachable` false, 591 px |
| Snapshot with no sections | all five helpers `null`, counts -1 |
| `labState: "absent"` | page stays up, 288 px, no section rows |
| Refresh | one further `loadLab()` call |
| QML errors | none (only the offscreen platform-plugin line) |

The widget itself was also run: a scratch copy of the package with both
requested diffs applied, startup page forced to `"lab"` as `page-probe.py`
does, installed into a throwaway HOME, `plasmawindowed` on a private bus
against the mock's `calm` scenario. The page opened, `Daemon.loadLab()` ran
(`{"ev":"lab","reachable":false}` in the widget's notes), and there was no QML
error, warning or binding loop. The mock's dispatch has a catch, though: it
falls back to `h_Snapshot` for a member it has no handler for, so
`Lab1.Snapshot` answers with the *sessions* snapshot rather than an error. The
page therefore rendered its "no sections" states (a useful check that a
snapshot of the wrong shape raises nothing), but the absent-interface path was
only exercised by the stub. This is recorded in `lab-probe.md`.

## What does not work, plainly

1. **The page needs the two diffs below.** `main.qml` is what puts it in the
   header and the loader; `Daemon.qml` is what gives it `lab`, `loadLab()` and
   `labFolded`. Without them the file is not reachable and `daemon.lab` is
   undefined; the page is written to survive that (`snapshot === null`, no
   `loadLab`, no fold map) and shows "Waiting…", but it cannot show anything.
2. **No live Mission Control was read.** The daemon's own `lab` tests cover
   the HTTP path and the field mapping; this page was only given synthetic
   contract-shaped JSON. A real dashboard's text, orderings and edge shapes
   were not seen through the page.
3. **Not checked by eye.** The probe was offscreen: heights and structure, not
   the painted result. Screenshots need the desktop portal, which a private
   test bus does not have (the widget README records the same limit).
4. **No injected clicks.** Folding and Refresh were called through the page's
   own functions; the header `TapHandler` and the tool button were not driven
   by a synthetic mouse event.
5. **The absent-interface path is untested against the mock** for the reason
   above (the `h_Snapshot` fallback). On a real 1.6 daemon `Lab1` is absent
   and `loadLab` sets `labState = "absent"`; on the mock it "answers" with the
   wrong shape. If a mock test of that path is wanted, the mock needs a `Lab1`
   handler (or `Lab1` excluded from the `h_<Method>` fallback); that file is
   not mine.
6. **Calendar labels are local-time readings.** `calendar.start` has no zone
   ("2026-12-04T10:00"); `whenLabel` reads it as this machine's local time,
   which is what the dashboard means for the user. A clock in another shape is
   shown as it came. The "next items" filter is a heuristic: an event whose
   end is past is out, an event with only an old start is out after 12 h, and
   an all-day event before today is out.
7. **Job counts can be `null`.** A cluster whose dashboard summary gave no
   number shows `—` (the page never invents 0). `jobs.since` is empty by
   contract and is not shown; `elapsed` is. Cluster job rows are capped at 6
   per cluster here (the daemon caps the whole list at 40) with "… more".
8. **Nothing on the page acts.** `Lab1` is read-only in 1.7 (no `MarkRead`,
   `Capture`, `JobCancel`); mail rows are text, not links, and nothing opens a
   message. That is the contract and the brief, not an omission.
9. **The header button appears on a daemon without `Lab1` until it is first
   opened.** Availability is learned from the first `Snapshot` (to respect the
   attention gate, no dashboard is polled from the header); on a 1.6 daemon the
   button is there until one click makes `labState` "absent" and hides it. The
   alternative — asking on every daemon start — would poll a dashboard nobody
   is looking at.
10. **Observation, not this package:** `usageWatch` in `Daemon.qml` reads the
    **second** argument of `Usage1.Changed(json)`, which has one; the payload
    arrives as the first (as this package's `labWatch` handler uses). Usage
    updates delivered only through `Changed` may be dropped. I did not change
    it; it is outside my paths.

## Requests for files I do not own

### 1. `kde/widget/org.coucou.panel/contents/ui/Daemon.qml`

Adds the lab property and functions, clears them when the daemon goes away,
and watches `Lab1.Changed`. Tested by building the scratch widget with it
(the page opened and `loadLab` ran).

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/Daemon.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/Daemon.qml
@@ -339,6 +339,8 @@
         daemon.meetings = [];
         daemon.voiceNotice = "";
         daemon.voiceError = "";
+        daemon.lab = null;
+        daemon.labState = "unknown";
         daemon.touch();
     }
 
@@ -558,6 +560,45 @@
         daemon.usagePlans = data && Array.isArray(data.plans) ? data.plans : [];
     }
 
+    // ── Contract 1.7: Mission Control (Lab1) ────────────────────────────────
+    // The dashboard's last snapshot, or null before it answers. Its sections
+    // stay while the dashboard is away and `reachable` says whether the last
+    // poll got an answer. Folded sections live here, not in the page, so
+    // switching pages and coming back keeps them while the popup lives.
+    property var lab: null
+    property string labState: "unknown"
+    property var labFolded: ({})
+
+    /** Ask for the last snapshot; this is also what keeps the daemon polling. */
+    function loadLab() {
+        if (!daemon.registered || daemon.labState === "absent")
+            return;
+        daemon.call("org.coucou.Lab1", "Snapshot", [], function (json) {
+            daemon.applyLab(json);
+            daemon.labState = "ok";
+            daemon.note({ ev: "lab", reachable: daemon.lab !== null && daemon.lab.reachable === true });
+        }, function (error, message) {
+            if (daemon.isUnknownInterface(error, message)) {
+                daemon.labState = "absent";
+                daemon.lab = null;
+                daemon.note({ ev: "interface", name: "lab", available: false });
+                return;
+            }
+            // A failed read is not the popup's error band: Mission Control's
+            // own reachability is what the page shows, from the last snapshot.
+            daemon.note({ ev: "lab_error", error: String(error || "?") });
+        });
+    }
+
+    function applyLab(json) {
+        let data = null;
+        try { data = JSON.parse(String(json)); } catch (e) { data = null; }
+        if (!data || typeof data !== "object")
+            return;
+        daemon.lab = data;
+        daemon.labState = "ok";
+    }
+
     function handBack(requestId) {
         if (daemon.token === "" || requestId === "")
             return;
@@ -1630,6 +1671,17 @@
     }
 
     Watcher {
+        id: labWatch
+        service: daemon.service
+        path: daemon.objectPath
+        iface: "org.coucou.Lab1"
+        enabled: daemon.registered
+        // Lab1.Changed(json) carries one string, so the payload is the first
+        // argument; the second is for interfaces whose signal has two.
+        onChanged: function (json) { daemon.applyLab(json) }
+    }
+
+    Watcher {
         id: voiceWatch
         service: daemon.service
         path: daemon.objectPath
```

### 2. `kde/widget/org.coucou.panel/contents/ui/main.qml`

The header button, the page name in `pageHost.shown`, the `labLoader`, and the
`LabPage` component.

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/main.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/main.qml
@@ -705,6 +705,15 @@
                     badge: daemon.summary ? Number(daemon.summary.waiting || 0) : 0
                     onChosen: root.page = "home"
                 }
+                NavButton {
+                    mark: "lab"
+                    name: i18n("Mission Control")
+                    // Hidden once the daemon says it does not serve Lab1;
+                    // shown before the first read, which is what finds out.
+                    visible: daemon.labState !== "absent"
+                    current: root.page === "lab"
+                    onChosen: root.page = "lab"
+                }
                 // Hidden when the daemon says it does not serve Chat1: no
                 // button that opens a page the daemon cannot fill.
                 NavButton {
@@ -924,7 +933,8 @@
                                            : root.page === "detail" ? detailLoader.item
                                            : root.page === "new" ? newLoader.item
                                            : root.page === "chat" ? chatLoader.item
-                                           : root.page === "drop" ? dropLoader.item : voiceLoader.item
+                                           : root.page === "drop" ? dropLoader.item
+                                           : root.page === "lab" ? labLoader.item : voiceLoader.item
                 readonly property real wants: pageHost.shown && pageHost.shown.wantedHeight !== undefined
                                               ? Number(pageHost.shown.wantedHeight) : 0
                 // A page that only changed its mind about its height waits a moment
@@ -989,6 +999,12 @@
                     active: root.page === "voice"
                     sourceComponent: voicePage
                 }
+                Loader {
+                    id: labLoader
+                    anchors.fill: parent
+                    active: root.page === "lab"
+                    sourceComponent: labPage
+                }
                 }
             }
             }
@@ -1088,6 +1104,13 @@
         }
     }
 
+    Component {
+        id: labPage
+        LabPage {
+            daemon: daemon
+        }
+    }
+
     // The header's overflow menu: the Voice section lives here, out of the
     // row of primary pages.
     Controls.Menu {
```

### 3. Nothing else

`contents/config/main.xml` and `contents/config/config.qml` need no change
(the page has no settings). No daemon, D-Bus, contract or mock change is
requested. Optional, not needed: `kde/widget/README.md`'s table and tests list
would gain `LabPage.qml`, `contents/code/lab.js`, the `lab` mark and
`tests/lab.test.mjs` / `lab-probe.md`; the file is not mine.
