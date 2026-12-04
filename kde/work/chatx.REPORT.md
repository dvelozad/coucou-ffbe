# Work package "chatx": report

Branch `wt/chatx`, worktree `$HOME/coucou-wt/chatx`. Nothing was committed.
`kde/daemon/src/main.rs` is unchanged: the only thing this package needs there is
the contract version (Request 1). Every other file touched is one this brief
owns (the chat module, `org.coucou.Chat1.xml`, the appended contract section, the
mock's chat parts and its README's chat row).

## What was built

| Path | Δ | What changed |
|---|---|---|
| `kde/daemon/src/chat/models.rs` | +221/−16 | the `<provider>:<model>` validator and resolver; `ModelRow` and `models_of` with every provider's sources; a catalogue row for a chosen id no table lists |
| `kde/daemon/src/chat/provider.rs` | +93/−21 | `Backend::models_of`; the local probe now keeps the models it lists; `Outgoing.persona`; the persona applied to each route |
| `kde/daemon/src/chat/mod.rs` | +179/−17 | `models_of`, `regenerate`, `persona`/`set_persona`; the conversation remembers its model; `replay` carries the persona; `underlying_model` takes the model part |
| `kde/daemon/src/chat/store.rs` | +48/−8 | `chat.json` now holds `{ model, persona }`, written read-modify-write under a lock |
| `kde/daemon/src/chat/harness.rs` | +29/−1 | the persona appended to `--system-prompt`; the composition is a tested function |
| `kde/daemon/src/chat/iface.rs` | +43 | `ModelsOf`, `Regenerate`, `Persona`, `SetPersona`; the last two caller-checked where the contract says so |
| `kde/daemon/src/chat/tests.rs` | +331/−1 | 16 new tests (the 17th is the unit test in `harness.rs`) |
| `kde/dbus/org.coucou.Chat1.xml` | +31/−3 | the four methods, with the "Added in 1.8" comments |
| `kde/dbus/CONTRACT.md` | +78 | appended "Added in 1.8: chat models, regenerate, persona" only |
| `kde/mock/coucoud-mock.py` | +93/−8 | the four methods, the fixture's `modelsOf`/`persona`, caller checks, log redaction |
| `kde/mock/fixtures/default.json` | +14/−1 | a synthetic `modelsOf` map and an empty persona |
| `kde/mock/test_mock.py` | +87/−3 | 5 new chat tests; the contract assertions moved to 1.8 |
| `kde/mock/README.md` | +3/−3 | the Chat1 row and the version the mock reports |

No dependency added. No `unwrap()` on anything that comes from a socket, file or
JSON.

## 1. A model inside a provider

`Chat1.ModelsOf(provider) -> s` returns `[{ id, label, current }]`, each `id` a
`<provider>:<model>` that `Send(model)` and `SetModel` take. `provider` is the
`provider` field of a `ChatModel`; an unknown string is
`org.coucou.Error.NotFound` (not an empty list: a UI must tell a typo from a
provider with nothing to offer).

Where each list comes from, without a call the daemon does not already make:

| Provider | What it lists | Why that is knowable |
|---|---|---|
| `claude-code`, `fcc-claude`, `claude-omni` | `default`, `opus`, `sonnet`, `haiku` | the aliases the brief names; Claude Code's `-p` takes them as `--model` |
| `anthropic` | `default` + `claude-opus-5`, `claude-sonnet-5`, `claude-haiku-4-5` | `claude_code::models()`, the same local picker list upstream offers for the relay; the API accepts these ids unchanged |
| `openai`, `google` | `default` + `subscription` | the API default (`openai_compat::provider().default_model`) and the CLI's own choice (`cli_relay::models`) |
| `openrouter` | `default` | its table default |
| `cursor`, `copilot` | `subscription` | their CLI picks its own model |
| `ollama`, `lmstudio`, `custom` | `default` + the models the last probe listed | `local_chat::connect` already lists them during the availability probe `Models` runs; the probe now keeps the names instead of dropping them |

A provider with nothing knowable still lists its default, as the brief asks.
`openai`/`google` own two rows in `Models` (API and subscription) and list both
here; `subscription` is their second "model", exactly the id the contract already
used.

**What a model part means.** `default` is the provider's own choice: no `--model`
at all for a harness (this build cannot know what `claude` would pick), the
user's model setting for an API (`chat::model_for`), the model picked in
Settings → Local models for a server. A named part is passed on: `--model
<model>` for a harness, the request's `model` for an API or server, and the same
string in `Done`'s `model`.

**A behaviour change worth reading twice.** Before this package a harness turn
was run with `--model` set to the *Anthropic* model from the user's settings
(`underlying_model` mapped every harness to `model_for(settings, "anthropic")`).
Now `claude-code:default` means the harness's own default (no flag) and only a
named model is passed. That is what the brief's "plus the default" and "for a
harness: `--model <model>`" describe, and it stops one provider's setting from
being pushed into another's command line; it is a change, so it is written down
here.

**Strictness.** The model part is 1–100 characters of letters, digits and
`. _ : / @ - [ ]`; anything else (a space, a quote, a semicolon, 101 characters)
is `Invalid` from `Send` and `SetModel`. The provider prefix is a fixed list, so
`nonsense:default` is refused. A model part may contain `:` (a local id such as
`qwen2.5:7b`) because the id is split on its first colon only.

**A chosen id no table lists** (typed by hand, or a server that stopped listing
a model) is still the current one: `Models()` now appends a row for it with its
provider's kind and availability, labelled with the id, so a UI is never told a
different row is current. Without this, `SetModel("openai:gpt-5")` would persist
and `History.model` would report it while `Models` marked `openai:default`.

## 2. Regenerate

`Chat1.Regenerate(conversation) -> turn` (caller-checked): drops the last
assistant turn, keeps the last user turn where it is, and answers it again with
**the conversation's** model — the model its last turn used, which is remembered
for the life of the conversation (in memory; after a restart the effective model
is used, because a conversation file records only the provider's model name).
The new turn id comes back at once and the answer streams like `Send`'s.

Refused while a turn streams (`Unavailable`, as `Send` is), `Invalid` when the
conversation has no question. Everything that can fail is checked **before** the
turns change: a question whose files are no longer readable is `Invalid` and the
old answer stays (a test covers exactly that, and it caught an early version
that had already dropped the answer at that point). The provider's own history
is rebuilt from the surviving turns (`reset` + `replay`), so the model does not
see the answer being replaced.

## 3. Persona

`chat.persona` lives in the chat's own settings file, `~/.config/coucou/chat.json`,
beside the model choice: the two saves are read-modify-write under one lock, so
neither clobbers the other. At most 2000 characters; control characters other
than a line break and a tab are dropped and the result trimmed; the text is never
logged and never put in a signal. `Chat1.Persona() -> s` reads it,
`SetPersona(text)` writes it (caller-checked).

How each provider takes one, as the brief asked to be told:

- **A harness**: appended to the `--system-prompt` value it already runs with,
  on **every** print-mode run — each run is a fresh process, so the flag is the
  only place a persona can live (`harness::system_prompt`, unit-tested).
- **Anthropic, OpenAI, the subscription CLIs and local servers**: prefixed to the
  **first question** of the conversation the provider keeps. Upstream's system
  prompt is built inside `claude::send` / `openai_compat::send` / `cli_relay` /
  `local_chat`, which this package may not edit, so a real system message is not
  reachable there; the first user turn is the one place a provider reads once
  and keeps.

A restored conversation gets the persona too: `replay` puts it on the first
question it rebuilds from the saved turns (which hold only what the user typed);
a test checks the provider's history after a replay. The persona is fixed when
that history is built — a new conversation, a `Regenerate`, or a restored one
after a restart carry the persona in force at that moment; changing it does not
rewrite a history a provider already holds, which the contract section says in
those words.

## 4. The mock

`kde/mock/coucoud-mock.py` serves `ModelsOf` (from the fixture's new
`chat.modelsOf`, falling back to the fixture's own `models` entries for a
provider it does not describe; `NotFound` otherwise), `Regenerate` (drops the
answer after the last question and streams a new one), `Persona` and
`SetPersona` (2000 characters). `Regenerate` and `SetPersona` are in
`CALLER_CHECKED`; the log carries `conversationChars`/`personaChars`, never the
persona text (a test asserts the text is absent from the mock's log). The
fixture's new keys are validated at start like the rest. The mock now reports
contract **1.8** (it serves the 1.8 methods), and its README's Chat1 row and
version line were updated — the rest of that table was already stale before this
package and is left alone.

## How it was tested

Builds and tests with `linux/kde/build-daemon.sh`, throwaway home,
`CARGO_HOME`/`RUSTUP_HOME` as fixed paths (README rule 4):

1. **The chat module:** `… test -p coucoud chat::` → **35 passed, 0 failed**
   (18 before this package, 17 new; the 379 other tests are filtered out).
2. **The whole suite:** `… test -p coucoud` → **413 passed, 0 failed, 1
   ignored** (396 + 17; the ignored one is the pre-existing live Claude-API
   test). Every warning is pre-existing and outside `chat/`: the two unused
   imports in `core/src/platform/linux.rs`, and in `herdr/` one unused item in
   the test build (four in the plain build); none from `chat/`.
3. **The mock:** `dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py`
   → **63 tests OK** (58 before, 5 new), and `… test_mock.py ChatBusTest -v` →
   **13 tests OK** including `test_models_of_lists_the_models_inside_a_provider`,
   `test_regenerate_answers_the_last_question_again`,
   `test_regenerate_refuses_a_streaming_turn_and_an_empty_one`,
   `test_persona_is_read_set_bounded_and_never_logged`,
   `test_persona_and_regenerate_are_caller_checked`.

| Requirement | Tests |
|---|---|
| `ModelsOf` lists what each provider can run, in the contract's shape | `models_of_lists_a_harness_default_and_the_aliases_it_takes`, `models_of_lists_what_each_kind_of_provider_can_run`, `models_of_lists_the_models_the_server_reported` |
| A long server list still shows the model in use | `a_server_with_more_models_than_the_cap_still_shows_the_one_in_use` |
| The model part is strictly validated | `a_model_part_is_checked_by_its_characters_and_length` |
| `Send`/`SetModel` accept `<provider>:<model>` and pass it on | `send_and_set_model_accept_a_model_inside_a_provider` (harness alias → `--model`, API model → the request, `default` → no model) |
| A chosen id no row lists is still current | `the_catalogue_shows_a_model_choice_no_row_lists` |
| Regenerate drops the answer, keeps the question, streams a new turn | `regenerate_drops_the_last_answer_and_asks_the_same_question_again` |
| Regenerate works on a restored conversation | `regenerate_works_on_a_conversation_loaded_from_disk` |
| Regenerate uses the conversation's model | `regenerate_uses_this_conversations_model_not_the_latest_choice` |
| Refused while streaming, and with nothing to redo | `regenerate_is_refused_while_streaming_and_without_a_question` |
| A refused regenerate changes nothing | `regenerate_refuses_when_the_questions_files_are_gone` |
| Persona stored, bounded, cleaned, beside the model | `the_persona_is_bounded_cleaned_saved_and_read_back` |
| Persona reaches the provider once, per provider kind | `a_persona_reaches_the_provider_on_the_first_question_only`, `harness::tests::the_persona_is_appended_to_the_system_prompt_and_nothing_is_added_without_one` |
| A restored conversation keeps the persona | `a_restored_conversation_carries_the_persona_in_its_first_question` |
| The daemon hands every turn the persona and its `first` flag | `the_persona_is_handed_to_every_turn_with_its_first_flag` |
| The interface matches the frozen XML | `iface::tests::the_interface_matches_the_frozen_xml` |
| The mock serves them, caller-checks and does not log the text | the five `ChatBusTest` tests above |

## What does not work / is not done

- **The real daemon still reports contract `1.7`** (`main.rs`) while the
  document and the mock are at 1.8; Request 1 is the one-line fix. The four
  methods are already served (the interface existed), so only the version lies.
- **The mock's busy error and the daemon's differ**: the mock answers `Refused`
  for "a turn is already streaming" (as it already did for `Send`), the daemon
  answers `Unavailable` (as it already did for `Send`). This package follows
  each side's existing choice rather than changing `Send`'s behaviour in either.
  A UI that distinguishes the two names will see the difference against the
  mock; the contract section states the daemon's answer (`Unavailable`).
- **API providers list only what is knowable locally.** OpenAI, Google and
  OpenRouter show their default and (OpenAI/Google) the subscription row;
  their full model list needs the providers' `/models` calls upstream only makes
  from the Settings page, and this package does not start those. Anthropic's
  three ids come from the Claude Code picker list, not from the API.
- **A hand-typed model id is accepted and shown, not offered.** There is no UI
  for typing one yet; if one appears, `Send`/`SetModel` take it and `Models`
  shows it as a row labelled with the id.
- **The persona on API providers is not a real system message** (see above): it
  is the first user turn's text. A provider that treats the first message
  differently from a system prompt could weigh it differently.
- **A live conversation keeps the persona it began with**, and after a restart
  its rebuilt history carries the one in force then. Per-conversation persona
  memory would need a field in the conversation file; not done.
- **`Regenerate` after a daemon restart uses the effective model**, not
  necessarily the one the conversation last used, because `chat.json` records
  the choice, not each conversation's model. The in-memory memory covers a
  running daemon.
- **`Regenerate` needs the question's files to still exist** (a documented
  refusal). A UI could offer "regenerate without the files" later.
- **No widget or Coucou-window work**: nothing calls `ModelsOf`, `Persona` or
  `Regenerate` yet; the contract and the mock are ready for it.

## Requests (files I do not own)

1. **`kde/daemon/src/main.rs`** — one line, so `ContractVersion` and
   `Daemon1.Status.contract` say what this build now serves:

   ```diff
   --- a/kde/daemon/src/main.rs
   +++ b/kde/daemon/src/main.rs
   @@ -24,7 +24,7 @@ use std::sync::Arc;

   -pub const CONTRACT: &str = "1.7";
   +pub const CONTRACT: &str = "1.8";
    /// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
    pub const BUS_NAME: &str = "org.coucou.Daemon";
    pub const OBJECT_PATH: &str = "/org/coucou/Daemon";
   ```

   Not applied here: no test in this package reads the constant, so the suite
   above ran without it; the four methods are served either way. The mock is
   already at 1.8, so a UI developed against it is correct once this lands.

2. **`kde/dbus/CONTRACT.md`, header only** — I appended the 1.8 section as the
   brief says. The interface bullet list at the top of the file, and the
   `ContractVersion` sentence, are earlier text the append-only rule put out of
   reach; the merge owner should add the four `Chat1` methods (or note "Chat1
   gained ModelsOf/Regenerate/Persona/SetPersona in 1.8") there.

## Notes for the merge

- `Models()` can now return **one row more** than before: a chosen model id no
  table lists is appended (labelled with the id) so "current" stays truthful.
  Nothing else about `Models` moved; the existing id list is unchanged when the
  choice is one of its rows (all the existing tests pass untouched).
- `underlying_model` has a third argument and a harness now sends no `--model`
  for `default`; anyone merging another change around `Route::Harness` should see
  that first.
- The local probe's shape changed (`probe_local` returns states *and* models);
  `Availability` gained `local_models`. A test that builds an `Availability`
  literal keeps compiling (`Default` covers the new field).
- `provider::with_persona` is `pub(crate)` for the test; it stays private to the
  module otherwise.
