# Work package "approvals": report

Branch `p1-approvals`, worktree `$HOME/coucou-wt/approvals`. Owner: the
approvals worker. Not committed, as asked.

Everything I wrote is inside `kde/daemon/src/approvals/`. No other file changed
(`git status` lists only those paths). No git writes, no `~/.config`, no herdr
panes, no agent started, no package installed.

## What was built

| File | Lines | What it is |
|---|---|---|
| `approvals/mod.rs` | 751 | `Approvals`: the seam. `start()`, hook event → registry mapping, the sessions' blocked state, the pending list, signal emission, the per-request deadline timers, and the one-line/step helpers. |
| `approvals/queue.rs` | 878 | The queue: `Timings`, presenters, requests, and every rule that ends one. No I/O, no bus. |
| `approvals/relay.rs` | 249 | The Unix socket `$XDG_RUNTIME_DIR/coucou.sock`: path rules, 0600, same-uid check, stale-socket handling, one event per connection, the one-line reply. |
| `approvals/iface.rs` | 295 | `org.coucou.Approvals1`: a thin adapter, `caller_allowed`, click-evidence parsing, the decision log, the two signals. |
| `approvals/timefmt.rs` | 56 | RFC 3339 UTC (civil-from-days), no new dependency. |
| `approvals/tests.rs` | 650 | Socket tests with a fake relay client, registry/privacy tests, and the end-to-end tests with the real `coucou-hook` binary. |

`mod.rs` was the 12-line stub; the rest are new. `kde/daemon/Cargo.toml`,
`kde/Cargo.toml`, `kde/Cargo.lock`, `main.rs`, `dbus.rs`, `registry.rs`,
`kde/dbus/` and `windows/` are untouched. No dependency was added: the queue uses
`libc` (already a dependency) for `getrandom`, and `timefmt` avoids a date crate.

### Reuse of upstream's `pipe.rs`: not reused. Why

`coucou-core::pipe` is reachable and its wire protocol is what the relay speaks,
but it is the *app's* half: it expects a webview to acknowledge a card, keeps its
own pending map under an id it invents, and emits `hook` / `approval-expired` on
the shim bus. Reusing it would:

- put the 800 ms ack rule and the one-answer rule in two places — its own
  `wait_for_decision` and the presenter queue this brief requires — with two
  clocks and two ids per request;
- pull three subsystems owned by other packages into the approvals path
  (`herdr::observe`, `recap`, `session_window`), so the hook feed would emit
  herdr observations and session-window process snapshots from a module that does
  not own either;
- make "no presenter → close at once" a call to `pipe::decline`, which also logs
  and emits its own expiry event that would then need reconciling with
  `Resolved`.

What reuse would save is the transport itself: reading one JSON line and writing
one line (`relay.rs`, ~60 lines including the peer check). The risk it would
remove — protocol drift — is covered instead by the end-to-end tests, which run
the real `coucou-hook` from `windows/hook` against this server for allow, deny,
question and no-presenter. If upstream changes the wire format, those tests fail;
a merge does not.

### Behaviour, as built

- **Socket**: `$XDG_RUNTIME_DIR/coucou.sock` (fallback `/run/user/<uid>`), only
  when the directory is a real directory, owned by us, `0700` or tighter; the
  socket is `0600`; a peer whose `SO_PEERCRED` uid is not ours is dropped. A
  socket file that answers is never stolen; one left by a crash is removed.
- **Events**: every event becomes a registry update. Session key
  `local/<harness>/<session_id>`; harness from `coucou_agent` (validated
  `^[a-z0-9-]{1,24}$`) else `coucou_kind` (`agy_pre_tool` → `antigravity`) else
  `claude`; `kind` folds variants onto their base (`fcc-claude` → `claude`,
  `antigravity` → `agy`); `pane` from `herdr_pane`; source `hook`; `cwd`,
  `lastActivity`, `nativeId`, `startedAt`; state `SessionStart`→idle,
  `UserPromptSubmit`/`PreToolUse`/`PostToolUse`/`PostToolUseFailure`/subagents→
  working, `PermissionRequest`→blocked, `Stop`→done with `seen=false`,
  `StopFailure`→error, `Interrupt`→idle, `Notification`/`StatusLine`→unchanged;
  `SessionEnd`→remove, or state `gone` when `sources` still has `herdr`.
  Existing sessions are edited, never replaced, so herdr's `title`/`tab` survive.
- **Steps**: `PreToolUse`/`PostToolUse`/`PostToolUseFailure` only, `"<tool>
  <summary>"` with the summary being command, file path, path, pattern, url,
  query or description (first present), flat, at most 120 characters. A
  `Write`'s body, a prompt, a question's text and a `Read`'s contents never
  become a step.
- **Queue**: `Request` exactly as the contract shapes it (id `r-N`, session,
  kind, tool, command verbatim up to 2,000 chars, `questions` for a question
  only, `createdAt`, `expiresAt`, `canHandBack: true`).
- **Timers**: one small task per request sleeps exactly to its current deadline
  (800 ms for `Shown`, 108 s after `Shown`), so the windows are met to the
  millisecond rather than to a poll tick. A 250 ms sweeper stays as a safety net.
- **Decisions**: logged as
  `approvals: decision id=r-3 outcome=allow surface=widget pointer=mouse delay=807ms evidence_ms=800 caller=:1.7`.
  Refusals are logged with the reason and the D-Bus sender. The command text is
  never written to the log.
- **Antigravity**: its `PreToolUse` (tagged `agy_pre_tool`) is answered `ask`
  immediately, so its own prompt decides and the tool call is not delayed by the
  relay's 3 s first-line budget. Phase 1 has no Antigravity card (DESIGN 5.4 says
  shell-only); a card would need the `pending` line first.

## How it was tested

Every command below is the README's throwaway-home form. Tests that bind sockets
use a fresh `0700` directory under `$TMPDIR` and are removed afterwards.

```sh
cd $HOME/coucou-wt/approvals
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud
```

Result: **55 passed, 0 failed**, run three times after the last change (once from
a cold hook target, 6.6 s, then 0.41 s warm) to check the timing tests are not
flaky. The build
(`build -p coucoud`) produces no warning from this module; the remaining warnings
are pre-existing (`core/src/platform/linux.rs`, unused `registry.rs` items the
herdr package will use).

The end-to-end tests need `coucou-hook`. They use, in order: `COUCOU_HOOK_BIN`,
else a build of `windows/hook` made **outside the checkout**
(`CARGO_TARGET_DIR=/tmp/coucou-hook-test-target cargo build --release --locked
--offline -p coucou-hook`, cached), else `~/.local/bin/coucou-hook`. A cold run
therefore never depends on an installed binary, and writes nothing under
`windows/`.

Manual D-Bus check (not part of the suite; needs a private bus, so it was run by
hand under `dbus-run-session`), private `XDG_RUNTIME_DIR`, `COUCOUD_BUS_NAME=org.coucou.Test`:

```sh
dbus-run-session -- sh -c '
  coucoud & sleep 1
  busctl --user introspect org.coucou.Test /org/coucou/Daemon org.coucou.Approvals1
  busctl --user call org.coucou.Test /org/coucou/Daemon org.coucou.Approvals1 RegisterPresenter s widget
  # send one PermissionRequest on $XDG_RUNTIME_DIR/coucou.sock from python3, then:
  busctl --user call … Pending
  busctl --user call … Shown ss "$TOKEN" "$ID"
  busctl --user call … Decide ssss "$TOKEN" "$ID" allow "{\"surface\":\"widget\",\"pointer\":\"mouse\",\"msSinceShown\":10}"   # b false
  sleep 0.8
  busctl --user call … Decide ssss "$TOKEN" "$ID" allow "{\"surface\":\"widget\",\"pointer\":\"mouse\",\"msSinceShown\":800}"  # b true
'
```

Observed: introspection lists the 8 methods and 2 signals with the XML's
signatures (`Answer ssss→b`, `Decide ssss→b`, `Shown ss`, `HandBack ss`,
`Pending →s`, `Requested s`, `Resolved sss`); a 32-hex presenter token; `Pending`
returned the request
`[{"id":"r-1","session":"local/claude/live-1","kind":"permission","tool":"Bash","command":"touch marker",…,"canHandBack":true}]`;
`Decide` at 10 ms returned `b false`; at 800 ms `b true`, the socket client read
`allow\n`; `dbus-monitor` showed `Requested` then `Resolved("r-1","allow")`;
`Pending` was `[]` afterwards; the daemon log had the two lines below and no
command text.

```
approvals: refused Decide id=r-1 caller=:1.6 why=token, state, or under 600 ms
approvals: decision id=r-1 outcome=allow surface=widget pointer=mouse delay=807ms evidence_ms=800 caller=:1.7
```

## Contract rules, and the test that proves each

| Rule (CONTRACT.md) | Proven by |
|---|---|
| 1. No presenter alive → terminal at once, `Resolved(id,"terminal","")`, relay closed | `queue::no_presenter_ends_the_request_at_once`; `tests::no_presenter_closes_the_connection_at_once` (closes < 1 s with a 5 s ack window); E2E `tests::with_no_presenter_the_real_relay_asks_in_the_terminal` (real binary prints nothing and exits quickly) |
| 1. Presenters alive, no `Shown` within 800 ms → the same | `queue::a_card_that_is_never_shown_goes_to_the_terminal`; `tests::a_presenter_that_never_shows_the_card_hands_it_back` (asserts the close is at the deadline, not a tick later) |
| 1. After `Shown`, 108 s then `Resolved(id,"expired","")` | `queue::shown_stops_the_terminal_hand_back_and_expiry_ends_it`; `tests::a_shown_card_expires_and_the_terminal_takes_over` |
| 2. First of Decide / Answer / HandBack / terminal / expiry wins; later calls false | `queue::the_first_answer_wins_and_nothing_resolves_twice`; `tests::allow_reaches_the_relay_as_one_word` (one `Resolved`); `tests::the_relay_hanging_up_clears_the_card` |
| 2. `Resolved` exactly once | `queue::the_first_answer_wins_and_nothing_resolves_twice`; `tests::allow…` counts resolutions |
| 2. `Requested` always before `Resolved` | `queue::requested_comes_before_resolved`; live `dbus-monitor` trace above |
| 3. Nothing approved without a click: presenter token required, card shown | `queue::a_decision_needs_a_presenter_token_and_a_shown_card` |
| 3. `Decide` refused under 600 ms after `Shown` | `queue::a_click_too_soon_after_the_card_is_refused`; `tests::allow_reaches_the_relay_as_one_word` (refused before the click delay); live check above (`b false` at 10 ms) |
| 3. Eligibility is a button, not a word: a question is answered, a permission is decided | `queue::a_question_is_answered_never_allowed`; `queue::a_permission_request_is_never_answered_as_a_question` |
| 3. Presenter alive while `Heartbeat` within 5 s | `queue::a_presenter_lives_only_as_long_as_its_heartbeat`; `queue::shown_is_refused_from_a_dead_presenter_or_after_the_window` |
| 5. Relay closed by the agent → `Resolved(id,"gone","terminal")`, card cleared | `queue::the_relay_hanging_up_is_the_terminal_answering`; `tests::the_relay_hanging_up_clears_the_card`; E2E `tests::the_real_relay_prints_the_decision…` (the relay closes its side after the line) |
| Request shape, pending list, session state | `queue::the_pending_json_matches_the_contract`; `queue::a_permission_request_carries_no_questions_field`; `tests::allow…` (`Snapshot.pending` empty after), `tests::no_presenter…` (Blocked/terminal), `tests::two_cards_in_one_session_keep_it_blocked_until_both_end` |
| Signals and methods match the frozen XML | `iface::the_interface_matches_the_frozen_xml` (compares the served introspection with `kde/dbus/org.coucou.Approvals1.xml`, both directions) |
| Answer's wire shape is one the relay accepts | E2E `tests::the_real_relay_turns_an_answered_question_into_the_input_claude_code_reads` (upstream's `answers_fit` accepted it and produced `updatedInput`) |
| Allow / deny reach the agent | E2E `tests::the_real_relay_prints_the_decision_the_daemon_gave_it`, `…prints_a_denial` (the relay's own JSON, not ours) |
| Event → session mapping, harness precedence, pane, steps, Stop/StopFailure/SessionEnd | `mapping_tests::*`; `tests::a_tool_event_updates_the_session_and_gets_no_reply`, `tests::stop_done_and_stop_failure_error`, `tests::session_end_removes_unless_herdr_still_holds_the_pane`, `tests::antigravitys_pre_tool_use_is_answered_ask_at_once` |
| Privacy: no prompt, no file body, one-line steps only | `tests::a_tool_event_updates_the_session_and_gets_no_reply` (asserts the file's strings are absent from the session); `mapping_tests::a_step_is_a_tool_and_one_line_and_nothing_else` |
| Socket is private, one owner | `relay::the_socket_is_private` (0600), `relay::a_socket_that_answers_is_not_stolen`, `relay::a_public_runtime_directory_is_not_used` |

## What does not work, plainly

1. **The caller check is a stub.** `caller_allowed` returns `true` with the TODO,
   as the brief says. Until Phase 2 wires `/proc/<pid>/exe`, any program running
   as the user that calls `RegisterPresenter` can obtain a token, call `Shown`,
   wait 600 ms and `Decide`. That is the contract's most important protection and
   it is **not** in place; every Decide/Answer logs its D-Bus sender so a wrong
   decision is at least traceable.
2. **No Antigravity approval card.** `agy_pre_tool` is answered `ask` at once
   (its own prompt decides). No `pending` line is ever written, so Antigravity
   commands cannot be approved from a Coucou surface in Phase 1.
3. **No live agent has been run.** The brief forbids it; the coordinator's
   throwaway Claude Code session is the remaining test. So `PermissionRequest`
   from a real Claude Code, with a presenter and a real click, is untested live
   (its two halves are each tested: the real relay binary in the E2E tests, and
   the queue over D-Bus in the live check).
4. **Two-user refusal is not tested** (needs root). The uid check is exercised
   by code review only; the 0600 mode is asserted.
5. **A daemon killed mid-card** is not tested. The kernel closes the socket, and
   spike 4 measured the relay's 2 ms fallback; the daemon has no test for it.
6. **`Pending` and `pane.tab`.** The contract's `PaneRef.tab` is empty when the
   pane comes from `herdr_pane` (the payload has no tab); the herdr link fills it
   in, and an existing richer `PaneRef` with the same id is kept. `harnessLabel`
   comes from a small local table until the harness registry (DESIGN 5.4) exists.
7. **No `org.coucou.Error.*` from this interface.** Every method in the frozen
   XML returns a boolean or nothing, so an unknown token, a stale request or
   malformed answers are `false` (and a log line), not a D-Bus error. Raising
   `org.coucou.Error.Invalid` instead would need an XML change, which the contract
   forbids in Phase 1; flag it if the widget would rather see an error.
8. **The log is stderr.** Under systemd that is the journal; there is no log file,
   rotation or level control here (the service unit is another package).

## Requests for files I do not own

None are needed for this package. Two notes for the coordinator, not diffs:

- `main.rs` prints `BUS_NAME`, not the `COUCOUD_BUS_NAME` override, in its startup
  line. Cosmetic; I did not touch it.
- `main.rs` calls `approvals::start` before `claim_name`, and `start` binds the
  socket before returning, so a hook can connect in the sub-millisecond window
  before the name appears. No presenter can have registered that early, so the
  request correctly goes to the terminal; no change requested.
