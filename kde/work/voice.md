# Work package "voice": org.coucou.Voice1 through Hex

## You own
`kde/daemon/src/voice/` (create it). Same rules as the other daemon packages.

## Context
`kde/dbus/org.coucou.Voice1.xml`, CONTRACT.md 1.1 (VoiceStatus, VoiceResult,
rule 9). `kde/spikes/5-hex/REPORT.md` (what was proven: `hex transcribe`,
`hex dictation start|stop --print --json`, text into a herdr pane with
`pane send-text`). Hex's CLI: `hex --help`, `hex <command> --help`; every
command takes `--json` and exits 3 when Hex is not running. Hex runs as the
user service `hex.service`. Delivery into a session goes through the herdr
module: use `crate::herdr` if it exposes a send-text helper, otherwise call the
herdr socket API's `pane.send_text` yourself with the session's pane (read the
pane from the registry) and say so in the report.

## Build
1. `Status` and `StateChanged`: poll `hex status --json` every 2 s only while
   a dictation or meeting is in progress or a UI asked within the last 30 s;
   otherwise every 30 s. Never log transcript text.
2. `StartDictation(target)`: `""` → `hex dictation start` (Hex pastes as its
   shortcut would); `session:<id>` and `chat` → `hex dictation start` and, on
   stop, `hex dictation stop --print --json`, then deliver: to the session's
   pane with send-text (not submitted, rule 9) or as a `Chat1` turn (call the
   chat module's API if it exists in your tree, else return the text in the
   VoiceResult with `delivered: "none"` and say so). Handle `no-speech` (exit 4).
3. `History` (`hex history --json`, text only when `withText`), `Meetings`
   (`hex meetings list --json`, search with `hex meetings search`),
   `RecordMeeting`/`StopMeeting`, `MeetingToProject` (export the transcript as
   Markdown to a temp file, then call the storage module's FileTo if it exists
   in your tree; otherwise return `org.coucou.Error.Unavailable`).
4. `OpenHex(pane)` → `hex window` with the pane.
5. Caller checks on `StartDictation`, `MeetingToProject`.

## Tests
Hex behind a trait with a fake (canned JSON from the real commands' shapes,
with synthetic text); no microphone in tests. A live read-only check gated
behind `COUCOU_LIVE_HEX=1`: `Status` against the real Hex, printing state and
model name only. No live recording: the coordinator does that with the user.

## Done when
Tests pass; the report maps each method to its test.
