# Work package: chatui — report

Status: **done**, with the limits at the end. Only the files the brief lists
were created or changed; `main.qml`, `Daemon.qml` and the daemon itself were not
touched. No git writes were made.

## What was built

| File | State | What it is |
|---|---|---|
| `kde/widget/org.coucou.panel/contents/ui/ChatExtras.qml` | new | The chat's 1.8 calls, created by `ChatPage` and using `Daemon.call`: `ModelsOf`, `Regenerate`, `Persona`, `SetPersona`. Logs lengths and error names only, never the persona text. |
| `kde/widget/org.coucou.panel/contents/ui/ChatPage.qml` | +311/−12 | The model picker's second level, Regenerate on the last answer, and the Persona sheet. The existing look, streaming, attachments, history menu and composer are unchanged. |
| `kde/widget/org.coucou.panel/contents/ui/RecapPage.qml` | new | The Recap page: range pills, five large totals, per-day bars, three breakdown lists, the weekly recap in an `FFWindow`, `wantedHeight` and its own inline `Bus` for `Recap1`. |
| `kde/widget/org.coucou.panel/contents/code/recap.js` | new | The page's pure half: seconds/hours in words, decision totals, per-day rows, bar heights, the three breakdowns with their shares, week dates and failure sentences. |
| `kde/widget/org.coucou.panel/contents/code/chat.js` | +124 | New functions only: `providerOf`, `providerFor`, `extendedModelRows`, `cleanPersona`, `errorText`. `shownModels` and every existing function are untouched. |
| `kde/widget/org.coucou.panel/contents/ui/NavButton.qml` | +9/−1 | The one new mark, `"recap"`: a small bar chart on a baseline, same 24-unit canvas and 2 px stroke. |
| `kde/widget/tests/recap.test.mjs` | new | 8 tests for `recap.js`. |
| `kde/widget/tests/chat.test.mjs` | +81 | 6 tests for the new chat helpers. |
| `kde/work/chatui.REPORT.md` | new | This file. |

### 1. The model picker's second level

- The popup still lists the groups and provider rows as before (the hidden
  harnesses are already removed by `Chat.shownModels` in `Daemon.loadChat`, and
  that rule is untouched). Opening it unfolds the row of the model in use and
  reads that provider with `Chat1.ModelsOf`.
- A provider row now toggles: `▾`/`▸`, its `ModelsOf` rows under it, indented.
  The chosen one carries `✓` (both the current provider row and the submodel
  the daemon marks `current`). Choosing a submodel calls the existing
  `chatSetModel` with the `<provider>:<model>` id; the model button then shows
  the name `ModelsOf` gave that model, not the raw id (the daemon appends a
  catalogue row labelled with the id for a chosen submodel).
- **The provider field is used, not the id prefix.** A local model's id is
  `local:ollama` while its `provider` is `ollama`, and `ModelsOf` takes the
  provider field; `providerFor(models, id)` looks it up in the Models list and
  falls back to the prefix only for an unknown id. `extendedModelRows` does the
  same for each row. This was the one place a naive `id.split(":")` would have
  asked for the wrong provider.
- A list already read stays cached; a provider being read says "Reading the
  models…"; a failure says "Could not read this provider's models." in its row
  and the daemon's own sentence in a page notice. Nothing is swallowed.
- The list is drawn with the existing `Controls.Popup`/`ItemDelegate`; no style
  was changed, and the "Persona…" entry is the last row.

### 2. Regenerate

The last assistant turn (`Chat.lastAssistant`) gains a **Regenerate** tool
button beside **Copy answer**, disabled while a turn streams. The click calls
`Chat1.Regenerate` on the page's conversation; on success the page reads
`History` again (the old answer is gone and the new turn is streaming) and the
existing `Delta`/`Done`/`Failed` path draws the answer. A refusal (`Unavailable`
while streaming, `Invalid` when there is nothing to redo or a question's files
are gone) leaves the old answer in place and is shown in the page's notice.

### 3. Persona

- **Persona…** at the bottom of the picker opens a small modal sheet: the
  current text (read with `Persona()` when it opens), a wrapping text area
  bounded at 2,000 characters, **Save**, **Clear** and **Cancel**. The text is
  cleaned with `Chat.cleanPersona` before it is sent (a line break and a tab
  survive, other control characters are dropped, surrounding whitespace is
  trimmed, 2,000 characters at most); the daemon applies its own bound again.
- The sheet says what the contract says: the persona is given before the first
  question of a new conversation and to a regenerated answer; a provider
  already holding a history keeps the one it had.
- The text is never logged: `ChatExtras` records `chars` only, and the page
  sends it through `SetPersona` (caller-checked; the widget is `plasmashell`).

### 4. The Recap page

- **Today / This week / This month / All time** pills (the game's choice
  style), each a separate `Recap1.Stats` call. The week is a second call
  (`Recap1.Week`), so changing the range does not lose the week being read.
- Five large numbers: sessions, hours with agents (`hoursWorked`), decisions
  (all six outcomes added), answers, errors. A small line under the chart is
  the range's dates.
- One gold bar per local day from `byDay`, with errors stacked in red on top;
  zero days keep a one-pixel baseline. The chart is plain `Rectangle`s in a
  horizontally scrollable row, so a long `all` range keeps every day instead of
  merging days into invented buckets. First and last dates label it.
- The three breakdown lists (`byHarness`, `byMachine`, `byProject`) show the
  name (the machine's label where the daemon sends one), sessions, errors,
  time worked, and a small bar as a share of the busiest row.
- The weekly recap is an `FFWindow`: `‹` reads the previous week, `›` the next
  (disabled on the current week), the week's own dates across month and year
  ends ("30 Nov – 6 Dec 2026"), and the daemon's fixed fact lines as plain
  `Text`; an empty week shows "No activity this week.".
- States in words: "No activity in this range.", "This Coucou does not have a
  recap yet." (an older daemon's `UnknownInterface`), "Coucou is not running…",
  and a notice with the daemon's sentence for any other failure. The refresh
  button reads both calls again.
- **Its own bus, inline.** The brief says "its own `RecapBus`", but
  `contents/ui/RecapBus.qml` is not in the owned paths, so the bus is a `Bus`
  inline component inside `RecapPage.qml` with the same `daemon.call(...)`
  route the other pages use. Moving it to its own file is mechanical if the
  coordinator prefers that name.

### 5. The mark

`NavButton.qml` draws `"recap"` as three bars and a baseline on the existing
24-unit canvas (`6.5`, `12`, `17.5` at different heights), with the same
2 px round-joined stroke, `ink`, hover and current handling as the others.

## How it was tested

```
$ node --test kde/widget/tests/*.test.mjs
# tests 172  # pass 172  # fail 0        (chat 31, recap 8, the rest unchanged)

$ /usr/bin/python3 kde/widget/tests/card-click.py
{'ok': True, 'problems': [], ...}

$ qmllint -I /usr/lib64/qt6/qml
    contents/ui/ChatPage.qml  contents/ui/ChatExtras.qml
    contents/ui/RecapPage.qml contents/ui/NavButton.qml
no warnings on any
```

The page probes below are scratch files in `/tmp/opencode/chatui`, not in the
tree; each used a copy of the package with one `i18n`/`i18np` shim (Plasma
injects them, a plain host does not), and the repository package was never
modified.

**Chat page, with a stub daemon** (`qml-qt6`, offscreen). The stub served a
three-model `Models`, `ModelsOf` for the current provider, a persona, and
counted `SetModel`/`Regenerate`/`SetPersona`. Observed, no QML error or binding
loop:

| Check | Result |
|---|---|
| Picker before opening | 7 rows (3 group headers, 3 providers, Persona) |
| Opened on the current model | `expandedId` `claude-code:default`; `ModelsOf` called with `claude-code`; 3 submodels |
| Choosing Opus | `chatSetModel("claude-code:opus")`; button reads "Opus" |
| Regenerate on the last answer | `Regenerate` called; `History` read again |
| Persona sheet | loaded the stored text; Save sent `be kind to the reviewer` (the surrounding spaces trimmed) and closed |
| Last-answer id | `a1` |

**Recap page, with a stub daemon**: `Stats`/`Week` returned synthetic JSON
(12 sessions, 6.9 h, 12 decisions, 3 answers, 1 error; three days; one harness
row, one machine row, one project row; three facts). Observed, no QML errors:

| Check | Result |
|---|---|
| Initial calls | one `Stats("week")`, one `Week(0)` |
| Totals | `12`, `6.9 h`, `12`, `3`, `1` |
| Chart | 3 bars, maximum 6 |
| Breakdowns | 2 harness rows, machine shows "This computer" |
| Weekly card | 3 facts; "30 Nov – 6 Dec 2026"; offset 0 |
| Range change | `Stats("month")`, range echoed |
| Week arrows | `Week(1)`, `Week(2)`, back to `1`; the previous week's facts change |
| Failure | `Invalid` shows "bad range"; `UnknownInterface` sets the not-available state |
| `wantedHeight` | 582 px |

**In the real widget:** `page-probe.py --page chat --scenario chat` loaded the
modified ChatPage against the mock (contract 1.8, `ModelsOf` included): no QML
error or warning in the viewer log, and the model/history notes arrived. A
scratch copy of the package with the requested `main.qml` diff, forced to the
`"recap"` page, ran under `plasmawindowed` against the mock's `calm` scenario:
the loader, component and nav mark all loaded with no QML errors, and the page
made `Recap1.Stats` and `Recap1.Week` calls. The mock has no handlers for those
two methods, so it answered `org.coucou.Error.Invalid`; the page showed that
sentence (the notes record `recap_error` for both). No screenshot was possible
(the desktop portal is absent on a private bus, as the widget README records).

## What does not work, plainly

1. **The Recap page has no real data behind it in this package's tests.** The
   daemon on this checkout serves `Recap1` (contract 1.8), but the mock does not
   implement `Stats`/`Week`; the page was driven with a stub only. Against the
   mock it therefore shows the daemon's `Invalid` sentence, which is correct
   behaviour for an unserved method but not a data test. The daemon's own recap
   package has the statistics tests; this page consumes their documented shape.
2. **The chat picker's second level is only as good as `ModelsOf`.** The mock
   serves it and the stub tested the flow; a provider that answers `NotFound`
   or an unreadable list shows the error and keeps the previous model. A chosen
   submodel also appears as a top-level catalogue row because the daemon appends
   one for it (chatx report); it is relabelled from `ModelsOf`, so the picker
   has a current provider row and a current submodel row rather than one mark
   only.
3. **Persona on API providers is the first user turn's text**, not a real
   system message (chatx report): upstream builds its system prompt inside
   code this package cannot edit. A provider that weights the first message
   differently could treat it differently. Existing conversations keep the
   persona they began with; changing it does not rewrite a provider's history.
4. **Regenerate needs the question's files to still exist** (a documented
   refusal). The page shows the refusal and leaves the old answer; there is no
   "regenerate without the files" option.
5. **The persona field's 2,000 limit counts UTF-16 units** (the `TextArea`
   bound), while the daemon counts characters: a paragraph of wide characters
   is limited to 1,000 by the field. ASCII text matches.
6. **The per-day chart creates one bar per day.** `all` on a very long history
   makes a wide row inside a horizontal scroller (the page keeps every day
   rather than merging); a few thousand days would be heavy to create, though
   the history file is capped near 5 MB.
7. **The Recap page has no history actions.** `Recap1` is read-only in 1.8 (no
   "clear history", "keep a history" preference or share image, per the recap
   report); the page only reads.
8. **The header is tight with six marks.** Home, Mission Control, Chat, Drop,
   New and Recap plus the tool buttons fit the preferred popup width; at the
   24-grid-unit minimum the row is close to its limit. The coordinator may
   prefer to move Recap into the More menu, but the brief asked for a header
   mark.
9. **No separate `RecapBus.qml`.** See above: the bus is inline because that
   path is not in the owned list.
10. **Not checked by eye.** Both pages were loaded offscreen; heights, state and
    the absence of QML errors were checked, not the painted result.

## Request for a file I do not own

`kde/widget/org.coucou.panel/contents/ui/main.qml` — the Recap header button,
the page name, the loader and the component. `Daemon.qml` needs no change:
`ChatExtras` and the recap `Bus` call `Daemon.call` themselves. No config change
(the pages have no widget settings). Exact diff:

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/main.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/main.qml
@@ -736,6 +736,12 @@
                     current: root.page === "new"
                     onChosen: root.page = "new"
                 }
+                NavButton {
+                    mark: "recap"
+                    name: i18n("Recap")
+                    current: root.page === "recap"
+                    onChosen: root.page = "recap"
+                }
 
                 // Dictation into the chat or the session that is open; the
                 // button is only live where the text has somewhere to land.
@@ -934,7 +940,8 @@
                                            : root.page === "new" ? newLoader.item
                                            : root.page === "chat" ? chatLoader.item
                                            : root.page === "drop" ? dropLoader.item
-                                           : root.page === "lab" ? labLoader.item : voiceLoader.item
+                                           : root.page === "lab" ? labLoader.item
+                                           : root.page === "recap" ? recapLoader.item : voiceLoader.item
                 readonly property real wants: pageHost.shown && pageHost.shown.wantedHeight !== undefined
                                               ? Number(pageHost.shown.wantedHeight) : 0
                 // A page that only changed its mind about its height waits a moment
@@ -1005,6 +1012,12 @@
                     active: root.page === "lab"
                     sourceComponent: labPage
                 }
+                Loader {
+                    id: recapLoader
+                    anchors.fill: parent
+                    active: root.page === "recap"
+                    sourceComponent: recapPage
+                }
                 }
             }
             }
@@ -1110,6 +1123,13 @@
             daemon: daemon
         }
     }
+
+    Component {
+        id: recapPage
+        RecapPage {
+            daemon: daemon
+        }
+    }
 
     // The header's overflow menu: the Voice section lives here, out of the
     // row of primary pages.
```

Optional, not needed: `kde/widget/README.md`'s table would gain `ChatExtras.qml`,
`RecapPage.qml`, `contents/code/recap.js`, the `recap` mark and the two test
files; it is not mine.
