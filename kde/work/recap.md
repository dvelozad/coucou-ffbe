# Work package: recap (history, statistics and the weekly recap)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

Upstream Coucou keeps a history of what the agents did and shows a weekly
recap and statistics (docs/kde/FEATURES.md section 3.8; code
`windows/src-tauri/src/recap.rs` and `windows/src/recap/`). Give the native
daemon the same, as data for any UI.

- `kde/daemon/src/recap/`: record, as they happen in the registry
  (`kde/daemon/src/registry.rs`, subscribe to its changes the way
  `kde/daemon/src/herdr/iface.rs` `forward_signals` does) and from approvals'
  `Resolved` outcomes (read `kde/daemon/src/approvals/` for how to observe
  them without changing it; if that is impossible without editing a file you
  do not own, say so and give the diff): a session finishing (harness,
  machine, project, how long it worked), an error, an approval decided (allow
  / deny / rule / terminal; never the command), a question answered. One line
  of JSON per event in `~/.local/share/coucou/kde-history.jsonl` (0600,
  append; rotated at 5 MB keeping one old file). No prompts, commands, paths
  beyond the project's name, or text of any kind: counts and names only.
- `org.coucou.Recap1`: `Stats(range s) -> s` for `"today" | "week" | "month" |
  "all"`: totals (sessions finished, errors, hours worked, approvals by
  outcome), per harness, per machine, per project, per day (for a bar chart),
  the busiest hour, the longest session. `Week(offset i) -> s`: the recap of
  the week `offset` weeks ago (0 = this one): the same numbers plus two or
  three plain facts chosen by rule ("Most of the work was on PCKR258", "12
  approvals, all allowed"), each a fixed template with numbers, never
  generated text. Reuse upstream's `recap.rs` logic through `kde/core` where
  it fits (say what you reused).
- Tests with synthetic events in a throwaway home: file format and rotation,
  each statistic, week boundaries (weeks start on Monday, local time), an
  empty history.

## You own

`kde/daemon/src/recap/**`, a new `kde/dbus/org.coucou.Recap1.xml`, a new
section "Added in 1.8: history and recap" appended to `kde/dbus/CONTRACT.md`
(append only), `kde/core/**` only if you must expose upstream code. `main.rs`
wiring: exact diff in your report.

## Report

`kde/work/recap.REPORT.md`, as README rule 9 says.
