# Work package: usage (plan usage of Claude and Codex, for every UI)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

One place where a UI reads how much of the user's AI plans is used, the way
upstream Coucou's plan pills show it (docs/kde/FEATURES.md section 3.7; code
in `windows/src-tauri/src/claude.rs`, `claude_code.rs`, `codex_plan.rs`,
`hooks.rs`; the daemon already reuses upstream Rust through `kde/core`, see
`kde/core/src/lib.rs` and `kde/shim`).

Build `kde/daemon/src/usage/` with:

- `Usage1.Snapshot() -> s`: JSON
  `{ "plans": [ { "id": "claude", "label": "Claude", "windows": [ { "label":
  "5h", "usedPct": 41, "resetsAt": "…" }, { "label": "7d", "usedPct": 44,
  "resetsAt": "…" } ], "source": "statusline" | "api" | "file", "asOf": "…",
  "stale": false } , { "id": "codex", … } ] }`. A plan the user does not
  have is absent. Never an invented number: no source, no entry.
- A `Changed(json s)` signal when a number changes (at most once a minute).
- Sources, in order of preference, all read-only and local: what Claude Code
  already writes or reports (study how upstream gets the plan percentage:
  the status-line relay and any cached file), and Codex's own files under
  `~/.codex` (see `codex_plan.rs`). No network call that upstream does not
  already make; if upstream calls an API with the user's stored credentials,
  describe it in your report and leave it **off** behind a
  `usage.network = false` default, do not enable it.

## You own

`kde/daemon/src/usage/**`, a new `kde/dbus/org.coucou.Usage1.xml`, a new
section "Added in 1.6: plan usage" appended to `kde/dbus/CONTRACT.md` (append
only), and `kde/core/**` only if you must expose more upstream code (say what
and why). Registering the interface needs `main.rs` / `dbus.rs`, which you do
not own: give the exact diff in your report.

## Tests

Unit tests with synthetic files in a throwaway home for every source and for
"no source: no entry"; the JSON shape; the once-a-minute limit. Run the whole
suite as README rule 4 says; state the counts.

## Report

`kde/work/usage.REPORT.md`, as README rule 9 says. Say plainly which sources
exist on this machine and which you could only test with synthetic data.
