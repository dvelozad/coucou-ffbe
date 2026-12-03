# Phase 1 work packages: rules

Each work package has a brief (`<name>.md` in this folder) and an owner (one
worker agent). Read `docs/kde/DESIGN.md` (sections 5 and 10a) and
`kde/dbus/CONTRACT.md` before starting. The contract is frozen: if your work
seems to need a change to it, stop and say so in your report instead.

## Where you work

The `herdr` and `approvals` packages each run in their **own git worktree**
(a separate checkout on its own branch), given in the prompt; work only there.
The coordinator merges the branches. `mock` works in the main checkout.

## Rules

1. **Own only your paths.** Each brief lists the files and folders you may
   create or edit. Everything else is read-only, including `kde/daemon/src/
   main.rs`, `dbus.rs`, `registry.rs`, `kde/dbus/`, `windows/`, `linux/`,
   `docs/`. If you need a change in a file you do not own, write it in your
   report as a request with the exact diff.
2. **No git writes** (`commit`, `push`, `checkout`, `stash`, `reset`, `add`,
   `worktree`, `rebase`). The coordinator reviews and commits.
3. **Do not touch the user's setup.** No edits under `~/.config`, `~/.claude*`,
   `~/.codex`, `~/.gemini`, `~/.local`; no hook installation for real; no
   `sudo`; no package installs; no systemd changes; never restart `plasmashell`.
4. **Builds and tests** go through `linux/kde/build-daemon.sh` (system
   compiler; any cargo arguments, e.g. `build-daemon.sh test -p coucoud`).
   Tests that write files or bind sockets run with a throwaway home:
   ```sh
   # Under zsh, $HOME in the same prefix list expands after HOME="$T":
   # give CARGO_HOME/RUSTUP_HOME as fixed paths.
   T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
   HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
     XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
     linux/kde/build-daemon.sh test -p coucoud
   ```
   Anything that registers a bus name runs on a private bus:
   `dbus-run-session -- <command>`. Never claim `org.coucou.Daemon` on the
   user's session bus.
5. **herdr.** Reading is free (`session.snapshot`, `events.subscribe`, list,
   get, `pane read`). Anything that writes to a pane or changes layout is
   allowed **only on panes you created yourself in your own tab** (create them
   with `herdr pane split` from your own pane, record their ids, close them when
   done). Never `herdr server …`. Other panes belong to the user and to other
   agents.
6. **No agent is started for real** except as your brief allows, and never with
   the user's hooks changed.
7. **Privacy.** No pane text, titles, paths or environment values in logs,
   fixtures or reports. Use synthetic data in tests.
8. **Quality bar.** Unit tests for the logic you write; no `unwrap()` on
   anything that comes from outside (sockets, JSON, files); no panics in
   long-running tasks; errors become `org.coucou.Error.*` on the bus. Comments
   say why, not what. Match the style of `kde/daemon/src/registry.rs`.
9. **Report.** When done, write `kde/work/<name>.REPORT.md`: what was built
   (files), how it was tested (commands and results), what is not done, and
   any requests for files you do not own. State plainly what does not work.
