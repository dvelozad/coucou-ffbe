# Work package "voice" — report

Status: **complete for the brief's build and test items.** `org.coucou.Voice1`
is implemented in `kde/daemon/src/voice/`; all 35 voice tests pass inside the
full daemon suite (216 passed, 0 failed), clippy has no warning in `voice/`,
and the live read-only status check and a private-bus smoke test passed.
Nothing outside `kde/daemon/src/voice/` was created or edited: `main.rs`,
`Cargo.lock` and `git status` are clean (only the new folder is untracked).

No microphone was opened and no dictation, meeting or agent was started. The
real Hex was only read (`hex status --json`, `hex history --json`,
`hex meetings list --json`, `hex meetings search`, help texts); no live voice.

## Files built (all new)

| File | What it is |
|---|---|
| `kde/daemon/src/voice/mod.rs` | `Voice`: the daemon-side state Hex cannot know (the dictation target it started), the status poll on the brief's schedule, the dictation lifecycle and VoiceResult, History/Meetings mapping, meeting record/stop, the Markdown export, `OpenHex`, and `start()` which registers the interface and spawns the poll loop. |
| `kde/daemon/src/voice/hex.rs` | Hex's CLI behind the `Hex` trait (`run(args) -> Output`) with the real `Real` implementation (binary discovery, per-command timeouts, `kill_on_drop`), plus the pure JSON readers for `status`, `history`, `meetings list`, `meetings search` ids, transcript replies and error codes. |
| `kde/daemon/src/voice/deliver.rs` | `pane.send_text` over herdr's socket, one request per connection, pane id + text, never a submit key (rule 9). |
| `kde/daemon/src/voice/iface.rs` | `org.coucou.Voice1`: the ten methods and `StateChanged`, caller checks on `StartDictation` and `MeetingToProject`, `org.coucou.Error.*`. |
| `kde/daemon/src/voice/tests.rs` | The fake Hex, a fake herdr pane socket, the request-shape assertions, the XML conformance test and the gated live check. |

## Behaviour, method by method

| Method | Implementation | Test(s) |
|---|---|---|
| `Status` | A fresh `hex status --json` (5 s timeout) merged with the daemon's `target`; the saved model and shortcut survive Hex stopping; exact contract key set. | `status_merges_hexs_state_with_the_daemons_target`, `a_stopped_or_missing_hex_keeps_the_last_model_visible`, `the_interface_matches_the_frozen_xml` |
| polling / `StateChanged` | 2 s while a dictation or meeting is active **or** a UI asked within 30 s, else 30 s; a UI ask wakes the sleep (`Notify`); the signal fires only when the VoiceStatus JSON changes and carries no text. | `the_poll_is_fast_only_while_something_happens_or_a_ui_looks`, `state_changed_fires_once_per_real_change` |
| `StartDictation` | Target parsed as `""` / `chat` / `session:<id>`; a `session:` target must exist, have a pane and be local; refuses while another dictation records (so it never steals a shortcut dictation); then `hex dictation start --json`. Caller-checked. | `targets_are_checked_before_hex_is_asked_anything`, `start_refuses_to_steal_a_recording_the_user_began`, `start_reports_a_stopped_or_missing_hex_as_unavailable`, `start_marks_the_target_and_stop_to_focus_lets_hex_paste` |
| `StopDictation` (`""`) | `hex dictation stop --json`: Hex pastes at the focus as its shortcut does; `delivered: "pasted"`, `chars: 0` (Hex returns no text on that path). | `start_marks_the_target_and_stop_to_focus_lets_hex_paste` |
| `StopDictation` (`session:<id>`) | `hex dictation stop --print --json` (75 s timeout), then `pane.send_text` to the session's pane from the registry, no Enter; the text never comes back in the reply. | `a_session_target_is_typed_into_its_pane_not_submitted`, `a_failed_delivery_says_so_and_keeps_the_text_out_of_the_reply` |
| `StopDictation` (`chat`) | `stop --print`, and because there is no `Chat1` in this tree the text is returned in the VoiceResult (additive `text` field) with `delivered: "none"`, `error: "chat-unavailable"`. | `chat_returns_the_text_and_says_chat_is_not_in_this_build` |
| no speech / nothing recording | Exit 4 becomes `ok:false, error:"no-speech"`; stopping without a daemon-started target is `error:"not-recording"` without calling Hex. | `no_speech_is_a_voice_result_not_a_refusal`, `stop_without_a_start_is_not_recording` |
| `CancelDictation` | `hex dictation cancel --json`, target forgotten first; exit 3 (Hex stopped) is still success, because nothing can be recording. | `cancel_forgets_the_target_and_survives_a_stopped_hex` |
| `History` | `hex history --json --limit N --grep <query>`, entries reduced to `{at, app, chars, words}`, `text` only when `withText`; limit clamped 1–10 000. | `history_asks_for_counts_and_hides_text_unless_asked` |
| `Meetings` | Empty query: `hex meetings list --json --limit` (≤200). Non-empty: `hex meetings search` for ranking/ids, intersected with the structured list (duration comes from the list); if the text carries no id this build knows, a case-insensitive title filter. Rows are `{id, title, startedAt, minutes}` with minutes rounded to the nearest whole minute. | `meetings_list_when_the_query_is_empty`, `meetings_search_uses_hexs_ranking_then_the_structured_list`, `a_search_whose_text_carries_no_id_falls_back_to_titles` |
| `RecordMeeting` / `StopMeeting` | `hex meetings record --json` / `hex meetings stop --json`; `feature-off` becomes `Unavailable("meetings record: feature-off")`. | `recording_and_stopping_a_meeting_are_thin_hex_calls` |
| `MeetingToProject` | Exports `hex meetings show <id> --md` to a 0600 temp file named after the meeting id (never text), then hands it to `Storage1.FileTo`; that package is not in this tree, so the export is removed and the caller gets `org.coucou.Error.Unavailable`. Empty meeting/project are `Invalid`. Caller-checked. | `a_meeting_to_a_project_is_exported_0600_then_refused_without_storage` |
| `OpenHex` | `hex window show [pane] --json`; if Hex is not running, `hex start --json` (30 s) then the same call. Exit 2 (bad pane) is `Invalid`. | `open_hex_starts_hex_when_it_is_not_running`, `open_hex_reports_a_bad_pane_as_invalid` |
| errors | Each failure maps to the contract's `org.coucou.Error.*` names. | `the_errors_are_under_the_daemons_name` |
| delivery | Request is exactly `pane.send_text` with the pane and the text; a herdr error is `herdr-refused`, a missing socket `herdr-unavailable`, a stall `herdr-timeout`; no text is logged. | `deliver::tests::text_goes_to_the_pane_and_is_never_submitted`, `deliver::tests::a_refusal_and_a_missing_socket_are_distinct` |
| live | Real `hex status --json`, prints availability, state and model only. | `live_status_reads_the_real_hex` (gated) |

Parsing is unit-tested directly against Hex 3.5's real reply shapes (the four
`hex/` test families). The fake in `tests.rs` composes those shapes per test;
test text is synthetic ("hello there", "Test sync", "Test Model").

## How it was tested

Full daemon suite, throwaway home and runtime dir (the exact rule-4 pattern,
with fixed `CARGO_HOME`/`RUSTUP_HOME` so zsh does not expand them against the
throwaway `HOME`):

```sh
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud
```

Result: **216 passed, 0 failed** (35 of them voice: 25 in `tests.rs`, 8 in
`hex.rs`, 2 in `deliver.rs`). `build-daemon.sh clippy -p coucoud --all-targets`
reports **no warning in `voice/`**; `rustfmt --check` on the module tree is
clean.

Live read-only check against the real Hex 3.5.2 (throwaway home, with the real
CLI and data folder named so the CLI can reach the running instance; nothing
written):

```sh
HOME="$T" ... HEX_BIN=$HOME/.local/bin/hex \
  HEX_APPLICATION_SUPPORT_DIR=$HOME/.local/share/hex COUCOU_LIVE_HEX=1 \
  CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud live_status -- --nocapture
```

Result: `live hex: hex=running state=idle model=Parakeet Unified English`.

Private-bus smoke test, with the `main.rs` wiring applied temporarily (then
restored; see the request), a throwaway home and a test bus name so
`org.coucou.Daemon` was never claimed:

```sh
HOME="$T" ... COUCOUD_BUS_NAME=org.coucou.TestDaemon dbus-run-session -- sh -c '
  kde/target/debug/coucoud & pid=$!; sleep 1
  gdbus call --session --dest org.coucou.TestDaemon --object-path /org/coucou/Daemon \
    --method org.coucou.Voice1.Status
  gdbus introspect ... ; kill $pid'
```

Result: `Status` answered
`{"hex":"stopped","state":"idle","target":"","model":"","shortcut":"","meeting":{"state":"idle","title":null,"elapsedSeconds":null}}`
(throwaway home: the CLI could not reach the user's instance, which is the
correct `stopped`); introspection served exactly the XML's ten methods and
`StateChanged`; `StartDictation` from `gdbus` was refused with
`org.coucou.Error.Refused` by the caller check.

## Requests for files I do not own (exact diffs)

1. `kde/daemon/src/main.rs` — load and start the package (needed for anything
   to serve Voice1 in production):

```diff
@@ -5,6 +5,7 @@
 mod approvals;
 mod caller;
 mod companion;
 mod dbus;
 mod harnesses;
 mod herdr;
 mod registry;
+mod voice;
@@ -27,6 +28,7 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
     harnesses::start(&conn).await?;
     // After approvals (it listens to Approvals1), before the name is claimed.
     companion::start(registry.clone(), &conn).await?;
+    voice::start(registry.clone(), &conn).await?;
     dbus::claim_name(&conn).await?;
```

2. `kde/daemon/src/companion/mod.rs` line 190 — `Daemon1.Status`'s
   `hex.running` is hard-coded false today; `voice::hex_running()` reports the
   last poll's answer:

```diff
-            "hex": { "running": false },
+            "hex": { "running": crate::voice::hex_running() },
```

3. `kde/daemon/src/dbus.rs` line 72 (the no-companion fallback), same change:

```diff
-                "hex": { "running": false },
+                "hex": { "running": crate::voice::hex_running() },
```

After diff 2 or 3 lands, remove the `#[allow(dead_code)]` above
`voice::hex_running` (it is there only because nothing in the tree reads it
yet).

## What does not work, plainly

- **Nothing is wired yet.** With `main.rs` as it stands, the module is not
  compiled into the daemon; the request above is required. Tests and the
  private-bus smoke test were run with that wiring applied temporarily and then
  restored.
- **`MeetingToProject` always fails with `Unavailable`.** There is no
  `Storage1.FileTo` in this tree. The export path itself works and is tested
  (0600, content exact, removed after the refusal).
- **`chat` never reaches the chat.** There is no `Chat1` module in this tree,
  so the text is returned to the caller with `delivered: "none"` and
  `error: "chat-unavailable"`, as the brief allows.
- **Remote sessions are refused.** `herdr`'s socket client and its send-text
  helper are private to `Sessions1`, and the remote path would duplicate its
  CLI wrapper; a session whose machine is not `local` gets
  `Unavailable("remote session delivery is not available yet")` at start.
- **The `""` target returns no text and `chars: 0`.** Hex pastes at the focus
  itself and prints no transcript on that path, so the daemon cannot count it.
  The contract permits returning text for `""` but does not require it; the
  XML says Hex pastes as its shortcut does.
- **`Meetings` search is a text-reading compromise.** Hex's
  `meetings search` has no JSON output by design. The daemon reads meeting ids
  from its hit and "By meeting" lines and maps them to `meetings list --json`
  rows for duration; if a future Hex changes that text, the fallback is a
  title filter, not transcript ranking. A structured search API in Hex would
  remove the compromise.
- **`Status`'s `hex` field has three values only**, per contract: a Hex that
  answers with an unknown shape is reported `running` with state `idle`; a Hex
  that is installed but whose CLI cannot reach it is `stopped`. `unknown`
  capture states are mapped to `idle`, because the contract has no `unknown`.
- **No live voice was tried.** Dictation (speaking), meeting record/stop and
  live delivery into a real pane are the coordinator's to run with the user;
  my only live actions were read-only Hex queries.

One environment note: cargo 1.93 rewrites three blank lines in `kde/Cargo.lock`
on every build (a formatting change, no dependency change). I restored the
file by hand, so `git status` shows only `kde/daemon/src/voice/`.
