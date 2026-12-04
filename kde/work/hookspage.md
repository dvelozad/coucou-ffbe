# Work package: hookspage (a settings page for agent hooks)

Rules: `kde/work/README.md` (read it first; it binds you). You work in the
main checkout, only in the files listed under "You own". English only.

## Goal

A page in the Plasma widget's settings (`kde/widget/org.coucou.panel/contents/
ui/config/`) where the user sees, per harness, whether Coucou's hooks are
installed, and can install or remove them after reading the exact diff. Today
this is only the command line (`coucoud hooks preview|install|remove`).

The daemon side exists: `kde/dbus/org.coucou.Harnesses1.xml` (`List`,
`PreviewInstall`, `ApplyInstall`, `PreviewRemove`, `ApplyRemove`), shapes
`Harness` and `HookPlan` in `kde/dbus/CONTRACT.md`. Read
`kde/daemon/src/harnesses/iface.rs` for the exact arguments and errors.

Build:

- `contents/ui/config/ConfigHooks.qml`: a `KCM.SimpleKCM` like
  `ConfigAppearance.qml` (same imports and style). One row per harness: label,
  whether its command is installed, hooks state (installed / missing /
  outdated / unsupported), what approvals it supports, and other tools found
  in the same hook slots (`otherHooks`). Buttons: "Install…" / "Reinstall…" /
  "Remove…". Each opens a sheet that shows the plan: every file, its backup
  path, and the unified diff in a monospace, scrollable, read-only box with
  added lines green and removed lines red, plus what is kept (`keeps`). Only
  an explicit click on "Write these changes" calls Apply with the plan's
  fingerprint; a `Stale` error reloads the preview and says so. After Apply,
  reload the list. Errors are shown in words, never swallowed.
- D-Bus calls: the config page cannot reach `Daemon.qml` of the widget, so
  make the calls yourself the way `contents/ui/Daemon.qml` `call()` does
  (`org.kde.plasma.workspace.dbus`). Keep that in a small
  `contents/ui/config/HooksBus.qml`.
- `contents/code/hooks.js` (`.pragma library`): pure helpers (state label and
  tone, splitting a unified diff into `{sign, text}` lines, whether a button
  is offered for a state) with `kde/widget/tests/hooks.test.mjs` in the style
  of `kde/widget/tests/home.test.mjs`.

Nothing may write a hook without the click described above. Do not install or
remove any hook for real while testing: use the mock
(`kde/mock/coucoud-mock.py` on a private bus, see `kde/widget/tests/
scenarios.sh` and `page-probe.py`).

## You own

`contents/ui/config/ConfigHooks.qml`, `contents/ui/config/HooksBus.qml`,
`contents/code/hooks.js`, `kde/widget/tests/hooks.test.mjs`. The line that
adds the page to `contents/config/config.qml` is not yours: give it in your
report. Lint with `/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml <file>`
(no warnings) and run `node --test kde/widget/tests/*.test.mjs`.

## Report

`kde/work/hookspage.REPORT.md`, as README rule 9 says.
