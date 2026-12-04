# Work package "mock 1.1": report

Date: 2026-12-04. Scope: `kde/mock/` only (plus this report). No git writes, no
commit; nothing outside `kde/mock/` was edited, no agent started, no hook
installed, no real profile touched, no file written outside the tests'
`NamedTemporaryFile` logs.

## Result

Done. The mock serves the three 1.1 interfaces from the contract XML, reports
`ContractVersion` `1.1`, has `chat`, `storage` and `voice` scenarios, and:

```
$ dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
Ran 52 tests in 48.055s
OK
```

The 32 new tests alone:

```
$ dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py \
    ChatBusTest StorageBusTest VoiceBusTest ScenarioElevenTest \
    StorageLogicTest ChatLogicTest
Ran 32 tests in 33.028s
OK
```

## Files

| File | Change |
|---|---|
| `kde/mock/coucoud-mock.py` | +951/−13: contract 1.1 (`CONTRACT = "1.1"`, seven interfaces in `wanted`), the three interfaces' methods and signals, `Chat`/transfer/voice logic, three scenarios, interface-aware dispatch, new log-safe argument shapes |
| `kde/mock/fixtures/default.json` | +231/−2: `chat` (3 models, seeded conversation, canned answer, demo prompts), `storage` (2 providers, 10 recent files, existing names per destination, fake sizes), `voice` (Hex, transcript, 4 dictations, 3 meetings); `coucou` gains a `gdrive` cloud target; snapshot contract string 1.1 |
| `kde/mock/test_mock.py` | +640/−3: 32 tests (25 bus, 7 pure unit); two existing assertions changed from `1.0` to `1.1` (see below) |
| `kde/mock/README.md` | +177/−12: the 1.1 interface table, `--chat-fail`, the three scenarios, full Chat/Storage/Voice sections with the refusal table, updated log/privacy notes, test count, "deliberately not done" |

## What was built

### Contract version and dispatch

- `CONTRACT = "1.1"`; `ContractVersion` and `Snapshot.contract` report it.
- `load_introspection` now requires `Chat1`, `Storage1`, `Voice1` as well, so a
  contract XML change still either works or stops the mock at start.
- `Status`'s `hex` member now reports `{"running": ..., "state": ...}` from the
  voice fixture instead of a hard-coded `false`.
- Handlers are resolved as `h_<Interface>_<Method>` first, then
  `h_<Method>`. `Status` and `History` exist on three interfaces, and the old
  dispatcher was member-name-only; the fallback keeps every 1.0 handler as it
  was.
- Caller checks added for `Chat1.Send/Reset/SetModel`,
  `Storage1.SetProject/FileTo/Upload/ShareLink` and
  `Voice1.StartDictation/MeetingToProject`.

### Chat (`org.coucou.Chat1`)

- `Models` serves the fixture's three models: `claude-code:default` (current,
  `kind: harness`), `anthropic:haiku` (`api`), and `local:ollama`, unavailable
  with `why: "Ollama is not running on localhost:11434"`. The current one is
  marked on every call.
- `Send` returns the assistant turn id at once. The user turn and the assistant
  turn (`done: false`) are in `History` immediately; `Delta` arrives word by
  word over about 2 s (chunked so any answer length stays near 2 s, at most 40
  chunks, joining back exactly); `Done` carries `{turn, model, text}` and the
  turn becomes `done: true`. Attachments are stored on the user turn and only
  counted in the log.
- `Stop` ends the stream with `Done` carrying the partial text and
  `"stopped": true`; a second Stop or a Stop after completion is a no-op; an
  unknown turn is `org.coucou.Error.NotFound`.
- One turn at a time per conversation: a second `Send` there is
  `org.coucou.Error.Refused`; another conversation is independent.
- `Reset` empties a conversation and keeps the model. `History` of an unseen
  conversation creates an empty one.
- `SetModel` refuses an unknown id (`Invalid`) and an unavailable one
  (`Unavailable`, message = its `why`). No signal exists for the choice, so a
  UI re-reads `Models`/`History`.
- `--chat-fail` makes every `Send` answer `Failed(turn, "mock: chat is
  unavailable (--chat-fail)")` after 50 ms, with no Delta/Done and no assistant
  turn.

### Storage (`org.coucou.Storage1`)

- `Status`: Dropbox `uptodate` (root `~/Dropbox`), Google Drive `unmounted`
  (rclone remote `gdrive:`, mount path). A Dropbox job flips the provider to
  `syncing` and back with `Changed` both times.
- `Projects`: the fixture's three, two with cloud targets; `coucou` has both
  Dropbox and Google Drive, and its first entry is `FileTo`'s default
  destination. `SetProject` validates the id (`[a-z0-9-]{1,40}`), absolute
  `folders`, relative `cloud` paths and a known provider, replaces or appends,
  emits `Changed` and returns the saved object.
- `Recent(project, limit)`: the ten fixture files, newest first, `""` = every
  project, limit 0 = 20, capped at 200.
- `FileTo` and `Upload` share one fake job: `JobProgress` every 120 ms with
  `{job, done, total, bytes, totalBytes, file}`, then `JobDone` with
  `{job, ok, files: [{from, to}]}`. Nothing is copied, moved or deleted.
- `TransferOptions` refusals, in contract order, as **D-Bus errors raised
  before a job id exists**: case-only name collision (`Refused`, even with
  `overwrite`), over 500 MB without `confirmLarge`, raw extension without
  `confirmRaw` (`xtc trr dcd lammpstrj nc h5 dump`), and `log.lammps`-style
  over 50 MB without `confirmRaw`. An existing exact name becomes `name (2)`,
  `(3)`… unless `overwrite`.
- Sizes are fake, from `storage.sizes` by basename, else 128 KiB:
  `big-run.npy` 700 MB, `traj.xtc` 15 MB, `log.lammps` 60 MB, `fig4.pdf`
  812 KB. The mock never stats a real file, so a UI demo needs no files.
- `ShareLink` returns `https://example.invalid/s/<sha256 prefix>` (reserved
  TLD, never resolves). `Reveal` logs only. `Upload` accepts
  `gdrive:Shared/...`; an unknown prefix is `NotFound`, a target without `:` is
  `Invalid`.

### Voice (`org.coucou.Voice1`)

- `Status` reports Hex `running`, the model, the shortcut, the dictation state
  and target, and the meeting state.
- `StartDictation` accepts `""`, `chat`, `session:<id>`; a second start is
  `Refused`, a malformed target is `Invalid`, an unknown session is
  `NotFound`. It emits `StateChanged`.
- `StopDictation` stays in `transcribing` for 1 s (a nested main loop, not
  `sleep`, so other calls and signals keep flowing), then delivers and returns
  the `VoiceResult`. `text` is present only for `""` and `chat`. A `session:`
  target appends a `dictation` step with the character count only — the
  transcript never appears in a signal or in the log (`delivered: "session"`).
  A `chat` target starts a chat turn, which streams like any other; if a turn
  is already streaming the result is `ok: false, delivered: "none", error:
  "chat-busy"`. Stop with nothing recording is `ok: false,
  error: "not-recording"`, not a D-Bus error.
- `CancelDictation` drops a recording or a pending transcription.
- `History`/`Meetings` read the fixture (4 dictations, 3 meetings), filter by
  app/text or title, and include `text` only with `withText`.
- `RecordMeeting` sets `recording` with a ticking `elapsedSeconds`;
  `StopMeeting` adds the meeting to the list (minutes ≥ 1).
- `MeetingToProject` exports `<title>.md` through the same job machinery, so
  progress arrives on `Storage1`; unknown meeting/project is `NotFound`.
- `OpenHex` only logs.

### Scenarios

| Scenario | Behaviour |
|---|---|
| `chat` | a random fixture prompt and its streamed answer every 9 s in the main conversation |
| `storage` | a fake one-file transfer into `coucou/demo` every 10 s (progress, done, provider `syncing`) |
| `voice` | record 2.5 s, transcribe 1 s, deliver into the chat, repeat every ~6 s |

## Decisions where the contract is silent

1. **`Stop` ends with `Done`** (partial text, `"stopped": true`), not `Failed`:
   a stopped turn is not an error and its text stays in history. Unknown fields
   are allowed by the contract.
2. **Transfer refusals are D-Bus errors, not failed jobs**, because every rule
   can be checked before a job exists and a UI then shows them in the drop
   handler. Jobs therefore always succeed in the mock.
3. **One turn at a time is `Refused`** (caller-check-style refusal), matching
   the "one answer wins" spirit.
4. **Duplicate names get ` (2)` before the extension** (`notes (2).md`), the
   Dropbox convention.
5. **A dictation Stop with nothing recording is data, not a D-Bus error**
   (`VoiceResult.ok = false`), because the method returns a VoiceResult and the
   contract lists an `error` field for exactly this.
6. **Fake sizes come from a fixture table**; the mock never opens a file.
7. **`SetModel` emits no signal** (the contract defines none), so a UI re-reads
   `Models`.

## How it was tested

Command (the brief's gate):

```
dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
→ Ran 52 tests in 48.055s, OK
```

New coverage, mapped to the brief:

| Brief requirement | Test |
|---|---|
| three models, one unavailable with `why`, current marked | `ChatBusTest.test_models_and_seeded_history`, `ChatLogicTest.test_ids_continue…` |
| Send streams word by word ~2 s then Done | `test_send_streams_deltas_then_done` (deltas join into Done's text; 1 s ≤ elapsed < 5 s) |
| `--chat-fail` makes every turn Failed | `test_chat_fail_makes_every_turn_fail` |
| Stop works | `test_stop_ends_the_stream_early`, `test_stop_of_a_finished_turn_is_harmless` |
| history kept in memory | same tests, plus `test_set_model_and_reset` |
| model choice / one turn at a time / caller check | `test_set_model_and_reset`, `test_one_turn_at_a_time`, `test_send_is_caller_checked` |
| Dropbox uptodate, Drive unmounted | `StorageBusTest.test_status_projects_and_recent` |
| two projects with cloud, ten recent files | same |
| FileTo/Upload fake job with progress and done | `test_file_to_runs_a_job_with_progress`, `test_upload_share_link_and_reveal` |
| case collision refusal | `test_case_only_collision_is_refused`, `StorageLogicTest.test_case_only_collision_refuses_before_anything_else` |
| >500 MB needs confirmLarge (fake size) | `test_large_and_raw_files_need_confirmation`, `test_large_and_raw_thresholds` |
| raw extensions need confirmRaw | same |
| overwrite / numbered copies | `test_numbered_copies_and_overwrite`, `test_numbered_copies_keep_the_extension` |
| ShareLink fake URL | `test_upload_share_link_and_reveal` |
| SetProject validation | `test_set_project_validation` |
| Voice Hex running; recording → transcribing → result | `VoiceBusTest.test_status_shape`, `test_dictation_pastes_when_no_target` (elapsed ≥ 0.9 s, chars, text) |
| `chars` only for a session target | `test_dictation_into_a_session_is_not_submitted` (no `text`, no transcript in the `Changed` signal) |
| chat target starts a chat turn | `test_dictation_to_chat_starts_a_turn` |
| meetings list of three | `test_history_and_meetings` |
| cancel and error results | `test_cancel_and_errors` |
| meeting record / export | `test_meeting_record_and_export_to_a_project` |
| scenarios `chat`, `storage`, `voice` | `ScenarioElevenTest` (three tests) |
| key format across the wire | the XML is the source of the node; every call above goes through the real signatures |

Privacy evidence: a 9 s `--scenario voice` run logs 4 lines, and the fixture
transcript appears in none of them (`grep -c "synthetic sentence"` → 0); chat
logs `textChars`/attachment count, storage logs `pathChars` and option keys,
never a path.

Two existing assertions were changed from `"1.0"` to `"1.1"`
(`ContractVersion`, `Status.contract`, `Snapshot.contract`). That is the
contract change the brief asks for, not a weakened test: everything else in the
20 pre-existing tests is untouched and passes.

## What is not done / does not work

- Chat answers are always the one canned sentence, for every model and prompt;
  no attachments are read, no provider, network or CLI is involved.
- Streaming pace is fixed (about 2 s per answer, ≤ 40 chunks); it does not
  follow the text length the way a real provider would.
- Storage never stat()s, reads, copies or deletes a file; `synced` flags and
  `Recent` never change after a transfer, and `Upload` "succeeds" even while
  Google Drive is `unmounted`.
- Jobs cannot fail: every refusal happens before the job id is returned, so
  `JobDone.ok` is always true here.
- `SetProject` does not check that `folders` exist (it must not touch the
  filesystem) and does not persist anything.
- The voice transcript is fixture text. The `no-speech` path exists in the code
  but no flag or fixture setting reaches it; `chars` is the length of the
  canned transcript.
- `RecordMeeting` only counts seconds; `MeetingToProject` writes a fake
  Markdown file through the fake job, not a real transcript.
- `OpenHex`, `Reveal` and `Focus` only log.
- `Daemon1.Status` was not extended beyond `hex.running`/`hex.state`; the rest
  of the status object is unchanged from 1.0.

## Requests for files I do not own

None are needed to build or test this package.

One note for the coordinator, not a request: `kde/dbus/CONTRACT.md`'s
`SessionsSnapshot` example still shows `"contract": "1.0"` while the daemon now
speaks 1.1 and `ContractVersion` says so. The mock reports `1.1` in both places.
If the coordinator prefers `Snapshot.contract` to stay 1.0, it is a one-line
change in `h_Snapshot`; the UI contract text only says a UI checks the major
number.
