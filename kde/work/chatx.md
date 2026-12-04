# Work package: chatx (chat: a model within a provider, regenerate, persona)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

The chat (`kde/daemon/src/chat/`, `org.coucou.Chat1`, CONTRACT.md "Added in
1.1" and "1.6") lets the user pick a provider ("Claude Code (your plan)",
"Codex CLI", …) but not a model inside it, cannot redo an answer, and has no
persona. docs/kde/FEATURES.md section 4 lists what upstream has. Add, all
additive (contract 1.8):

1. **Models within a provider.** `Chat1.Models()` today returns one entry per
   provider (`id` such as `claude-code:default`). Add
   `Chat1.ModelsOf(provider s) -> s`: the models that provider can run, each
   `{ id: "<provider>:<model>", label, current }`, from what is knowable
   locally without a network call the daemon does not already make: for
   harness providers (`claude-code`, `fcc-claude`) the aliases the harness
   takes (`opus`, `sonnet`, `haiku`, plus the default); for API and local
   providers whatever the existing model discovery already lists (read
   `models.rs`, `provider.rs`, upstream `windows/src-tauri/src/chat.rs`,
   `local_chat.rs`, `openai_compat.rs`); for a provider with nothing knowable,
   only its default. `SetModel` and `Send` must accept `<provider>:<model>`
   and pass the model on (for a harness: `--model <model>`; check
   `harness.rs`). Validate the model part strictly (letters, digits, `. _ : /
   @ - [ ]`, 100 chars).
2. **Regenerate.** `Chat1.Regenerate(conversation s) -> s` (caller-checked,
   like `Send`): drops the last assistant turn and answers the last user turn
   again with the conversation's current model; returns the new turn id;
   refused while a turn is streaming.
3. **Persona.** A setting `chat.persona` (string, 2000 chars at most, empty by
   default) in the chat's own settings file (see `store.rs`), given to every
   provider as the system prompt in the way that provider takes one (check
   each provider path; for a harness it is appended as its system-prompt
   flag if it has one, otherwise prefixed to the first user turn, say which).
   `Chat1.Persona() -> s` and `Chat1.SetPersona(text s)` (caller-checked).
4. Tests for each (the suite has fakes for providers: `tests.rs`), the mock
   (`kde/mock/coucoud-mock.py`, `test_mock.py`) for the new methods.

## You own

`kde/daemon/src/chat/**`, `kde/dbus/org.coucou.Chat1.xml`, a new section
"Added in 1.8: chat models, regenerate, persona" appended to
`kde/dbus/CONTRACT.md` (append only), the mock's chat parts.

## Report

`kde/work/chatx.REPORT.md`, as README rule 9 says.
