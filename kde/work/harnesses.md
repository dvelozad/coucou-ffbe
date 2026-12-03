# Work package "harnesses": the harness registry, hook installers, Harnesses1

## You own
`kde/daemon/src/harnesses/` (create it) and `kde/daemon/data/harnesses.toml`
(create it). Nothing else. You work in your own git worktree (given in the
prompt). If you must register your module in `main.rs`, put the exact diff in
your report instead; the coordinator applies it. (For your own testing you may
add the two lines locally, but say so.)

## Context
`docs/kde/DESIGN.md` §5.4 and §6.1; `kde/dbus/CONTRACT.md` (Harness,
HookPlan, Harnesses1); `kde/dbus/org.coucou.Harnesses1.xml`;
`kde/spikes/4-approvals/REPORT.md` (another tool already has hooks in the
same slots; keep them); upstream's installers, reused through `coucou-core`:
`windows/src-tauri/src/hooks.rs` (Claude Code), `agents.rs` (the others),
`config_file.rs` (the safe writer: strict read, diff, dated backup,
fingerprint, atomic rename), `agent_hooks.rs` (status). Read how
`kde/core/src/lib.rs` exposes them.

## Build
1. **Registry** (`harnesses/registry.rs`): load the shipped
   `kde/daemon/data/harnesses.toml` (compiled in with `include_str!`), then
   `~/.config/coucou/harnesses.toml` if present (entries with the same id
   override; new ids add). Fields per entry, as DESIGN §5.4: `id`, `kind`
   (hook format: claude, codex, gemini, agy, opencode, cursor, copilot, amp,
   hermes, muse), `label`, `detect` (env name → glob on the value, and/or
   argv0), `config_dir`, `launch`, `resume`, `transcripts`, `quota`. Ship
   entries for: claude, fcc-claude (`CLAUDE_CONFIG_DIR=*/.claude-fcc`,
   config `~/.claude-fcc`, launch `fcc-claude`), claude-omni (`*/.claude-omni`,
   `~/.claude-omni`, launch `claude-omni`), codex, opencode, agy, gemini. Add
   a `pub fn classify(agent_label, argv0, env_lookup) -> Option<id>` the herdr
   module can later call instead of its own small table (say so in the report;
   do not edit `herdr/`).
2. **Status**: per entry, `installed` (the launch command exists on PATH),
   `hooks` (installed | missing | outdated | unsupported, from upstream's
   status code pointed at the entry's config dir), `approvals`
   (full | shell-only | status-only, as the agent survey found: claude family,
   codex, opencode, copilot, muse full; agy shell-only; gemini, cursor, amp,
   hermes status-only), `configDir`, `otherHooks` (names of other commands in
   the same hook events, shown as their program's file name only).
3. **Plans**: `PreviewInstall(id)` builds the exact change upstream's
   installer would make **for that entry's config dir** (this is the new part:
   upstream installs Claude Code only into `$CLAUDE_CONFIG_DIR` of its own
   process; you must target `~/.claude-fcc/settings.json` for fcc-claude
   without changing the daemon's environment), as a HookPlan with a unified
   diff, the backup path it would use, the fingerprint, and `keeps` listing
   other tools' entries that stay. `ApplyInstall(id, fingerprint)` re-reads,
   re-plans, refuses with `org.coucou.Error.Stale` if the fingerprint differs,
   else writes through the safe writer (dated backup first). Remove mirrors it.
   The relay command written is the installed relay path
   (`~/.local/share/coucou/bin/coucou-hook`, as upstream) and the plan says
   where it comes from.
4. **org.coucou.Harnesses1** (`harnesses/iface.rs`) per the XML, registered by
   a `pub async fn start(conn) -> zbus::Result<()>`; `ApplyInstall` and
   `ApplyRemove` call `crate::caller::allowed(&header, "Harnesses1").await`
   and refuse otherwise. `Changed` after every apply.

## Safety (this package writes other programs' config files)
- **Every test runs with a throwaway HOME** (README rule 4). Add a guard in
  the apply path: if the target path is under the real home and an
  environment variable `COUCOUD_TEST` is set, refuse; tests set it. Never run
  the daemon or any test against the real home.
- Never remove or reorder another tool's hook entries; never touch files other
  than the planned ones; never write without a matching fingerprint.
- Fixtures are synthetic copies of each format, including one Claude
  `settings.json` that already holds a foreign PermissionRequest hook and a
  status line, to prove they survive install and remove byte-for-byte except
  for Coucou's own entries.

## Done when
`build-daemon.sh test -p coucoud` passes (throwaway HOME); the report shows,
for each shipped harness against a fixture home, the preview diff, the apply,
the status flip to installed, the remove, and the file returned to its original
bytes; and the foreign-hook fixture survives both ways.
