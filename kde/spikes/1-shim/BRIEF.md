# Spike 1: do upstream's Rust modules compile headless through a stand-in crate?

Read `../README.md` first (the rules), then `docs/kde/DESIGN.md` sections 2.1,
2.3, 5.2 for context.

## Background

`windows/src-tauri/src` is the Rust backend of a Tauri desktop app (about 50k
lines). We want a headless daemon that reuses these files **without editing
them**, so that upstream changes keep merging. The idea to test:

- a crate `core` that includes upstream modules by path, e.g.
  `#[path = "../../../../windows/src-tauri/src/pipe.rs"] pub mod pipe;`
- a small crate **named `tauri`** (the "shim") inside this spike only, that
  provides just the items those modules use (`AppHandle`, `Emitter`,
  `Manager`, `State`, `async_runtime`, the `#[tauri::command]` attribute as a
  no-op, `WebviewWindow` as a plain struct with `label()`, …), with `emit`
  routed to a simple in-process channel.

Modules refer to each other as `crate::…` (for example `crate::log`,
`crate::platform`, `crate::settings`, `crate::Shared`, which is defined in the
upstream `lib.rs` we do not include). So `core`'s `lib.rs` must declare the
modules at the crate root under the same names and supply the few root items
they expect.

A survey classified the modules (by reading, not compiling):
- no UI dependency: `log`, `settings`, `secrets`, `config_file`, `hooks`,
  `agent_hooks`, `agents`, `agy_rules`, `session_window`, `codex_plan`,
  `files`, `net`, `identity`, `i18n`, `claude`, `claude_code`, `cli_relay`,
  `openai_compat`, `github`, most of `phone_link/`, `platform/linux_focus`
- light (app handle to emit / read state / spawn): `pipe`, `herdr`, `recap`,
  `chat`, `local_chat`, `integrations`, `calcom`, `agy_approvals`, `launch`,
  `lab`, `portal`, `phone_link/mod.rs`
- `platform/linux.rs` is mixed: its first ~430 lines are plain helpers
  (XDG dirs, `xdg-open`, socket path), the rest is window code.

## Task

Build, inside this folder, a cargo workspace (its own `[workspace]`, not part
of `windows/`) with `shim/` (package name `tauri`, plus a proc-macro crate if
needed for the attribute) and `core/`.

Work in tiers and record the result of each:

1. Tier A: the no-UI modules above that the session and hook path needs:
   `log`, `platform` (as much as possible), `settings`, `secrets`,
   `config_file`, `hooks`, `agent_hooks`, `agents`, `agy_rules`,
   `session_window`, `codex_plan`, `files`, `net`, `identity`, `i18n`.
2. Tier B: `pipe`, `herdr`, `recap`, `agy_approvals`, `launch`.
3. Tier C: the chat stack: `chat`, `claude`, `claude_code`, `cli_relay`,
   `openai_compat`, `local_chat`.
4. Tier D (only if time allows): `integrations`, `github`, `calcom`, `portal`,
   `phone_link`.

Dependencies: copy the needed ones from `windows/src-tauri/Cargo.toml` with the
same versions and features. **Do not** depend on `tauri`, `tauri-*`, `gtk`,
`webkit2gtk`, `sherpa-onnx` or `cpal`.

For each tier: make it compile (`cargo check`, then `cargo build`), then run
the modules' own unit tests (`cargo test`).

**Safety for tests:** some of these modules install hooks into agent config
files. Their tests are expected to use temporary directories, but do not rely
on that. Run every test with a throwaway home:
```sh
export CARGO_HOME="$HOME/.cargo" RUSTUP_HOME="$HOME/.rustup"
T=$(mktemp -d); HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" cargo test ...
```
(create `$T/run` with mode 700 first). Never run a built binary or test with
the real `HOME`.

Rule of the experiment: **upstream files are not edited.** When a module cannot
be made to compile through the shim, do not patch it: record why (the exact
items or behaviours missing) and move on. If a small split would fix it (as
with `platform/linux.rs`), copy the needed part into `core/` and count it as a
"copied module".

## What the report must answer

1. Per module: compiles through the shim? tests run and pass (counts)? If not,
   the precise reason.
2. The shim's surface: every `tauri` item it had to provide, and its size in
   lines. Anything that had to be faked in a way that changes behaviour (for
   example a `WebviewWindow::label()` check that guards a command).
3. Which modules needed a copy instead of a path include, and how many lines.
4. Root items `core` had to supply (`Shared`, …).
5. The built test binary's dynamic libraries: `ldd` output filtered for gtk,
   webkit, soup, javascriptcore. Pass means none.
6. How the upstream build's compile-time includes behave (for example
   `i18n.rs` includes JSON from the TypeScript tree).
7. Your judgement, labelled as such: is "reuse by path plus shim" workable for
   the daemon, for which share of the code, and what are the three biggest
   costs or traps?

## Pass condition

Tiers A and B compile and their tests pass with no GTK or WebKit linked, with
zero edits under `windows/`. Tier C is a bonus. If A or B cannot be done, the
report says exactly what stands in the way.

Time box: stop after roughly three hours of work even if tier C or D is
unfinished, and report what you have.
