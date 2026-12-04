# Work package: voicex (dictation and meetings: everything Hex can do, on one page)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

Voice goes through Hex (`~/.local/bin/hex`, a JSON CLI: `hex --help`, `hex
<command> --help`, every command takes `--json`; read its `docs/cli.md` if it
ships one). The daemon's `org.coucou.Voice1` (`kde/daemon/src/voice/`,
`kde/work/voice.REPORT.md`) covers status, dictation, history and meetings.
Upstream's Flow (docs/kde/FEATURES.md 5.1–5.3) has more: vocabulary,
snippets/transformations, styles, the dictation shortcut, model choice,
paste-last, transcribe a file, meeting search.

1. **Daemon** (in `kde/daemon/src/voice/`, additive, contract 2.0):
   `Vocabulary() -> s`, `AddWord(word s) -> b`, `RemoveWord(word s) -> b`;
   `Models() -> s` and `SetModel(id s) -> b`; `Shortcut() -> s` (read only:
   what the dictation shortcut is); `PasteLast() -> b`; `Transcribe(path s) ->
   s` (a job: returns a job id, the text arrives by a `Transcribed(job, json)`
   signal; the file must exist and be audio or video by extension; 30 min
   limit); `SearchMeetings(query s) -> s`. Every change (AddWord, RemoveWord,
   SetModel, PasteLast, Transcribe) is caller-checked. Map each to the Hex
   command that does it; where Hex has no such command, say so and leave the
   method out rather than editing Hex's files. Tests with a fake `hex` script
   on PATH in a throwaway home (the existing voice tests show how); **never
   change the user's real Hex settings, vocabulary or model while testing**:
   only read-only commands may run against the real Hex, and only by hand.
2. **Widget**: redesign `contents/ui/VoicePage.qml` in the popup's current
   language (read `NewSessionPage.qml`, `ChatPage.qml`, `FFWindow.qml`,
   `NavButton.qml`; reuse the `Step`/`Choice` component style): a large
   dictation button with its state (idle, recording with a level pulse,
   transcribing), where the text goes; the shortcut shown; Recent (history,
   copy a line, paste last); Words (vocabulary chips, add, remove asked
   twice); Meetings (record/stop, list, search, send one to a project, which
   exists as `MeetingToProject`); Model (choice chips); Transcribe a file
   (pick, then the text with Copy). `wantedHeight` like the other pages. The
   D-Bus calls the page needs that `ui/Daemon.qml` lacks: write them in a new
   `contents/ui/VoiceExtras.qml` object the page instantiates (as
   `ChatExtras.qml` does), so no change to `Daemon.qml` is needed. Pure
   helpers in `contents/code/voice.js` (new functions only) with tests in
   `kde/widget/tests/voice.test.mjs` (additions).

## You own

`kde/daemon/src/voice/**`, `kde/dbus/org.coucou.Voice1.xml`, a new section
"Added in 2.0: voice" appended to `kde/dbus/CONTRACT.md`,
`contents/ui/VoicePage.qml`, `contents/ui/VoiceExtras.qml`, additions to
`contents/code/voice.js` and `kde/widget/tests/voice.test.mjs`, the mock's
voice parts (`kde/mock/coucoud-mock.py`, `test_mock.py`).

## Report

`kde/work/voicex.REPORT.md`, as README rule 9 says.
