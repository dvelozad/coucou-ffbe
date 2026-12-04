# Work package: desktop (KRunner, Dolphin actions, a command line)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

Make Coucou reachable from the rest of the Plasma desktop (docs/kde/DESIGN.md
names these as later phases; read its sections on KRunner and Dolphin if
present). Three small programs, none of which decides anything for the user:

1. **`coucouctl`**, a command line in the daemon's workspace (`kde/ctl/`, a
   new crate, binary `coucouctl`): `status`, `sessions [--json]`, `focus
   <session>`, `usage`, `lab`, `rules`, `transcript <session> [--limit N]`.
   Read-only calls plus `focus`. It talks D-Bus to `org.coucou.Daemon` (zbus,
   already in the workspace). Calls the daemon refuses for a non-UI caller
   (CONTRACT.md "Caller check") are reported as such in words; do not try to
   get around the check.
2. **A KRunner runner over D-Bus** (`linux/kde/krunner/`): the standard
   `org.kde.krunner1` D-Bus runner (a `.desktop` file with
   `X-Plasma-API=DBus`, and a small service). Write the service in Rust inside
   `kde/ctl/` as a second binary `coucou-krunner`: typing a session's title,
   project or harness offers "Open <title> (<harness>, <machine>)" and running
   it calls `Sessions1.Focus`; "coucou" alone lists the sessions waiting for
   the user first. It never answers a permission request.
3. **Dolphin service menu** (`linux/kde/servicemenus/coucou-send.desktop`):
   "Send to Coucou" on files, which runs `coucouctl drop <files…>`; implement
   `drop` as: print how many files, then ask the daemon to hold them for the
   widget's Drop page. That needs a daemon method that does not exist
   (`Daemon1.OfferFiles(paths as)` emitting a signal the widget would listen
   to): do not add it (not your files); write its exact specification and the
   diff for `kde/dbus/org.coucou.Daemon1.xml` and `dbus.rs` in your report,
   and make `coucouctl drop` fail with a clear message until it exists.
4. An install script `linux/kde/install-desktop.sh` that copies the two
   binaries to `~/.local/bin`, the runner's `.desktop` to
   `~/.local/share/krunner/dbusplugins/`, the D-Bus service file for the
   runner, and the service menu to `~/.local/share/kio/servicemenus/`, and an
   uninstall. **Do not run it**: installing into the user's home is the
   coordinator's step.

Tests: unit tests for matching and ranking sessions for the runner (pure
functions), for `coucouctl`'s output formatting, and a private-bus test of the
runner's `Match`/`Run` against the mock (`kde/mock/coucoud-mock.py`).

## You own

`kde/ctl/**`, the workspace member line in `kde/Cargo.toml` (that one line),
`linux/kde/krunner/**`, `linux/kde/servicemenus/**`,
`linux/kde/install-desktop.sh`.

## Report

`kde/work/desktop.REPORT.md`, as README rule 9 says.
