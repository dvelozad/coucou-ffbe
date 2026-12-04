# Work package "storage": org.coucou.Storage1 and projects

## You own
`kde/daemon/src/storage/` (create it). Same rules as the other daemon packages
(own worktree; `main.rs`/Cargo changes as diffs in the report).

## Context
`kde/dbus/org.coucou.Storage1.xml`, `kde/dbus/CONTRACT.md` 1.1 (StorageStatus,
Project, RecentFile, TransferOptions and its rules, behaviour 7-8),
`docs/kde/DESIGN.md` §6.5. On this machine: the Dropbox client runs (`dropbox
status`, `dropbox filestatus <path>`, `dropbox sharelink <path>`), the synced
folder is `~/Dropbox` (it may be a symlink: resolve it); an rclone remote
`gdrive:` (`rclone listremotes`, `rclone about gdrive: --json`, `rclone link`,
`rclone copyto`), mounted by a user systemd unit when its USB drive is present
(read `systemctl --user cat` of units whose ExecStart runs `rclone mount`, and
`/proc/mounts`); `dbxcli` is not installed (support it when present). An older
project register exists at `~/.config/coucou/lab-projects.json` (read it once to
seed `projects.json` if that does not exist; read-only).

## Build
1. Provider discovery and `Status` (refreshed every 60 s and on demand; CLI
   calls with timeouts; a missing tool is `missing`, not an error).
2. Projects: `Projects`, `SetProject` (validated: ids `[a-z0-9-]{1,40}`,
   folders absolute and existing, cloud paths relative, provider known),
   stored in `~/.config/coucou/projects.json`, atomic write, 0600. Also derive
   a project's herdr `workspaceLabels` match so a session can be mapped to a
   project (expose `pub fn project_for(cwd, workspace_label) -> Option<String>`
   for the registry's owner to use later).
3. `Recent(project, limit)`: newest files under the project's cloud folders
   (local Dropbox folder: walk with a depth and count limit; rclone: `rclone
   lsjson --max-depth 2` against the mount if mounted, else the remote; cache
   60 s). `synced` from `dropbox filestatus` for Dropbox paths.
4. `FileTo`/`Upload`: background jobs with `JobProgress`/`JobDone`. Dropbox:
   copy into the synced folder (never move); rclone: `rclone copyto` with
   `--stats` parsed for progress; dbxcli: `dbxcli put`. Enforce every rule in
   TransferOptions: copy only, no case-only name collisions, 500 MB and raw
   formats need confirmation, unique names unless `overwrite`. Paths must be
   regular files the user owns; refuse anything under `/proc`, `/sys`, device
   files, and directories (say how directories should work later).
5. `ShareLink` (Dropbox via `dropbox sharelink`, rclone via `rclone link`),
   `Reveal` (`dbus-send` to `org.freedesktop.FileManager1.ShowItems`, or
   `xdg-open` of the parent).
6. Caller checks on `SetProject`, `FileTo`, `Upload`, `ShareLink`.

## Safety
Tests never touch the real Dropbox, Drive or home: a throwaway HOME with a fake
`~/Dropbox`, and the CLIs behind a trait with fakes. One live **read-only**
check gated behind `COUCOU_LIVE_STORAGE=1` may run `Status` and `Recent` on the
real machine and print counts and states only. No live transfer, no live
share link (a link can expose a file): the coordinator runs those with the user.

## Done when
Tests pass (throwaway HOME); the report maps each rule to its test and shows
the live read-only Status line (states only).
