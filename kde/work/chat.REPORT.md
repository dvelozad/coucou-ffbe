# Work package "chat": report

`org.coucou.Chat1` in the daemon. Everything new is under
`kde/daemon/src/chat/`; `main.rs` and Cargo are untouched in the tree (the
registration diff is at the bottom). Nothing was committed.

## What was built

| File | What it does |
|---|---|
| `chat/mod.rs` | The service: conversations, turn ids, one turn at a time, the turn task, streaming, Stop/Reset/SetModel, persistence, replay of a saved conversation into upstream's provider history, signal recording. |
| `chat/models.rs` | The `ChatModel` catalogue (pure data), ids → routes, and the "which model is current" fallback that mirrors upstream's `cli_relay::uses_subscription`. |
| `chat/provider.rs` | `Environment` (settings, key **presence**, CLI presence), `Backend` (models + one turn), the real backend over `coucou-core`, the model-server probe, and the fixed doubles the tests use. |
| `chat/harness.rs` | Claude Code print mode (`claude -p`) and the two variants, using the harness registry's launch command and config dir. |
| `chat/attach.rs` | Attachment validation and the prompt/context building upstream expects. |
| `chat/store.rs` | `~/.config/coucou/chat.json` (model choice) and `~/.local/share/coucou/kde-chat/<conversation>.json` (text, 0600, atomic write). |
| `chat/iface.rs` | `org.coucou.Chat1`, a thin adapter; `BusError` under `org.coucou.Error.*`; the XML conformance test. |
| `chat/tests.rs` | 18 tests: a fake provider, no network and no CLI. |

### Model list (`Models`)

14 rows, in a stable order, exactly one `current`:

`claude-code:default` (harness, the `claude` registry entry),
`fcc-claude:default`, `claude-omni:default`, `anthropic:default`,
`openai:default`, `openai:subscription`, `google:default`,
`google:subscription`, `openrouter:default`, `cursor:subscription`,
`copilot:subscription`, `ollama:default`, `lmstudio:default`,
`custom:default`.

- `kind` is `harness`, `api`, `subscription` or `local`; `why` is `""` when
  available, else `"no API key"`, `"not installed"`, `"not connected"` or
  `"server unreachable"`.
- Availability is only ever "present": `secrets::present` for keys, the CLI
  lookup for tools, the launch command for harnesses, and a 2 s `/v1/models`
  probe (three in parallel) for the model servers. No secret value is read or
  returned.
- The `claude` harness is exposed as `claude-code:default` with provider
  `claude-code`, matching the contract's ChatModel example and the brief's live
  test. The variants keep their registry ids (`fcc-claude:default`,
  `claude-omni:default`).
- The current model is `chat.json`'s id if this build still knows it; otherwise
  the model upstream's settings would route to (`chat_provider`,
  `chat_subscriptions`, key presence), and the first available row as the last
  resort.

### Harness models: how the decision was made

Only `claude`, `fcc-claude` and `claude-omni` get a harness model, as the brief
says. They are the three registry entries with `kind = "claude"`, i.e. Claude
Code with another config directory, and the brief states they take `-p`. The
arguments are upstream's own (`claude_code.rs`): `-p --output-format json
--model … --system-prompt … --tools … --allowedTools … --add-dir …
--setting-sources "" --strict-mcp-config --no-session-persistence
--disable-slash-commands`. `CLAUDE_CONFIG_DIR` is set to the registry entry's
`config_dir` so a variant answers as itself. `--output-format json` is not a
stream, so one harness answer is one Delta (Done carries the final text).

No harness model was added for `codex`, `opencode`, `agy` or `gemini`: the
brief does not give their print flags and says not to guess. `codex` and
`agy`/`gemini` remain reachable through upstream's subscription models
(`openai:subscription`, `google:subscription`), which use `cli_relay.rs`'s
already-tested flags.

### Turns

- `Send` validates the conversation id, attachments, text and model id, appends
  the user turn and an unfinished assistant turn, saves, then spawns the turn
  task. It returns the assistant turn id (the id `Delta`/`Done`/`Failed`
  carry) before any provider work. The user turn has its own id, as in the
  contract's ChatHistory example.
- `Delta` is **incremental** text, in order. Local model servers stream (their
  "visible so far" is diffed to a suffix); API, CLI and harness answers arrive
  whole and are one Delta. `Done.json` is `{turn, model, text}` (no `usage`:
  upstream's `ChatReply` has none). The stored answer is replaced by Done's
  final text, so a compromised streamed preview cannot drift.
- `Stop` cancels: it removes the active turn (dropping the cancel sender drops
  the provider future, and `kill_on_drop` kills a CLI child), saves the partial
  answer with `done: false`, and emits `Failed(turn, "stopped")`. The contract
  has no "Stopped" signal; `Failed` is the only terminal one available.
  Unknown turn ids are a no-op (a UI may press Stop after Done).
- A second `Send` in the same conversation is refused with
  `org.coucou.Error.Unavailable` ("a turn is already running"), not queued.
  Different conversations run concurrently.
- On failure the partial answer stays with `done: false`; on success
  `done: true`. `replay` rebuilds upstream's provider history from completed
  pairs only, skipping a failed exchange.
- `Reset` cancels the active turn (`Failed(…, "reset")`), clears memory and the
  saved file, and resets upstream's provider state. `SetModel` accepts any id
  this build knows (available or not — a key can be added later) and writes
  `chat.json` atomically, 0600.
- Conversations are bounded in memory (64, LRU, idle only); `History` reads a
  saved conversation without caching it, so browsing cannot grow memory.
- All conversation writes take the conversation state lock, so a finishing turn
  and a new Send cannot overwrite each other's snapshot.

### Persistence: `chat.json`, not the companion's store

`companion/settings.rs` owns `kde.json` and refuses unknown keys, so widening
it would mean editing another package's file. The chat therefore uses
`~/.config/coucou/chat.json` (`{"model": "…"}`) as the brief allows. Text lives
in `~/.local/share/coucou/kde-chat/<conversation>.json`, 0600 in a 0700 folder,
written atomically. `""` is `main.json`; other ids are restricted to
`[A-Za-z0-9._-]{1,64}` and may not start with `.`. Nothing typed by the user is
logged: errors carry a turn id or a reason (`could not be saved: <io kind>`).

### Attachments

- Absolute path, regular file, readable (an `open` succeeds), ≤ 20 files,
  ≤ 25 MB each; a bad path refuses the whole turn with `Invalid`.
- Upstream's `ChatContext` carries one file per turn and only on the first turn.
  The file that travels as a native block is the first image or PDF (the types
  a provider takes natively); a text file is upstream's own fallback when there
  is neither. Every other file gets `file attached: <name>` in the prompt.
- On turns after the first, upstream ignores the context, so every attachment
  is named. The harness models are the exception: Claude Code reads every file
  itself (`File: <name> (read it at <path>)` plus one `--add-dir` per parent),
  so a turn there can use all attachments.

## Tests

Throwaway HOME, system compiler, as the README prescribes. With the `main.rs`
diff below applied locally (the tree has it reverted):

```
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
export CARGO_HOME="$HOME/.cargo" RUSTUP_HOME="$HOME/.rustup"   # before HOME moves
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" linux/kde/build-daemon.sh test -p coucoud
```

(`CARGO_HOME` is set first because, under zsh, `$HOME` in the command's prefix
list expands after `HOME="$T"`; the README warns about this.)

- `cargo test -p coucoud`: **199 passed, 0 failed** (181 existing + 18 chat).
- `cargo test -p coucoud chat::`: 18 passed, including the gated live test
  returning early.
- End-to-end on a **private** bus (`dbus-run-session`, throwaway HOME, the
  daemon started and killed by the script): `Chat1.Models` returned all 14 rows
  with the current marked, `History ""` returned an empty ChatHistory,
  `Stop t-999` was harmless.
- Caller check on the same private bus: `gdbus` `Send` and `SetModel` were both
  refused with `org.coucou.Error.Refused`; History stayed empty. (No unit test:
  the check needs a bus and an allow-listed executable.)
- The live test was **not run** here. It is gated on `COUCOU_LIVE_CHAT=1`,
  sends exactly "reply with the word ok" through `claude-code:default`, and
  prints only `live chat: ok came back: true|false`. The coordinator decides
  whether to run it; it needs the user's Claude Code sign-in and will write
  only its conversation to a throwaway directory.

### Method/rule → test

| Contract piece | Test |
|---|---|
| `Models` shape, every provider, why, exactly one current | `every_provider_is_listed_with_a_why_and_exactly_one_current` |
| Current model / `SetModel` persistence | `the_model_choice_is_persisted_and_marked_current`, `the_default_model_follows_the_upstream_switch_and_key_presence` |
| `Send` returns at once, Delta order, Done last, Done text | `deltas_arrive_in_order_and_only_then_done` |
| `Failed` on a provider error | `a_provider_error_becomes_failed_and_keeps_the_partial_answer` |
| `Stop` cancels, one terminal signal, partial kept | `stop_ends_the_turn_once_and_keeps_what_arrived` |
| One turn at a time per conversation (and not globally) | `one_turn_at_a_time_per_conversation` |
| `Reset` cancels, clears memory and file | `reset_cancels_the_turn_and_forgets_the_conversation` |
| `History` survives a restart, replay makes the next turn a continuation | `a_conversation_survives_a_restart_and_keeps_its_history` |
| Persistence round trip, 0600 file, 0700 folder | `the_turn_record_round_trips` |
| Corrupt conversation ignored, missing one empty | `a_corrupt_conversation_is_ignored_and_a_missing_one_is_empty` |
| Conversation ids cannot escape the data folder | `conversation_ids_are_names_not_paths` |
| Attachment rules (path, regular file, readable, 20, 25 MB) | `attachments_must_be_absolute_readable_regular_files_of_bounded_number_and_size`, `send_refuses_bad_attachments_and_an_unknown_model` |
| Attachments the upstream way (media as context, rest named, first turn only) | `a_context_rides_on_the_first_upstream_turn_and_the_rest_are_named` |
| Caller checks on Send/Reset/SetModel | private-bus `gdbus` refusal, above (adapter code in `iface.rs`) |
| XML conformance | `iface::tests::the_interface_matches_the_frozen_xml` |
| `org.coucou.Error.*` names | `iface::tests::the_errors_are_under_the_daemons_name` |
| Live Claude Code check | `live_claude_code_answers_ok` (gated) |

## What does not work / limitations

- **Until the coordinator applies the `main.rs` diff, `Chat1` is not served**
  and the chat tests do not run: the module is not registered. The tree
  intentionally has `main.rs` unchanged (rules 1 and 2).
- There is no end-to-end `Send` through the real bus with an allow-listed
  caller: that needs `plasmashell` or the installed `coucou-window`, which a
  test cannot be. The turn logic is covered by the fake backend; the provider
  calls are upstream's and are exercised only by the gated live test.
- Only local model servers stream incrementally. The API, CLI and harness
  paths answer in one piece upstream and therefore send one `Delta`; `Done`
  carries the final text. `Delta` is incremental by contract (the mock streams
  word by word), so a UI appends.
- A reasoning model's open `<think>` block is retracted by upstream's local
  filter while streaming; the incremental wire cannot retract, so a short
  artifact can remain in the preview. `Done.text` is the corrected answer.
- At most one attachment per turn travels as a native block (upstream's
  `ChatContext` holds one), and none after the first turn for the API/CLI/local
  paths; those turns name the files. The harness path reads all of them.
- `SetModel` accepts a known but currently unavailable model on purpose.
- `Models` probes Ollama/LM Studio/custom on every call (parallel, 2 s each),
  so a dead server can make the call take about two seconds.
- No transcript/title generation and no `usage` in `Done` (upstream's chat
  reply does not provide one).
- `History`, `Models` and `Stop` are not caller-checked because the frozen XML
  does not mark them; `Send`, `Reset` and `SetModel` are.

## Request: a file I do not own

`kde/daemon/src/main.rs` (registration only; no Cargo change needed):

```diff
--- a/kde/daemon/src/main.rs
+++ b/kde/daemon/src/main.rs
@@ -5,6 +5,7 @@
 mod approvals;
 mod caller;
+mod chat;
 mod companion;
 mod dbus;
 mod harnesses;
@@ -25,6 +26,7 @@
     herdr::start(registry.clone(), &conn).await?;
     approvals::start(registry.clone(), &conn).await?;
     harnesses::start(&conn).await?;
+    chat::start(&conn).await?;
     // After approvals (it listens to Approvals1), before the name is claimed.
     companion::start(registry.clone(), &conn).await?;
     dbus::claim_name(&conn).await?;
```

`CONTRACT` stays `"1.0"` for now: the daemon serves Chat1 but not yet all seven
1.1 interfaces, and the version constant is not mine to change.
