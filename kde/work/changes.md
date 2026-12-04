# Work package: changes (a session's full diff, and opening it in an editor)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

A session page shows only the first changed lines of each edit. Add the whole
picture and a way out to the editor (docs/kde/FEATURES.md 1.5 "Diff viewer
card", 3.6 "Open in VS Code").

1. **Daemon** (`kde/daemon/src/changes/`, contract 2.0 additive, served on
   `org.coucou.Sessions1` is not yours, so make a new interface
   `org.coucou.Changes1`):
   - `Diff(session s) -> s`: what changed in the session's working folder
     (its `cwd` from the registry): `{ "root": "<repo top>", "branch": "…",
     "files": [ { "path", "status": "modified|added|deleted|renamed|untracked",
     "added", "removed", "binary": false, "hunks": [ { "header": "@@ …",
     "lines": [ { "sign": "+|-| ", "text" } ] } ] } ], "truncated": false }`
     from `git -C <cwd> diff HEAD --no-color --no-ext-diff` plus untracked
     files (`git ls-files --others --exclude-standard`, shown as added, first
     200 lines). Read-only git commands only; `GIT_OPTIONAL_LOCKS=0`; no pager;
     5 s limit; 400 KB of diff at most (then `truncated: true`); 300 lines per
     file at most. A folder that is not a git repository answers
     `{ "root": null, "files": [] }`. A session on another machine: the same
     two commands over ssh with the machine's herdr target, exactly the way
     `kde/daemon/src/remote.rs` reaches a machine (reuse its connection
     options; a fixed command, the folder passed safely quoted, never a
     user-built shell string). Remote is allowed to fail with a sentence.
   - `OpenEditor(session s) -> b`, caller-checked (see `kde/daemon/src/caller.rs`
     and how other interfaces call it): local, `code <cwd>` when `code` is on
     PATH, else `xdg-open <cwd>`; remote, `code --remote ssh-remote+<target>
     <cwd>`. Spawned detached, never waited on, never a shell.
   - Tests: a throwaway git repo built in the test (modified, added, deleted,
     renamed, untracked, binary), the caps, a non-repo folder, quoting for the
     remote command (unit test of the command line only, no ssh run).
2. **Widget**: `contents/ui/DiffView.qml`, a self-contained view taking
   `daemon` and `sessionId`, that calls `Changes1.Diff` through
   `daemon.call(...)` (see `ui/Daemon.qml` `call`): a file list (status
   letter coloured, +/−, path), each file folding open to its hunks in a
   monospace block with added/removed lines coloured from the look object
   (`look` property, keys `ok`, `bad`, `dim`, `codeBg`, `mono`, `monoSize`;
   see `code/palettes.js`), a "Refresh" and an "Open in editor" button. Large
   diffs stay fast: a ListView, not a Repeater of everything.
   `wantedHeight` like the other pages. Pure helpers in
   `contents/code/changes.js` with `kde/widget/tests/changes.test.mjs`.
   Hooking it into the session page (`SessionDetail.qml`, a "Changes" toggle
   beside "Continue in terminal") is not yours: exact diff in your report.

## You own

`kde/daemon/src/changes/**`, new `kde/dbus/org.coucou.Changes1.xml`, a new
section "Added in 2.0: changes" appended to `kde/dbus/CONTRACT.md`,
`contents/ui/DiffView.qml`, `contents/code/changes.js`,
`kde/widget/tests/changes.test.mjs`. `main.rs`: exact diff in your report.

## Report

`kde/work/changes.REPORT.md`, as README rule 9 says.
