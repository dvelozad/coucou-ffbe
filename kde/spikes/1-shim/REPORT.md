# Spike 1 report: upstream's Rust modules, headless, behind a `tauri` shim

**Pass condition (brief):** tiers A and B compile and their tests pass with no
GTK or WebKit linked, with zero edits under `windows/`. Tier C is a bonus.

**Verdict: MET**, with one qualification that the brief allows: tiers A, B and C
compile; the run is 527 tests (522 of upstream's pass, this spike's 2 own tests
pass, 3 are ignored — all three ignored upstream, for network reasons), 0 fail;
the test binary links no GTK or WebKit, and `git status --porcelain windows/` is
empty. The qualification is that
`launch.rs` (tier B) could not be built from a pure path include: its clipboard
paste reaches `flow/os_linux.rs`, whose Wayland branch pulls `flow/wayland.rs` →
`crate::portal` → `tauri-plugin-global-shortcut`, a crate the brief forbids. Per
the brief's copy rule, `flow/os_linux.rs` is copied into `core/` without that one
branch (295 of 298 lines identical). Everything else in A–C is included by path,
unedited.

**Tier D** was reached: `integrations`, `github`, `calcom` and the whole
`phone_link/` tree compile and pass 252 tests. `portal.rs` does **not** compile
(needs `tauri-plugin-global-shortcut` and `shortcuts::parse`).

Everything below distinguishes **[ran]** (command and output) from **[infer]**
(my reading).

---

## 1. What was built

```
kde/spikes/1-shim/
  Cargo.toml                 its own [workspace], not part of windows/
  shim/Cargo.toml            package name `tauri`, lib name `tauri`
  shim/src/lib.rs            396 lines
  shim-macros/               package `tauri-macros`: the `#[tauri::command]` no-op
  core/Cargo.toml
  core/src/lib.rs            163 lines: the module list + the root items
  core/src/headless.rs       104 lines: this spike's two end-to-end tests
  core/src/platform/{mod.rs,linux.rs}   copied subset of upstream platform
  core/src/flow/{,os.rs}     flow glue + copied os_linux.rs
  core/src/{mail,whatsapp,shortcuts}.rs reduced stand-ins (see §7)
  evidence/                  raw logs quoted below
```

Reproduce:

```sh
cd kde/spikes/1-shim
export PATH="/usr/local/bin:/usr/bin:/bin:$HOME/.cargo/bin"
export CC=/usr/bin/cc CXX=/usr/bin/c++ PKG_CONFIG=/usr/bin/pkg-config
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc
unset LD_LIBRARY_PATH LIBRARY_PATH CPATH LDFLAGS CFLAGS CXXFLAGS
export CARGO_HOME="$HOME/.cargo" RUSTUP_HOME="$HOME/.rustup"
T=$(mktemp -d); mkdir -p "$T/run" "$T/.config" "$T/.local/share"; chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" cargo test -p core
```

**[ran]** `cargo build -p core` → exit 0 (`evidence/cargo-build.txt`).
**[ran]** `cargo test -p core` under the throwaway home above →
`test result: ok. 524 passed; 0 failed; 3 ignored` (`evidence/cargo-test.txt`).
No test was run with the real `HOME`, and no file outside the temporary
directory was written by the tests (they use `std::env::temp_dir()` / the
temporary home, as upstream's own tests do).

A note for anyone rebuilding: I deleted `target/` (3.2 GB) before handing this
back, to keep the repository clean. The counts above come from a clean build; a
rebuild reproduces them.

---

## 2. Tiers: result

| Tier | Modules | Result |
|---|---|---|
| A | log, platform, settings, secrets, config_file, hooks, agent_hooks, agents, agy_rules, session_window, codex_plan, files, net, identity, i18n | all compile by path except `platform/linux.rs` (split, see §6); 146 tests |
| B | pipe, herdr, recap, agy_approvals, launch | all compile; 47 tests; `launch` needed one copied file (`flow/os_linux.rs`) |
| C (bonus) | chat, claude, claude_code, cli_relay, openai_compat, local_chat | all compile by path, unedited; 44 tests |
| D | integrations, github, calcom, phone_link, portal | first four compile by path (252 tests); `portal` blocked (§4) |

Tier A is not self-contained, which the survey did not show: `settings.rs` reads
`crate::chat::ANTHROPIC` and `crate::claude::DEFAULT_MODEL` at lines 145 and 172,
and `agents.rs:531` reads `crate::agy_approvals::HOOK_TIMEOUT`. So "tier A" pulls
861 lines of tier C and one file of tier B into the build.

---

## 3. Per-module results

`Lines` is the upstream file's line count (`wc -l`). `Tests` is what this build
ran from that module; every one passed unless marked.

### Tier A

| Module | Lines | How | Tests |
|---|---:|---|---:|
| `log.rs` | 32 | path | 0 |
| `platform/mod.rs` + `platform/linux.rs` | 90 + 1,143 | **copied subset** (78 + 549 lines) | 6 |
| `platform/linux_focus.rs` | 611 | path | 6 |
| `settings.rs` | 1,095 | path | 38 |
| `secrets.rs` | 196 | path | 2 |
| `config_file.rs` | 652 | path | 12 |
| `hooks.rs` | 670 | path | 8 |
| `agent_hooks.rs` | 143 | path | 6 |
| `agents.rs` | 1,399 | path | 24 |
| `agy_rules.rs` | 590 | path | 11 |
| `session_window.rs` | 404 | path | 11 |
| `codex_plan.rs` | 219 | path | 4 |
| `files.rs` | 200 | path | 2 |
| `net.rs` | 285 | path | 8 |
| `identity.rs` | 67 | path | 2 |
| `i18n.rs` | 336 | path | 6 |

### Tier B

| Module | Lines | How | Tests |
|---|---:|---|---:|
| `pipe.rs` | 584 | path | 2 |
| `herdr.rs` | 647 | path | 15 |
| `recap.rs` | 1,049 | path | 14 |
| `agy_approvals.rs` | 216 | path | 3 |
| `launch.rs` | 611 | path, but needs `flow/os_linux.rs` copied | 13 |

### Tier C

| Module | Lines | How | Tests |
|---|---:|---|---:|
| `chat.rs` | 403 | path | 7 |
| `claude.rs` | 458 | path | 7 (1 ignored upstream) |
| `claude_code.rs` | 243 | path | 4 |
| `cli_relay.rs` | 692 | path | 6 |
| `openai_compat.rs` | 510 | path | 8 |
| `local_chat.rs` | 572 | path | 12 |

### Tier D

| Module | Lines | How | Tests |
|---|---:|---|---:|
| `integrations.rs` | 1,552 | path | 12 |
| `github.rs` | 799 | path | 24 |
| `calcom.rs` | 136 | path (+ 17 copied lines, §7) | 1 |
| `phone_link/` (12 files) | 9,704 | path (`mod.rs`, children resolve beside it) | 215 (2 ignored upstream) |
| `portal.rs` | 910 | **blocked** | — |
| `lab.rs` (in the survey's "light" list, not a tier) | 162 | path | 4 |

### Pulled-in leaves

`mail/plan.rs` + `mail/triage.rs` (780 lines, path, 7 tests) and
`flow/{paste,logic,text,store}.rs` (1,476 lines, path, 25 tests) are compiled
because `chat.rs` and `launch.rs` name things inside those dropped trees (§6).

### The three ignored tests

Ignored in upstream, not by this spike:
`claude::tests::configured_api_lists_and_calls_sonnet_5_5` (real API call),
`phone_link::relay_client::tests::e2e_the_computer_side_for_the_phone_test`,
`phone_link::interop::interop_server`.

**[ran]** I forced them once (`cargo test -- --ignored`); the claude one opens a
real network request and had not returned after several minutes, so I killed it.
I did not try again (rule 7).

---

## 4. What did not compile, and exactly why

**`portal.rs`** (tier D, 910 lines) — `evidence/blocked-portal.txt`:

```
error[E0432]: unresolved import `tauri_plugin_global_shortcut`
  --> windows/src-tauri/src/portal.rs:36:5
   | use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
error[E0425]: cannot find function `parse` in module `crate::shortcuts`
  --> windows/src-tauri/src/portal.rs:57:35
   |     trigger_of(&crate::shortcuts::parse(keys)?)
```

and six cascading `type annotations needed` errors, which are only symptoms: the
keys are `Shortcut`-typed values that disappear with the missing crate. The XDG
GlobalShortcuts portal client is written against the *plugin's* key type, so
reusing it needs either that crate (forbidden, and it drags `tauri` in) or a
copied `portal.rs` with its key parsing rewritten against a local type. That is
a real design consequence, not a build detail: the daemon's global shortcuts
(KGlobalAccel / the portal) have to be written natively.

**`shortcuts.rs`** (885 lines) — `evidence/blocked-shortcuts.txt`: same cause
(`tauri_plugin_global_shortcut`, `tauri::Runtime`, `tauri::plugin::TauriPlugin`,
`crate::bridge`, `crate::portal`). `settings.rs` needs one thing from it —
`Bindings`, a `BTreeMap<String, Binding>` used as a serialized field — so 16
lines are copied (§7).

**`island.rs`** (not required by any tier; tested to find the boundary) —
`evidence/blocked-island.txt`: `tauri::Monitor`, `PhysicalSize`,
`PhysicalPosition`, `app.run_on_main_thread`, and `platform::{pin_to_monitor,
set_click_through, unblock_webview_drops, make_non_activating, …}`. This is the
expected wall: the 15 % that is windows and webviews. It shows the shim does not
accidentally abstract a window toolkit — it abstracts exactly nothing about
windows beyond a label.

---

## 5. The shim: surface and size

**414 lines** total (`shim/src/lib.rs` 396, `shim-macros/src/lib.rs` 18), of
which about half is comments. Every item upstream's included modules actually
name:

| Item | Provided as | Used by |
|---|---|---|
| `AppHandle` (Clone, Debug) | state registry (`TypeId` → `Arc<dyn Any>`) + the bus | pipe, recap, agy_approvals, launch, chat, local_chat, phone_link, hooks |
| `Manager` | `state`, `try_state`, `manage`, `path` | pipe, recap, hooks, phone_link |
| `Emitter` | `emit` (target `*`), `emit_to` (label) | pipe, recap, agy_approvals, local_chat, phone_link |
| `State<T>` | `Arc<T>` + `Deref`, `Clone` | agy_approvals, phone_link, this spike's test |
| `WebviewWindow` | a struct with a label; `label()`, `Clone`, `Emitter` | agy_approvals (the guard) |
| `async_runtime` | `spawn`, `spawn_blocking`, `block_on`, `JoinHandle` impl `Future`; one lazily-built tokio multi-thread runtime owned by the shim | pipe (10×), launch (3×), phone_link |
| `path::BaseDirectory` + `PathResolver::resolve` | `Resource` = the running executable's directory; `AppConfig`/`AppData`/`AppLocalHome`/`TempDir` from XDG | hooks (`install_hooks`) |
| `#[tauri::command]` | no-op attribute (proc-macro crate `tauri-macros`) | 68 functions across the included modules |
| `tauri::Error`, `tauri::Result` | one string wrapper | hooks, phone_link |

The shim also carries an in-process event bus (`subscribe()`, `events()`,
`Event { seq, event, target, payload }`), which is the only part upstream does
not name; it is how `emit` is routed, and both of this spike's own tests use it.

### What had to be faked, and how that changes behaviour

1. **`emit` / `emit_to` go to a channel, not to a webview.** No web page exists,
   so an event nobody subscribed to is recorded and dropped. `pipe` emits
   `hook` to label `island`; `agy_approvals` emits `settings-changed` to `*`.
   A daemon must subscribe (or replace this with its D-Bus/UI bus); otherwise
   these calls are silent no-ops *after* the store has been updated. Nothing in
   the modules reads a return value, so no control flow changes.
2. **`path().resolve(name, Resource)` returns `<dir of current_exe>/name`**, not
   Tauri's bundle resource dir. The one caller is `hooks.rs:391`
   (`install_hooks`), which uses it as the *first* candidate for `coucou-hook`
   and then adds `current_exe().parent()` as its second (line 395). For a
   distro-style install the two are identical; for a bundle layout they are not.
   This is the one place where a real path could differ in production — worth
   keeping in mind when the daemon installs the relay.
3. **`#[tauri::command]` is a no-op.** The 68 commands stay plain functions: no
   IPC wrapper, no injected `State`/`AppHandle`/`WebviewWindow`. Upstream tests
   call none of them, so nothing in this spike depends on the difference; a
   daemon must expose its own surface (D-Bus) and call them directly. This is
   mostly nominal, because the daemon has no webview anyway.
4. **`WebviewWindow` is a label.** The guard in `agy_approvals_set_enabled`
   (`window.label() != HUB_LABEL`) is *preserved* and proven by a test (§8), but
   there is no window: no visibility, position, focus or main-thread dispatch.
   That is exactly why `island.rs` cannot load.
5. **`State<T>` owns an `Arc` instead of borrowing from the app.** No semantic
   change for these callers.
6. **`async_runtime` owns its runtime**, so `spawn`/`block_on` work even when no
   reactor is running. In the real crate, spawning outside Tauri's runtime would
   panic; here it does not. Convenient for a daemon, and a difference to know.

---

## 6. Copies instead of path includes

| Upstream | Copied | Lines copied | Why |
|---|---|---:|---|
| `platform/linux.rs` | `core/src/platform/linux.rs` | 444 code + 105 test lines = 549 of 1,143 | first 444 lines are plain helpers (XDG dirs, `xdg-open`, private-dir checks, `local_time` via libc, PATH lookup); from line 446 it is gtk-layer-shell window code. Its 6 unit tests live in that tail, so they were copied too and still run. |
| `platform/mod.rs` | `core/src/platform/mod.rs` | 78 of 90 | dropped `mod windows`; `mod linux` points at the copy; `linux_focus` included by path. |
| `flow/os_linux.rs` | `core/src/flow/os.rs` | 295 of 298 | one change: the Wayland branch of `send_paste` (`if is_wayland() { return super::wayland::send_paste(shift) }`) is removed, because it reaches `portal.rs`. On Wayland the X11 path then fails and `flow/paste.rs` falls back to clipboard-only — the degradation upstream documents. |
| `shortcuts.rs` | `core/src/shortcuts.rs` | 16 of 885 | type-only: `Binding` + `type Bindings` (settings.json compatibility). |
| `whatsapp/gateway.rs` | `core/src/whatsapp.rs` | 17 of 793 | `iso_utc`, one pure date function `calcom.rs` calls; including the file would drag `whatsapp/model.rs` and the dropped `update.rs`. |
| `flow/mod.rs` | `core/src/flow.rs` | 12 + 11 | `KeyEvent` (12 lines) and `display_name` (11), which live in the dictation engine we do not include. |
| `mail/mod.rs` | `core/src/mail.rs` | 1 | `pub static MAIL_TURN`; `plan.rs` and `triage.rs` are included by path. |

Total: **979 upstream lines copied**, plus ~385 lines of glue written here
(module lists, reduced stand-ins, comments, tests) on top of the 414-line shim.
Nothing under `windows/` was
edited — **[ran]** `git status --porcelain windows/` prints nothing and
`git diff --stat windows/` is empty.

Two of these chains are worth naming, because they are the shape of the problem:

- `launch.rs` → `flow::paste` → `flow::os_linux` → `flow::wayland` → `portal` →
  `tauri-plugin-global-shortcut`. **One clipboard call** reaches the XDG
  RemoteDesktop portal.
- `chat.rs` → `crate::mail::MAIL_TURN`, `mail::plan::INSTRUCTIONS` → `mail/plan`
  → `mail/triage`. **Two items** from a 2,392-line Outlook tree.

---

## 7. Root items `core` had to supply

Upstream's `lib.rs` is not included (it is the Tauri app shell), so `core`'s
`lib.rs` declares the modules at the crate root under upstream's names and
supplies what they expect:

- `pub const HUB_LABEL: &str = "settings";` — used by `agy_approvals`.
- `pub struct Shared { pub settings: Mutex<Settings> }` — upstream's is
  `{ settings, gate: Arc<PollGate> }`. No included module reads `gate`
  (grep: no `shared.gate` outside `island.rs`/`desktop.rs`), and `pipe.rs` reads
  only `shared.settings` (`pipe.rs:322`).
- `pub mod island { pub const WINDOW_LABEL: &str = "island"; }` — the label
  `pipe`/`recap` emit to, taken from `island.rs:25`.
- `shortcuts::Binding`/`Bindings` (§6).
- `mail::MAIL_TURN`, `flow::KeyEvent`, `flow::display_name`,
  `whatsapp::gateway::iso_utc` (§6).
- `platform::*` (§6).

`HUB_LABEL`, `WINDOW_LABEL` and `Shared` are now **duplicated values**, not
derived ones: if upstream changes either label, the daemon silently diverges.
There is no way around this without including `lib.rs`/`island.rs`. Flagging it
is the most useful thing this report can do about it.

---

## 8. Dynamic libraries

**[ran]** on the test binary (`evidence/ldd-test-binary.txt`):

```
$ ldd target/debug/deps/core-7249152c6e4b8448
	linux-vdso.so.1
	libdbus-1.so.3 => /lib64/libdbus-1.so.3
	libgcc_s.so.1 => /lib64/libgcc_s.so.1
	libm.so.6 => /lib64/libm.so.6
	libc.so.6 => /lib64/libc.so.6
	/lib64/ld-linux-x86-64.so.2
	libsystemd.so.0 => /lib64/libsystemd.so.0
$ ldd … | grep -Ei 'gtk|webkit|soup|javascriptcore'
(no output)
```

Seven lines in total; `libdbus-1` is there because `platform/linux_focus.rs`
speaks to KWin over D-Bus, and it pulls `libsystemd` in turn. `cargo tree -p
core | grep -Ei 'gtk|webkit|javascriptcore|soup'` is also empty — no crate in
the graph needs them, so this is not just "not linked", it is "not built".

---

## 9. Compile-time includes across the tree

This is the quiet dependency the design should know about. `include_str!` and
`include_bytes!` resolve relative to **the file that contains them**, not to the
including crate, so they keep working through a path include — and the build now
reads files outside `windows/src-tauri/src`:

| Site | Reads | Size |
|---|---|---|
| `i18n.rs:17-18` | `../../src/i18n/strings.json`, `../../src/i18n/extra.json` (the **TypeScript** tree) | 896 K + 556 K |
| `calcom.rs:20` | `calcom/defaults.json` (beside it) | — |
| `phone_link/relay_crypto.rs:456` | `../../../../android/relay/test-vectors.json` (the **Android** tree) | 14 K |
| `phone_link/hub.rs:1975, 2401` | `../../../src/mochi/wardrobe.ts`, `../../../src/core/pills.ts` (the **TypeScript** tree) | — |
| `launch.rs:507`, `phone_link/*.rs` | their own source, for "the file must not contain X" invariants | — |

All of them resolved and their tests pass, e.g. **[ran]**
`phone_link::relay_crypto::tests::data_frames_reproduce_the_vectors_byte_for_byte_and_open_back`
and `phone_link::hub::tests::only_the_known_wardrobe_values_are_sent`.
Consequences: (a) a daemon build depends on TypeScript and Android files staying
where they are, and (b) these invariants are *upstream's* tests — keeping them
running is a genuine benefit of reuse, since they catch upstream/TS drift on our
build too.

---

## 10. Judgement [infer, labelled]

**Is reuse by path plus shim workable? Yes, for the part the daemon needs, and
more cheaply than I expected.**

Share of `windows/src-tauri/src` (50,326 lines, matching DESIGN §2.1) that
compiles headless here:

| Scope | Lines | Share |
|---|---:|---:|
| Included by path, unedited | 27,285 | 54.2 % |
| + copied upstream lines | 28,264 | 56.2 % |
| Tiers A+B+C only (the daemon's own surface) | ~15,900 | 31.6 % |
| Tiers A+B only | ~13,000 | 25.9 % |

The 54 % figure is flattered by `phone_link/` (9,704 lines, 19 % of the tree,
2,255 of them tests): it is a bonus, not a need. The honest number for "what a
KDE daemon would reuse" is **about a third of the Rust tree — 15k–16k lines —
with zero edits to upstream and about 1k lines copied**, most of that the plain
half of `platform/linux.rs`.

That third contains exactly what DESIGN §2.3 says is worth keeping: the hook
installers, the relay, the chat providers, settings, secrets, recap, the service
pollers. It also contains `pipe.rs` — the agent-facing path — and that path
**actually works headless**: this spike's own test starts upstream's
`pipe::start`, connects to the Unix socket and receives the `hook` event on the
shim's bus. That is the single most reassuring result here, because the relay is
the thing every agent depends on.

**Three biggest costs or traps:**

1. **The transitive tail is where the merge pain lives, not the diff.** Files
   stay byte-identical, so there is no diff to resolve — but a module the daemon
   needs can silently acquire a reference into a tree the daemon deliberately
   dropped. Three examples found by accident here: `chat → mail` (2 items),
   `launch → flow → wayland → portal` (one clipboard call), `calcom → whatsapp`
   (one date function). Each was solvable in ~20 lines, but each is a place
   where an upstream commit turns `kde/` red without touching it. The cost is
   not editing upstream, it is **watching upstream**: CI on `kde/` against
   upstream `main` is mandatory, and someone must bisect the break.

2. **Global shortcuts cannot be reused at all.** `shortcuts.rs` and `portal.rs`
   (1,795 lines together) are written against `tauri-plugin-global-shortcut`'s
   key types. This is the one *architectural* loss: KDE gets KGlobalAccel / the
   XDG portal, written natively, and the "which key does what" table
   (`ActionDef`, `Binding`) has to be re-expressed. Not hard, but it is real work
   the "reuse" story does not cover, and it is the one place where the shim
   approach cannot be saved by copying.

3. **The seam is invisible until it moves.** Three values are duplicated by hand
   (`Shared`, `HUB_LABEL`, `WINDOW_LABEL`) and one type is frozen (`Bindings`).
   If upstream renames a label, adds a field to `Binding`, or changes what
   `Shared` holds, the daemon compiles and misbehaves — no compile error. This
   is the opposite failure mode from (1): silent instead of loud. The mitigation
   is a small set of assertions in `kde/` (e.g. a test that greps upstream for
   `HUB_LABEL` and `WINDOW_LABEL` and compares), and treating the copied types
   as pinned with a comment pointing at the upstream line range.

Two smaller notes worth recording:

- `path().resolve(Resource)` (§5.2) is the only faked behaviour that could bite
  in production, and only for a bundle-style install.
- Reusing these modules means reusing **their paths**: `settings.json` under
  `$XDG_CONFIG_HOME/coucou`, the log and inbox under `$XDG_DATA_HOME/coucou`,
  the relay socket at `$XDG_RUNTIME_DIR/coucou.sock`. A daemon built this way
  collides with an installed Coucou on the same machine — fine if the daemon
  replaces it on KDE, a problem if both are expected to coexist.

---

## 11. Pass condition

| Requirement | Result |
|---|---|
| Tier A compiles | **Yes** (with `platform/linux.rs` split, allowed by the brief) |
| Tier A tests pass | **Yes** — 146, all pass |
| Tier B compiles | **Yes** (with `flow/os_linux.rs` copied, allowed by the brief) |
| Tier B tests pass | **Yes** — 47, all pass |
| No GTK or WebKit linked | **Yes** — `ldd` has seven lines, none of them gtk/webkit/soup/javascriptcore; `cargo tree` has no such crate |
| Zero edits under `windows/` | **Yes** — `git status --porcelain windows/` empty |
| Tier C (bonus) | **Done** — 44 tests pass |
| Tier D | **Mostly** — `integrations`, `github`, `calcom`, `phone_link` pass; `portal` blocked on `tauri-plugin-global-shortcut` |

**Not determined:** nothing that affects the pass condition. The one question
this spike does not answer is whether the *behaviour* of the reused modules is
right for KDE — that is what the daemon's own integration tests will have to
show, and spike 2's territory.

---

## 12. Evidence files

| File | Contents |
|---|---|
| `evidence/cargo-build.txt` | `cargo build -p core`, exit 0 |
| `evidence/cargo-test.txt` | full `cargo test -p core` run, 524 passed / 3 ignored |
| `evidence/test-list.txt` | `cargo test -- --list`, 527 names (the per-module counts) |
| `evidence/ldd-test-binary.txt` | `ldd` of the test binary |
| `evidence/blocked-portal.txt` | `cargo check` errors for `portal.rs` |
| `evidence/blocked-shortcuts.txt` | same for `shortcuts.rs` |
| `evidence/blocked-island.txt` | same for `island.rs` |
