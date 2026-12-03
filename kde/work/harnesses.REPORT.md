# Work package "harnesses": report

Branch `p2-harnesses`, worktree `$HOME/coucou-wt/harnesses`. Nothing was
committed.

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/data/harnesses.toml` | 117 | The shipped registry: 7 entries, commented, with the detection rules |
| `kde/daemon/src/harnesses/mod.rs` | 135 | The seam: `Harnesses` (list/preview/apply), `Failure`, `start(conn)` |
| `kde/daemon/src/harnesses/registry.rs` | 499 | Shipped + user TOML, overlay by id, `classify`, glob matching |
| `kde/daemon/src/harnesses/install.rs` | 1215 | HookPlan, the apply, the per-kind formats, the test guard, state reading |
| `kde/daemon/src/harnesses/status.rs` | 140 | The contract's `Harness` row, PATH lookup, the approvals column |
| `kde/daemon/src/harnesses/iface.rs` | 174 | `org.coucou.Harnesses1`, caller check, `org.coucou.Error.*`, `Changed` |
| `kde/daemon/src/harnesses/tests.rs` | 406 | Fixture-home round trips, staleness, plugins, the bus path |
| `kde/daemon/src/harnesses/plugins/{opencode.js,amp.ts,hermes.py,hermes.yaml}` | 260 | Upstream's plugin templates, copied verbatim (why below) |

### Registry (`registry.rs`, `data/harnesses.toml`)

Field set exactly as DESIGN §5.4: `id`, `kind`, `label`, `detect` (`env` map →
glob on the value, and/or `argv0` globs), `config_dir`, `launch`, `resume`,
`transcripts`, `quota`. Shipped entries: `claude`, `fcc-claude`
(`CLAUDE_CONFIG_DIR=*/.claude-fcc`, `~/.claude-fcc`, launch `fcc-claude`),
`claude-omni` (`*/.claude-omni`, `~/.claude-omni`, launch `claude-omni`),
`codex`, `opencode`, `agy` (config dir `~/.gemini/config`, labels and config
dirs taken from `kde/mock/fixtures/default.json`), `gemini`. A user entry with
the same id replaces the shipped one in place; a new id is appended. An
unreadable or invalid user file is ignored **as a whole** (the shipped registry
stays in force, the reason is logged without any path) rather than half-applied.

`config_dir` must be absolute, `~/…` or `$HOME/…`; anything else is refused when
the registry is read. Nothing expands other environment variables: the daemon's
environment must not decide where another program's config is written.

Detection: an entry is a candidate when its `kind` or `id` equals herdr's agent
label; an entry that states a condition only matches if `env` or `argv0` matches
(they are alternatives, because a wrapper may exec the base program); a base
entry scores 0 and loses to any variant that recognised the pane.

**For the herdr package** (README: don't edit `herdr/`): the entry point is

```rust
Registry::classify(&self, agent_label: &str, argv0: Option<&str>,
                   env: &dyn Fn(&str) -> Option<String>) -> Option<String>  // the id
```

`env` is a lookup by variable *name*; only names the registry mentions are
asked for and values are compared then dropped. Signature differs from the
brief's sketch by taking `argv0` as `Option<&str>` (a pane process may have
none) and the lookup as a trait object so it cannot capture or keep values.
`herdr/variant.rs` still uses its own `RULES` table; rewiring it is the herdr
owner's change, and I did not touch that file.

### Status (`status.rs`)

Per entry: `installed` (launch[0] exists and is executable, absolute or on
`PATH`), `hooks` (`installed | missing | outdated | unsupported`),
`approvals` (claude family, codex, opencode, copilot, muse → `full`; agy →
`shell-only`; gemini, cursor, amp, hermes → `status-only`), `configDir` (as the
registry writes it, `~/.claude-fcc`), `otherHooks` (other tools' commands in the
same hook file, by program file name only, deduplicated). One extra field
`error` appears only when `hooks` is `unsupported` and says why (a file that is
not JSON, an unexpected type, a plugin file somebody else wrote). Extra fields
are additive per CONTRACT.md.

`outdated` means: Coucou's entries are there, but removing them and installing
what this build would write does not reproduce the file. That catches a relay
path that moved and events this build no longer writes — the case upstream
describes for Antigravity's 10 s → 120 s PreToolUse change. The comparison is on
JSON values, so another tool reformatting the file does not read as outdated.

Presence is decided the way upstream's `hooks::status()` decides it (a Coucou
entry in **any** event), not the way `agent_hooks::claude_hooks_present` does
(SessionStart only — that is the pill's heuristic, and it would report a config
carrying only a `PreToolUse` entry as not installed).

### Plans and applies (`install.rs`)

`PreviewInstall`/`PreviewRemove` return the CONTRACT `HookPlan`
(`harness`, `fingerprint`, `files[{path, exists, backup, diff}]`, `keeps`) plus
`relay {path, exists, from}`. `keeps` is `<program> on <event>` per other tool's
command in the events we write (the Claude fixture gives
`["orca-hook on PermissionRequest"]`). Display paths are shortened against the
home (`~/.claude-fcc/settings.json`). `diff` is upstream's own house diff from
`config_file::unified_diff` (`  `/`- `/`+ ` lines, three lines of context, `…`
between hunks) — no `---`/`+++`/`@@` headers; the contract's example is
illustrative and matching the app's diff was the safer choice.

`ApplyInstall`/`ApplyRemove` re-read, re-plan, compare the fingerprint
(`org.coucou.Error.Stale` if it moved), run the guard, then write through
`config_file` (strict read, dated backup per existing file, atomic rename,
permissions and symlinks kept). The reply is the plan that was applied plus
`applied: true` and `backups: [...]`.

**Targeting is the new part.** Upstream's installers write under this process's
home or `$CLAUDE_CONFIG_DIR`. Here every entry writes to its own `config_dir`:
`fcc-claude` → `~/.claude-fcc/settings.json` with the daemon's environment
untouched (proved by `the_fcc_and_omni_variants_write_their_own_settings_files`,
which also asserts `~/.claude/settings.json` is *not* created). Consequences of
that choice, stated plainly:

- the shipped `claude` entry no longer follows `$CLAUDE_CONFIG_DIR` the way
  `hooks::settings_path()` does. If a user runs plain `claude` with
  `CLAUDE_CONFIG_DIR` set elsewhere, they need an entry for it; that is what the
  registry is for, and DESIGN §5.4 says the registry decides.
- the relay command written is `settings::hook_exe_path()` =
  `$XDG_DATA_HOME/coucou/bin/coucou-hook` (upstream's path), quoted as
  `agents::Relay`/`Shell` quote it for the shell each agent uses. `relay.exists`
  says whether that file is there yet: **it is not installed by anything in this
  package** — `hooks::ensure_hook_exe` needs the app handle upstream and is
  another package's work. Plans point at the path regardless, as upstream does.

### Iface (`iface.rs`)

`List`, `PreviewInstall`, `ApplyInstall`, `PreviewRemove`, `ApplyRemove`,
`Changed`, exactly the XML (a test introspects the served interface and compares
both directions against `kde/dbus/org.coucou.Harnesses1.xml`). `ApplyInstall` and
`ApplyRemove` call `crate::caller::allowed(&header, "Harnesses1")` and return
`org.coucou.Error.Refused` otherwise. `Changed` is emitted after every
successful apply, from the same method (zbus `#[zbus(signal_emitter)]`).
`start(conn)` registers the interface at `crate::OBJECT_PATH`; the name is still
claimed last by `dbus::claim_name`.

## Safety

- **Test guard** (`install::guard`): when `COUCOUD_TEST` is set, a write to any
  path under the account's real home (from the passwd entry — *not* `$HOME`,
  which a test has already replaced) is refused with `org.coucou.Error.Refused`
  before anything is planned or written. Every test in this package sets
  `COUCOUD_TEST` first; `an_apply_under_the_real_home_is_refused_before_anything_is_planned`
  points an entry at `~/.coucou-guard-test-must-never-exist` and asserts the
  refusal and that nothing was created.
- Other tools' entries are never removed or reordered: installs replace only
  Coucou's own groups, removals filter only Coucou's, and a foreign hook group
  named `coucou` in Antigravity's file is refused rather than replaced.
- A plugin file Coucou did not write (no `generated by Coucou` marker) is
  refused for install and for remove.
- Nothing is written without a matching fingerprint, and nothing outside the
  planned files is touched.
- Verified afterwards that no file of ours landed under the real home: no
  `.bak-YYYYMMDD-HHMMSS` files and no `plugins/coucou.{js,ts}` under
  `~/.claude*`, `~/.codex`, `~/.gemini`, `~/.config/opencode`, `~/.config/amp`,
  `~/.copilot`, `~/.config/muse`, `~/.hermes` (`find` run, empty).

## How it was tested

Throwaway home, throwaway runtime dir, private bus. Note that in zsh the
README's `CARGO_HOME=$HOME/.cargo` expands `$HOME` *after* the prefix
assignment, so it must be passed explicitly (the coordinator may want to fix
README rule 4's snippet; not my file):

```sh
cd $HOME/coucou-wt/harnesses
T=$(mktemp -d); mkdir -p "$T/run"; chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  COUCOUD_BUS_TEST=1 \
  dbus-run-session -- linux/kde/build-daemon.sh test -p coucoud --locked
```

Result: **122 passed, 0 failed** (whole `coucoud` suite; 34 of the 122 are this
package's). Without
`COUCOUD_BUS_TEST=1` the suite is 122 passed with the bus test skipped by design
(a desktop session always exports `DBUS_SESSION_BUS_ADDRESS`; the suite's
default command must never touch the user's bus). `cargo build --locked` passes.
No new warnings: the only one left is `herdr/client.rs::at` (pre-existing, not
this package).

A live smoke test of the daemon on a private bus
(`dbus-run-session`, `COUCOUD_BUS_NAME=org.coucou.DaemonSmoke`, throwaway home
with a `~/.claude-fcc/settings.json` holding another tool's `PermissionRequest`
hook):

- `Harnesses1.List` → 7 rows, `configDir` and `otherHooks: ["orca-hook"]` as
  expected, `installed` reflecting this machine's PATH.
- `Harnesses1.PreviewInstall fcc-claude` → plan for
  `~/.claude-fcc/settings.json`, backup
  `~/.claude-fcc/settings.json.bak-20261204-003904`, the other tool's hook kept
  in the diff context, relay `'<tmp>/.local/share/coucou/bin/coucou-hook'`.
- `Harnesses1.ApplyInstall` from `busctl` → refused
  ("caller: refused Harnesses1 from :1.4 (/usr/bin/busctl)"); the file's md5
  unchanged.

### Per shipped harness, against a fixture home (Done when)

Every row is asserted by `tests.rs` (`every_shipped_harness_installs_and_removes_cleanly`
plus the dedicated tests): preview shows the diff, apply writes it, `hooks` flips
to `installed`, a second preview is `"No change."`, remove, `hooks` back to
`missing`, and the file byte-identical to what it was.

| id | file | fixture before install | after remove |
|---|---|---|---|
| claude | `~/.claude/settings.json` | foreign `PermissionRequest` hook, `statusLine`, `permissions` | original bytes |
| fcc-claude | `~/.claude-fcc/settings.json` | same shape, foreign hook | original bytes |
| claude-omni | `~/.claude-omni/settings.json` | same shape, foreign hook | original bytes |
| codex | `~/.codex/hooks.json` | foreign `PermissionRequest` group, `trusted` | original bytes |
| opencode | `~/.config/opencode/plugins/coucou.js` | absent (Coucou's own plugin) | file removed |
| agy | `~/.gemini/config/hooks.json` | foreign named group `orca` | original bytes |
| gemini | `~/.gemini/settings.json` | foreign `BeforeTool` group, `theme` | original bytes |

The foreign-hook case is also asserted semantically
(`a_foreign_permission_hook_and_a_status_line_survive_both_ways`): the other
tool's group is still first in `PermissionRequest`, `statusLine`, `model` and
`permissions` are untouched, `keeps` is `["orca-hook on PermissionRequest"]`.

An abridged, line-wrapped plan for `fcc-claude` (captured from a live daemon on a
private bus with a fixture home, then re-wrapped to fit the page; the diff is cut
after two hunks and `…` is the diff's own context gap):

```json
{"harness":"fcc-claude","fingerprint":"69b46df2d6ec9540",
 "files":[{"path":"~/.claude-fcc/settings.json","exists":true,
           "backup":"~/.claude-fcc/settings.json.bak-20261204-003904",
           "diff":"  …\n              \"command\": \"/usr/local/bin/orca-hook\"\n            }\n          ]\n+       },\n+       {\n+         \"hooks\": [\n+           {\n+             \"type\": \"command\",\n+             \"command\": \"'<data>/coucou/bin/coucou-hook' PermissionRequest\",\n+             \"timeout\": 120\n           }\n         ]\n+     ],\n+     \"SessionStart\": [ … ]\n …"}],
 "keeps":["orca-hook on PermissionRequest"],
 "relay":{"path":"<data>/coucou/bin/coucou-hook","exists":false,
          "from":"coucou_core::settings::hook_exe_path() ($XDG_DATA_HOME/coucou/bin/coucou-hook)"}}
```

After `ApplyInstall` the same call returns `applied: true` and
`backups: ["~/.claude-fcc/settings.json.bak-…"]`; `Harnesses1.List` then reports
`"hooks":"installed"` for that entry, and `ApplyRemove` returns the file to the
bytes it had (the test asserts them with `assert_eq!` on `Vec<u8>`).

Other cases covered: a config edited after the preview → `Stale`, bytes left as
the other program wrote them; an old relay path in the entries → `outdated`; a
foreign plugin file → `unsupported` + refused and left alone; a config file
Coucou created → after remove it holds `{}` (upstream's behaviour for JSON
configs, not a deletion); unknown id → `NotFound`; `List` shape against the
contract; the whole bus path with an allow-listed caller (write, then `Stale` by
error name).

### Why some upstream code is copied, and how that is held honest

Everything upstream exposes is reused: `hooks::HOOK_EVENTS` (Claude event list
and timeouts), `agents::{Relay, Shell}` (command line and quoting),
`agy_approvals::HOOK_TIMEOUT`, `config_file` (read, diff, backup, fingerprint,
rename), `settings::hook_exe_path`. The merge rules (`merged`, `without_ours`,
`groups_install`, `agent_edits`, the plugin templates) are **private** upstream
and bound to this process's home, so they are copied — the design accepts copied
modules with the merge cost written down (§5.2). Two tests hold the copy to
upstream's source file: `the_copied_plugins_are_still_upstreams` (four templates,
byte for byte) and `the_copied_event_lists_are_still_upstreams` (event lists,
timeouts, markers, whitespace-insensitive). They fail the day upstream changes
one, which is the moment to copy again.

## What is not done, and what does not work

- **Kinds without a shipped entry are implemented but not round-tripped against
  a home**: `cursor`, `copilot`, `muse`, `amp`, `hermes` (formats copied; unit
  tests for copilot's remove-leaves-foreign-entries and Antigravity's named
  group; no end-to-end test, no shipped entry). A user adding one of those
  entries gets the right file paths and format, but treat it as unproven here.
- **Resume commands**: only the Claude family has one (`--resume {session}`,
  from DESIGN §5.4). `codex`, `opencode`, `agy`, `gemini` have `resume = []`
  because I could not verify their flags here; the UI must read empty as "not
  resumable". `transcripts` for `opencode`/`gemini` are the harnesses' data roots
  and are also unverified; `agy` has none.
- **The relay binary is not installed** by anything: `relay.exists` will be
  false until the relay package puts `coucou-hook` at
  `$XDG_DATA_HOME/coucou/bin/`. Installing a harness before that writes a
  command that does not run yet — the plan says so, and the UI should show it.
- **`Changed` is not observed end-to-end from a real UI**: the bus test uses
  this test binary as the allow-listed caller and does not subscribe to the
  signal (no stream helper in the daemon's dependency set). The emission is the
  same generated-signal call `approvals` uses, and the method returns after it.
- **No agent was started, no hook was installed for real**, no `~/.claude*`,
  `~/.codex`, `~/.gemini` file was touched (rule 3).
- No live herdr classification: `Registry::classify` is tested on synthetic
  inputs only, and `herdr/` was not edited.
- The registry is re-read on every `List`/preview/apply (no restart needed) but
  an edit while a plan is on screen makes the plan `Stale` — that is the
  intended behaviour, not a bug, and the UI must re-preview.
- No i18n on these strings (the daemon layer has none; `agents`' upstream
  messages are translated, the ones I wrote are English only).
- The tests set `COUCOUD_TEST`, `COUCOUD_ALLOW_EXE` and (for the bus test)
  `COUCOUD_BUS_TEST` with `std::env::set_var` inside the test process; that is
  process-global and only acceptable because it is a test binary.

## Requests for files I do not own

### 1. `kde/daemon/src/main.rs` (already applied locally, as the brief allows)

```diff
@@
 mod approvals;
 mod caller;
 mod dbus;
+mod harnesses;
 mod herdr;
 mod registry;
@@
     herdr::start(registry.clone(), &conn).await?;
     approvals::start(registry.clone(), &conn).await?;
+    harnesses::start(&conn).await?;
     dbus::claim_name(&conn).await?;
```

### 2. `kde/daemon/Cargo.toml` (already applied locally, for the same reason)

```diff
@@
 zbus = { version = "5", default-features = false, features = ["tokio"] }
+# The harness registry (harnesses/registry.rs). Parse only: the daemon reads
+# TOML and never writes it.
+toml = { version = "1", default-features = false, features = ["std", "parse", "serde"] }
```

### 3. `kde/Cargo.lock` (changed by the dependency above)

28 added lines only: the `toml` edge in `coucoud`, and the three packages that
were not already in the file (`toml 1.1.6+spec-1.1.0`, `serde_spanned 1.1.1`,
`toml_writer 1.1.2+spec-1.1.0`; `toml_datetime`, `toml_parser`, `winnow`,
`serde_core`, `indexmap` were already there). A plain `cargo build` also
downgraded `async-lock` 3.5.0→3.4.2 and `bumpalo` 3.20.4→3.20.3 while
re-resolving; I reverted those two by hand so the lock has no unrelated churn,
and `cargo build --locked` passes.

### 4. Request to upstream (`windows/`, not mine to change)

Add to `windows/src-tauri/src/agents.rs` / `hooks.rs`:

```rust
// agents.rs — the same edits, for another home and config dir.
pub fn edits_in(agent: Agent, home: &Path, relay: &Relay, install: bool) -> Vec<FileEdit<'static>>;
// and make the plugin templates public data:
pub const OPENCODE_PLUGIN: &str;  // amp, hermes, hermes_yaml likewise
```

With `edits_in` (and a `hooks::edits_in(config_dir, install)` for Claude Code),
`kde/daemon/src/harnesses/install.rs` drops its copied rules and the four files
under `plugins/`, and the drift tests become unnecessary. Until then, those two
tests are the guard.

### 5. Coordinator: README rule 4

The `CARGO_HOME=$HOME/.cargo` in the example expands after `HOME="$T"` under
zsh and makes cargo disappear; passing the real path explicitly (or exporting
`CARGO_HOME` before the prefix list) avoids it. Everything else in the rule
works as written.
