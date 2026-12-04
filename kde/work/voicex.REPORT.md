# Work package "voicex" — report

Status: **complete** for the brief's daemon, widget, mock and test items. The
2.0 voice surface is served by `coucoud`, the Voice page has been rebuilt around
it, the mock serves the same methods, and the new tests pass (453 daemon tests,
51 of them voice; 179 widget JS tests; 67 mock tests; qmllint clean). No git
writes were made, and only the paths the brief lists were created or edited.

No live dictation, meeting or transcription was run against the real Hex: the
real CLI was only read (`status`, `vocabulary list`, `model list`, `settings
get`, one `transcribe` of a synthetic tone and one of an `espeak-ng` phrase,
which write nothing). The page was exercised against the mock on a private bus
in a scratch copy of the package.

## What was built

| File | State | What it is |
|---|---|---|
| `kde/daemon/src/voice/mod.rs` | +~330 | Vocabulary, AddWord, RemoveWord, Models, SetModel, Shortcut, PasteLast, Transcribe (job + 30 min limit + four at once), SearchMeetings; the shared job set and the `Transcribed` payload. |
| `kde/daemon/src/voice/hex.rs` | +~290 | Pure readers for `hex vocabulary list --json`, `hex model list --json` and `hex settings get … --json`; the 30-minute `transcribe` limit; a testable `Real::locate` (HEX_BIN, then `~/.local/bin/hex`, then PATH) and `Real::at` for a fake script. |
| `kde/daemon/src/voice/iface.rs` | +95 | The nine methods and `Transcribed(job, json)`; caller checks on AddWord, RemoveWord, SetModel, PasteLast and Transcribe. |
| `kde/daemon/src/voice/tests.rs` | +~430 | The new commands, refusals, job results, the four-job cap, ranked search, and a gated private-bus test of the real interface and signal. |
| `kde/dbus/org.coucou.Voice1.xml` | +54 | The same methods and signal, documented. The comment now names the 2.0 batch. |
| `kde/dbus/CONTRACT.md` | +100 | A new final section, "Added in 2.0: voice": the method/Hex table, the shapes, the caller-check rule, the file rules, and what was deliberately left out. |
| `kde/mock/coucoud-mock.py` | +~140 | The nine methods, `Transcribed`, synthetic vocabulary/model defaults, caller-check entries, length-only logging. |
| `kde/mock/test_mock.py` | +120 | Vocabulary add/remove/validation, models and SetModel, Shortcut/PasteLast, a real `Transcribed` job, search, and the caller check. |
| `kde/widget/org.coucou.panel/contents/ui/VoicePage.qml` | rewritten | The page: dictation button and state, target chips and shortcut, Recent (copy, paste last), Words, Meetings (record, search, send to project), Model chips, Transcribe a file with Copy, `wantedHeight`. |
| `kde/widget/org.coucou.panel/contents/ui/VoiceExtras.qml` | new | The page's own calls and its `Transcribed` watcher, through `Daemon.call`; no change to `Daemon.qml`. |
| `kde/widget/org.coucou.panel/contents/code/voice.js` | +112 | New functions only: `elapsedClock`, `wordCheck`, `vocabularyRows`, `modelRows`, `shortcutOf`, `fileLooksAudio`, `transcriptionResult`. |
| `kde/widget/tests/voice.test.mjs` | +85 | 7 new tests (15 in the file) for those functions. |
| `kde/work/voicex.REPORT.md` | new | This file. |

## The daemon, method by method

| Method | Implementation | Test(s) |
|---|---|---|
| `Vocabulary` | `hex vocabulary list --json`, `entries` → `[{term, soundsLike}]`. Hex's snake_case `sounds_like` and a camelCase variant are both read; empty rows are skipped. | `hex::tests::vocabulary_entries_keep_their_sounds_like_spellings`, `tests::vocabulary_lists_adds_and_removes_through_hex` |
| `AddWord` / `RemoveWord` | `hex vocabulary add <word> --json` / `remove`; trim, reject empty, a leading `-` (clap would read a flag), a control character, or more than 200 characters; Hex's errors map to `org.coucou.Error.*`. Caller-checked. | `a_word_hex_could_read_as_a_flag_is_refused_before_any_call`, `vocabulary_lists_adds_and_removes_through_hex`, the gated bus test |
| `Models` / `SetModel` | `hex model list --json` → `{id, name, languages, size, installed, selected}`; `hex model use <id> --json`, then a status poll so the page sees the new model at once. Only installed models are offered; Hex has the last word. SetModel caller-checked. | `hex::tests::the_model_list_carries_what_can_be_chosen`, `models_are_listed_and_set_model_polls_the_new_model` |
| `Shortcut` | The bound trigger in the last `status`, else `hex settings get dictation_hotkey --json` (Hex omits the listener's shortcut list on X11). Never an error: `""` when Hex cannot say. | `shortcut_prefers_the_bound_trigger_and_falls_back_to_the_setting` |
| `PasteLast` | `hex paste-last --json`, one call, no text returned. Caller-checked. | `paste_last_is_one_hex_call_and_its_failure_is_a_bus_error` |
| `Transcribe` | `hex transcribe <path> --json` in a background task. The path must be absolute, an existing regular file, and one of `.wav .m4a .mp4 .mov .caf .aiff .aif .mp3 .flac .ogg .oga .opus .webm` (case-insensitive); the reply is a `tr-<n>` job id, the text comes in `Transcribed`. 30-minute limit; at most four jobs. Caller-checked. | `transcribe_returns_a_job_and_the_text_follows_in_a_signal`, `transcribe_checks_the_file_before_hex_is_asked_anything`, `a_transcription_that_fails_or_times_out_is_a_job_result_not_a_bus_error`, `only_a_few_transcriptions_run_at_once` |
| `SearchMeetings` | `hex meetings search` for its ranking/ids, intersected with `meetings list --json` for duration; same `Meeting` rows as `Meetings`, at most 20, in Hex's order; empty query `Invalid`. | `search_meetings_returns_hexs_ranking_and_needs_a_query` (the old `meetings_search_uses_hexs_ranking_then_the_structured_list` still covers `Meetings(query)`) |
| `Transcribed` | `{ok, chars, text, error}`, emitted by the job task; text only on success. No text in `StateChanged`, no text in a log. | `transcribe_returns_a_job…`, the gated bus test (receives it over D-Bus) |
| privacy | Log lines carry only Hex's kind/exit code, job ids, counts and lengths; the `Transcribed` text stays in the signal and is never logged. | reviewed in the fixtures; mock tests assert a term and a path never reach the mock log |

Hex's real 3.6 shapes were used for the readers: `vocabulary list --json` has
`entries` with `term`/`sounds_like`; `model list --json` has `models` with
`installed`/`selected`; `transcribe --json` returns the same
`status: "transcript"` / `text` reply as `dictation stop --print`. The API-level
tests feed those shapes with synthetic text. Caveat: the user's real vocabulary
was empty, so a non-empty real entry was not observed; its field names come from
Hex 3.6's binary (`VocabularyEntry`, `term`, `sounds_like`) and the parser
accepts both `sounds_like` and `soundsLike`.

The fake `hex` script test is the brief's "on PATH in a throwaway home" case:
`Real::locate` takes the three environment values as arguments, so a throwaway
home and PATH containing a `hex` script are tested without `set_var("PATH")`
(the suite runs in parallel and the environment is process-global); a second
test then runs a fake `hex` script as a real child process and proves a word
with spaces and shell metacharacters arrives as one argument and is never
interpreted by a shell.

## The widget

- **Dictation**: a large gold button (red while recording) with a drawn
  microphone and a pulse ring; its state is idle, recording or transcribing,
  and it says where the text goes. Target chips are **At the cursor** (`""`,
  Hex's own paste) and **To the chat**. The shortcut is read with `Shortcut()`
  and falls back to `Status`; when Hex reports none the page says so.
  Cancel appears while recording.
- **Recent**: Hex's history (still text-hidden until opened), a **Copy** button
  per line (it reads the text first when only counts are held), **Paste last at
  the cursor**, and the existing Show/Hide text.
- **Words**: chips with the term and its sounds-like spellings, a **Remove**
  that asks twice (`Remove?`), and an **Add** field. `Voice.wordCheck` mirrors
  the daemon's refusals before the call.
- **Meetings**: Record / Stop with the title, state and elapsed clock;
  `SearchMeetings` via the search box (results replace the list until
  **Clear**); every row can be sent to the project chosen above it
  (`MeetingToProject`). **This was missing from the old page entirely**: the
  daemon has no `RecordMeeting`/`StopMeeting` wrapper in `Daemon.qml`, so
  `VoiceExtras` carries them.
- **Model**: one chip per model, its size, `not installed` greyed, the selected
  one lit; a click calls `SetModel` and reloads both the list and `Status`.
- **Transcribe a file**: `QtQuick.Dialogs.FileDialog` filtered to Hex's
  extensions, then the job; the text appears in a selectable box with
  **Copy**, its character count and "not saved to History". Errors read as
  sentences (`no-speech`, the 30-minute stop, a Hex that is missing, a file Hex
  cannot read).
- **Degrading**: if a daemon answers `UnknownMethod` to any 2.0 call, Words,
  Model and Transcribe are hidden (the 1.1 page still works). If Voice1 is
  absent entirely, the existing "does not have voice yet" message stands.
- `wantedHeight` is the body's implicit height plus padding; the probe measured
  **924 px** with the default grid unit, with no binding-loop warning.
- `VoiceExtras` is an `Item` (not `QtObject`) only because it hosts its own
  `DBus.SignalWatcher` for `Transcribed`: `Watcher.qml` is shared and does not
  declare that member, and `Daemon.qml` was not to be changed. The page passes
  `playing`/`animationLevel` defaults for now (see the request).

## How it was tested

All commands from the repository root, with a throwaway home/runtime directory.
The README's zsh warning is real: `CARGO_HOME`/`RUSTUP_HOME` are given as fixed
paths, or the prefix list expands them against the throwaway `HOME`.

```sh
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud
```

Result: **453 passed, 0 failed, 1 ignored** (the ignored test is not from this
package). The voice filter alone:

```sh
… linux/kde/build-daemon.sh test -p coucoud voice::
# 51 passed; 0 failed
```

The private-bus end-to-end test (opt-in, run alone so the process-global caller
allow-list is not shared):

```sh
… dbus-run-session -- env … COUCOUD_TEST_BUS=1 \
  linux/kde/build-daemon.sh test -p coucoud the_voice_surface \
  -- --test-threads=1
# 1 passed: Status, Vocabulary, Shortcut, AddWord refused then allowed,
# Transcribe → Transcribed(job, json) with the text.
```

The built daemon was also smoke-tested on a private bus with a fake `HEX_BIN`
that does not exist (`COUCOUD_BUS_NAME=org.coucou.TestDaemon`): introspection
served `Vocabulary`, `AddWord`, `RemoveWord`, `Models`, `SetModel`, `Shortcut`,
`PasteLast`, `Transcribe`, `SearchMeetings` and `Transcribed`;
`Shortcut` answered `""`; `Vocabulary` answered
`org.coucou.Error.Unavailable: hex-missing`; `AddWord` from `gdbus` answered
`org.coucou.Error.Refused`; `Status` kept its exact shape.

```sh
dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
# Ran 67 tests … OK

node --test kde/widget/tests/*.test.mjs
# tests 179, pass 179, fail 0

/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
  kde/widget/org.coucou.panel/contents/ui/VoicePage.qml \
  kde/widget/org.coucou.panel/contents/ui/VoiceExtras.qml
# no warnings
```

`build-daemon.sh clippy -p coucoud --all-targets` reports **no warning under
`daemon/src/voice/`**; `rustfmt --check` on the module tree is clean.

The page itself was run in a scratch copy of the package (throwaway home,
private bus, mock, `plasmawindowed`) through
`kde/widget/tests/page-probe.py --page voice`; the probe copies the package and
never writes into the repository. Five runs:

| Probe | Result |
|---|---|
| Load against the mock | `ok`, no QML errors; `Vocabulary` (3 terms), `Models` (3, two installed), `Shortcut` (14 chars) called; History and Meetings read. |
| Interactions | add "Zephyr", search "storage" (1 row), transcribe a synthetic `.wav` (`tr-1`, 105 chars, `Transcribed` `ok`), remove twice, set model `parakeet_v2`, record and stop a meeting — all reached the mock and reported success. |
| Dictation | target `chat`, start → `recording`, stop → `delivered: chat`, then `PasteLast` → `pasted: true`; no QML errors. |
| Height | `wantedHeight` 924 px with the default grid unit; no binding loop. |
| A daemon without Voice1 (`--degrade`) | no QML errors; the page reported voice unavailable and hid the 2.0 sections. |

The probes printed `COUCOU` notes only (counts, lengths, states). The window
was on screen for 6–14 s per run; no user file or setting was touched.

The real Hex was read once with the gated live test:
`live hex: hex=running state=idle model=Parakeet Unified English`.

## What does not work, plainly

1. **`Transcribed` puts the transcript text on the session bus.** The brief's
   signal shape requires it, and a signal is broadcast to every listener on the
   bus; the caller check gates who may *start* a job, not who may listen. The
   daemon logs nothing, but another session-bus client can read the signal. A
   private reply (a method the caller polls, or a per-caller destination) would
   be needed to close that; it is a contract change, so it was not made.
2. **A finished transcription is lost if the page closes while it runs.** The
   result exists only in the signal; `Daemon.qml` keeps no last result and the
   page is destroyed on a page switch. The user must stay on the page to see
   the text; a daemon restart mid-job leaves the page's "Transcribing…" line
   until it is reopened. A "last transcription" reader would fix both; not in
   the brief.
3. **The recording pulse is decorative.** Hex's `status` carries no microphone
   level (`capture` has only state, recording and pending jobs), so the ring is
   a heartbeat, not a meter.
4. **`SearchMeetings` returns rows, not matched passages.** Hex's search prints
   text; the daemon maps its meeting ids to the structured list. The page shows
   titles and lengths, not the matching snippets or their ranks. The cap is 20.
5. **No snippets, transformations or styles.** Hex has no JSON command for
   them (`hex commands` only initialises/checks the workspace; the style is a
   setting with no list/apply command), so no method was invented and Hex's
   files are untouched, as the brief requires.
6. **`AddWord` cannot set sounds-like spellings.** The brief's signature is
   `AddWord(word) -> b`, so the page cannot pass Hex's `--sounds-like` list;
   existing spellings are shown but new ones need Hex's own window.
7. **`Shortcut` on X11 shows Hex's stored spelling** (`control+option+space`),
   because the listener's bound list is omitted there. It is the same shortcut,
   not a prettified `Ctrl+Alt+Space`.
8. **Vocabulary and Models need Hex running.** Both are Hex control commands;
   when Hex is stopped the page shows `hex-not-running` rather than a cached
   list. `History`/`Meetings` still read from disk.
9. **At most four transcriptions at once, and 30 minutes is a hard stop.** A
   fifth call is `Unavailable`; a job that hits 30 minutes is killed and reports
   `hex-timeout`, with no partial text.
10. **The page's animation settings are defaults.** `main.qml` passes only
    `daemon`; the page assumes `playing: true` and `animationLevel: "full"`, so
    its pulse ignores the widget's animation setting until the request below
    lands.
11. **A partially old daemon is only simulated by absence.** The
    `UnknownMethod` fallback is in the page, but the probe's degraded run had no
    Voice1 at all; a real 1.1 daemon that serves Voice1 without the 2.0 methods
    was not available to test.
12. **Not checked by eye.** All page checks were programmatic (the scratch
    probe); spacing, contrast and the pulse's look were not reviewed visually.
13. **The mock does not transcribe.** Its `Transcribe` checks the path and
    extension and returns the fixture's synthetic sentence after 0.4 s; it does
    not run a model.

## Requests for files I do not own

1. `kde/widget/org.coucou.panel/contents/ui/main.qml` — pass the animation
   settings to the page (the page has defaults, so this is cosmetic):

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/main.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/main.qml
@@ -1119,6 +1119,8 @@
         id: voicePage
         VoicePage {
             daemon: daemon
+            animationLevel: root.animationLevel
+            playing: root.animationsAllowed && root.expanded
             onBack: root.page = "home"
         }
     }
```

2. **Contract version.** The brief calls this batch 2.0 and the new section and
   the XML comment say so, but `kde/daemon/src/main.rs` still reports
   `CONTRACT = "1.9"`, the head of `CONTRACT.md` still says 1.9, and the mock's
   `CONTRACT` (and its `ContractShapeTest`) also say 1.9. I did not touch those
   files. If 2.0 is the intended version, they need to move together; if the
   additive rule (new methods = minor) is preferred, the section title and the
   XML comment should say 1.10 instead. Either is a one-line decision for the
   coordinator.

3. `kde/mock/README.md` — it lists the served interfaces and scenarios but not
   the new voice methods or the synthetic vocabulary/model defaults (which live
   in `coucoud-mock.py` because `fixtures/default.json` is not in this brief's
   paths). A paragraph there would help the next UI developer.

4. `kde/widget/README.md` — its package table still describes `VoicePage.qml`
   as "Hex's state, recent dictations … meetings → a project"; the page now also
   has Words, Model, Transcribe and the dictation button, and `VoiceExtras.qml`
   is a new file in the table.

`Daemon.qml` and `Watcher.qml` need no change: the page's 2.0 calls and its
`Transcribed` watcher are in `VoiceExtras.qml`.
