# Work package "chat": org.coucou.Chat1 in the daemon

## You own
`kde/daemon/src/chat/` (create it). Nothing else; `main.rs` registration and
any Cargo change go in your report as exact diffs (you may apply them locally
to build and test, then restore). Your own git worktree is given in the prompt.

## Context
`kde/dbus/org.coucou.Chat1.xml`, `kde/dbus/CONTRACT.md` (1.1: ChatModel,
ChatHistory, rules 7-9). Upstream's chat stack is already compiled in through
`coucou-core` (`kde/core/src/lib.rs`): `chat.rs` (conversation, routing),
`claude.rs` (Anthropic API, key from the keyring), `claude_code.rs`
(`claude -p`), `cli_relay.rs` (subscription CLIs: claude, agy, gemini, codex,
cursor-agent, copilot), `openai_compat.rs`, `local_chat.rs` (Ollama, LM Studio,
custom). Read how upstream's UI drove them: `windows/src/views/chat.ts`,
`windows/src/core/providers.ts`, and the Tauri commands `chat_send`,
`chat_models`, `chat_reset` in `windows/src-tauri/src/lib.rs`. Upstream emits
streamed text as `chat-delta` events through the app handle: with the shim
(`kde/shim`) those arrive on the shim's in-process bus, which you subscribe to.
The harness registry: `kde/daemon/src/harnesses/registry.rs` (read-only; add
harness models for entries whose `launch` command supports a print mode:
`claude`, `fcc-claude`, `claude-omni` with `-p`; say in the report how you
decided, and do not guess flags for others).

## Build
1. `Models()`: every provider upstream knows, available or not with a `why`
   (key missing, CLI missing, server unreachable), plus harness models; the
   current one marked. Never read or return a secret, only "present".
2. `Send` → turn id at once; stream `Delta` signals as text arrives; `Done` or
   `Failed`. Attachments are absolute paths; accept only regular files the
   user can read, at most 20 and 25 MB each; pass them the way upstream does
   (images and PDFs to providers that take them; otherwise a short "file
   attached: <name>" line). `Stop` cancels. One turn at a time per
   conversation.
3. `History`, `Reset`, `SetModel` (persisted in the daemon's settings through
   `crate::companion`'s store if it exposes one, else a small `chat.json` in
   `~/.config/coucou/`; say which). Conversation text persisted under
   `~/.local/share/coucou/kde-chat/` (0600); never logged.
4. Caller checks on `Send`, `Reset`, `SetModel` via `crate::caller::allowed`.

## Tests
Unit tests with a fake provider (no network, no CLI): streaming order,
stop, one-turn-at-a-time, attachment checks, model list shape against the
contract, persistence round trip (throwaway HOME). An XML conformance test like
the other interfaces'. One live test gated behind `COUCOU_LIVE_CHAT=1` that
sends "reply with the word ok" through the `claude-code` harness model and
prints only whether "ok" came back (the coordinator decides whether to run it;
you do not).

## Done when
`build-daemon.sh test -p coucoud` passes (throwaway HOME), and the report maps
each method and rule to its test.
