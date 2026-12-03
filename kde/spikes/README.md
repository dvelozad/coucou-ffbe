# Phase 0 spikes

Small experiments that test the risky assumptions of `docs/kde/DESIGN.md`
before anything is built on them. Each spike has a `BRIEF.md` (the task) and
ends with a `REPORT.md` (what was found). Spike code is throwaway: clarity and
evidence matter, polish does not.

## Rules for every spike (read before doing anything)

1. **Stay in your folder.** Create and edit files only inside your own
   `kde/spikes/<n>-<name>/` directory. Everything else in this repository is
   read-only for you: `windows/`, `linux/`, `docs/`, other spikes.
2. **No git writes.** Do not run `git commit`, `push`, `checkout`, `stash`,
   `reset`, `add` or `worktree`. The coordinator reviews and commits.
3. **Do not touch the user's setup.** No edits under `~/.config`, `~/.claude*`,
   `~/.codex`, `~/.gemini`, `~/.local/bin`; no `sudo`; no package installs
   outside your folder (`cargo` fetching crates is fine); no systemd changes;
   never restart `plasmashell`; never change the desktop panel.
4. **herdr is read-only** unless your brief says otherwise: never `send-keys`,
   `send-text`, `run`, `prompt`, `start`, `split`, `close`, `rename`, `move`,
   `focus`, and never `herdr server ...`. Other panes belong to the user.
5. **Build with the system compiler.** A Conda toolchain is first on `PATH` on
   this machine and links binaries against Conda's libraries. Before any
   `cargo` or `cmake` command run:
   ```sh
   export PATH="/usr/local/bin:/usr/bin:/bin:$HOME/.cargo/bin"
   export CC=/usr/bin/cc CXX=/usr/bin/c++ PKG_CONFIG=/usr/bin/pkg-config
   export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc
   unset LD_LIBRARY_PATH LIBRARY_PATH CPATH LDFLAGS CFLAGS CXXFLAGS
   ```
   Use `/usr/bin/python3` for Python, not the one on `PATH`.
6. **Privacy.** Pane titles, working directories, mail, and anything on screen
   are the user's. Do not copy them into reports or logs: record ids, event
   types and counts, and replace titles and paths with `<redacted>`. Do not
   take screenshots.
7. **No network retries in loops.** If something remote fails, try once more at
   most, then record the failure.
8. **Report honestly.** `REPORT.md` must separate what you ran and saw (with
   the command and the relevant output) from what you infer. State clearly
   whether the pass condition in the brief was met, not met, or not
   determined. A clear negative result is a good result.
9. **Stop and write down** anything that would need breaking a rule above; do
   not work around it.

When done: write `REPORT.md`, leave your code in the folder, and stop.
