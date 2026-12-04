# Work package: hookspage — report

Status: **done**, with the limits listed at the end. Nothing was installed,
removed or written outside the four owned files and this report; no hook was
touched for real, and the mock ran only on private buses.

## What was built

| File | What it is |
|---|---|
| `kde/widget/org.coucou.panel/contents/code/hooks.js` | Pure helpers: state label and tone, which buttons a state offers, approval/command/other-hooks labels, D-Bus failures in words, `splitDiff` (a unified diff as `{sign, text}` rows), and `diffHtml` (those rows as escaped, coloured rich text). `.pragma library`. |
| `kde/widget/org.coucou.panel/contents/ui/config/HooksBus.qml` | The page's own D-Bus client. A `DBusServiceWatcher` on `org.coucou.Daemon`, `Harnesses1.List`, `PreviewInstall`, `PreviewRemove`, and `ApplyInstall`/`ApplyRemove`. It uses `org.kde.plasma.workspace.dbus` the way `Daemon.qml` `call()` does (same `dbusMessage`, `asyncCall`, value/error unwrapping). JSON is parsed inside `try`/`catch`; a malformed reply becomes an `Invalid` error for the page, never a throw. It logs JSON lifecycle notes only (harness id, install flag, file count, error name), never a path, diff or diff text. |
| `kde/widget/org.coucou.panel/contents/ui/config/ConfigHooks.qml` | A `KCM.SimpleKCM` in the style of `ConfigAppearance.qml` (same imports, `Kirigami.FormLayout`, `Ui.Notice`). One section per harness: label, command found/not found, hooks state in words and theme colour, what approvals it supports, the other tools in the same slots, its config dir, and a daemon `error` when it has one. Buttons per state: `Install…`, `Reinstall…`, `Remove…`. Each opens a modal preview of the plan: every file, its backup path (or "a new file"), the hook command, the exact diff in a monospace, read-only, scrollable box (added lines green, removed red, context normal, headers dim), and `keeps`. The only write path is the explicit **Write these changes** click, which sends the plan's fingerprint. `Stale` reloads the preview in place and shows the sentence from `hooks.js`; every other failure is shown in words in the notice or the sheet. A successful write closes the sheet, says what was done and reloads `List`. |
| `kde/widget/tests/hooks.test.mjs` | `node --test` for `hooks.js`. |
| `kde/work/hookspage.REPORT.md` | This file. |

Decisions worth knowing:

- `Remove…` is offered only for `installed`; an `outdated` install is brought
  up to date with `Reinstall…` first (which is also what writes), and an
  `unsupported` file gets no button — its daemon `error` is shown instead.
- The preview is a `Controls.Dialog` (modal, centred on `Overlay.overlay`)
  rather than a `Kirigami.OverlaySheet`: a KCM page lives in a configuration
  window that is not a `Kirigami.ApplicationWindow`, and `OverlaySheet` depends
  on one. It behaves as a sheet (modal, one decision) and works in any host.
- The diff is a read-only rich-text `TextArea`: selectable and scrollable, and
  every line is built by `diffHtml`, which escapes the file's own text before
  adding colour, so a diff can never inject markup. Both the daemon's own diff
  format (`"+ "`, `"- "`, `"  "`, `"  …"`) and a standard unified diff
  (`---`/`+++`, `@@`, one-character markers) are read.
- The page reloads `List` after every successful write, as the brief asks. It
  does not subscribe to `Harnesses1.Changed`; see "Not done".

## How it was tested

All commands were run in the main checkout. No Rust changed, so no daemon
build was needed.

```
$ node --test kde/widget/tests/hooks.test.mjs
# tests 11   # pass 11   # fail 0

$ node --test kde/widget/tests/*.test.mjs
# tests 132  # pass 132  # fail 0

$ /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
    kde/widget/org.coucou.panel/contents/ui/config/ConfigHooks.qml
$ /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
    kde/widget/org.coucou.panel/contents/ui/config/HooksBus.qml
both exit 0, no warnings
```

The page was then driven end to end against `kde/mock/coucoud-mock.py` on a
private bus. The widget's own `page-probe.py` cannot open a config page (it
patches `main.qml`), so a scratch host was kept outside the tree, in
`/tmp/opencode/hookspage`: a copy of the package (the repository package was
never modified), one added `i18n` shim in the copy only (Plasma injects `i18n`;
a plain `qml-qt6` host does not), and a small `ApplicationWindow` that calls the
page's own functions. The probe starts the mock, runs `qml-qt6` and fails on
QML errors, on a missing write, on a write without a preview, or on a swallowed
error.

Full flow probe (`probe.py`), result `ok: true`, no QML errors:

- `Harnesses1.List` delivered 7 harnesses with the fixture's states
  (`installed`/`missing`/`outdated`/`unsupported`).
- Preview + **Write** installed `fcc-claude`'s hooks; the sheet closed, the
  notice said so, `List` was reloaded and the row became `installed`.
- Preview + **Write** then removed them; the row became `missing`.
- A write with a deliberately altered fingerprint got
  `org.coucou.Error.Stale`; the sheet stayed open, said "The file changed since
  this preview was made…", and showed the freshly previewed plan (same
  fingerprint as before the tampering). The mock's `ApplyInstall` count is 2
  (the real write and the refused one).
- A `PreviewRemove` for a harness whose hooks are not installed was refused by
  the mock (`Invalid`); the page showed the daemon's sentence and opened no
  sheet.
- Observed call order:
  `List, PreviewInstall, ApplyInstall, List, PreviewRemove, ApplyRemove, List,
  PreviewInstall, ApplyInstall, PreviewInstall, PreviewRemove` — Apply only
  ever follows a preview in this script, and only right after the explicit
  write.

Preview-only probe (`preview.qml`), result `ok: true`: opening the sheet for
`codex` (outdated) read the plan (1 file, 12 diff lines, `keeps: "Orca (status
only)"`, title "Reinstall Coucou's hooks in Codex") and, after five seconds on
screen, the mock had seen `List, PreviewInstall` and **no** `ApplyInstall` /
`ApplyRemove`. This is the check that nothing writes without the click.

The only lines in either QML log that are not our notes are
`QObject::installEventFilter(): Cannot filter events…` and two
`kf.iconthemes: Icon theme … not found` messages, all from the private test
environment; there is no QML error, warning about one of our files, or binding
loop.

## Not done / what does not work

- **Not opened inside the real Plasma widget configuration dialog.** It was
  verified in a plain `qml-qt6` window hosting the copied KCM page, which
  exercises the same `KCM.SimpleKCM`, `Kirigami` layout, D-Bus calls, dialog and
  diff box. Geometry in the real config window, and how it looks by eye, were
  not checked (that is the same limit the widget README records for its own
  pages: no screenshots on this setup). The page is reachable only after the
  one-line `config.qml` change below.
- **The page does not listen for `Harnesses1.Changed`.** It reads the list when
  it opens and after its own writes. An install or removal made by another
  surface while this page is already open appears after the page is reopened
  (or after any action taken here). Adding it would mean reusing the shared
  `Watcher.qml` workaround (the signal has no arguments, so its `changed`
  handler would need an empty payload); I left that out because the brief only
  requires the reload after Apply and I did not want to add a second signal
  path to a page that is normally the only installer.
- **The caller check still applies.** In the widget's own settings dialog the
  bus caller is `plasmashell`, which the daemon allows, so `ApplyInstall` and
  `ApplyRemove` work there. If this page were also shown from `systemsettings`
  or another host, the daemon would answer `org.coucou.Error.Refused` and the
  page would show that sentence. That is the contract's intent (CONTRACT.md,
  "Caller check"); it is not a defect of the page, but it decides where the
  page may live.
- **The wizard's wording is not translated.** The strings go through the
  injected `i18n`, so they are extractable, but no `.po` entries were added
  (none exist for the widget yet and translations are not part of this
  package).
- **No KCM options.** The page has no `cfg_*` properties and does not need an
  entry in `contents/config/main.xml`: it changes no widget setting, it calls
  the daemon. Only `config.qml` needs the new category.

## Requests for files I do not own

1. Add the page to the widget's configuration. Exact diff for
   `kde/widget/org.coucou.panel/contents/config/config.qml` (sources are
   relative to `contents/ui/`, as the two existing lines show; the file's
   header comment "one category, the companion's settings" becomes stale and
   could be reworded in the same edit):

```diff
--- a/kde/widget/org.coucou.panel/contents/config/config.qml
+++ b/kde/widget/org.coucou.panel/contents/config/config.qml
@@ -13,6 +13,11 @@ ConfigModel {
         icon: "preferences-desktop-color"
         source: "config/ConfigAppearance.qml"
     }
+    ConfigCategory {
+        name: i18n("Agent hooks")
+        icon: "applications-development"
+        source: "config/ConfigHooks.qml"
+    }
 }
```

2. No change is requested to `kde/daemon/src/*`, `kde/dbus/*`, `windows/`,
   `linux/` or `docs/`. The contract and the daemon's `Harnesses1` were used as
   they are. (If the page is ever offered from a host other than
   `plasmashell`/the Coucou window, the allow-list in `kde/daemon/src/caller.rs`
   and the contract's "Caller check" paragraph would be the place to discuss
   it; that is a product decision, not something this package needs.)

3. Optional, not needed for the page to work: `kde/widget/README.md` still
   lists every file in the package. If the coordinator wants it current, the
   table would gain `contents/ui/config/ConfigHooks.qml` and `HooksBus.qml`
   (the Agent hooks page) and `contents/code/hooks.js`, and the tests line
   would gain `hooks.test.mjs`. I did not touch it because it is not mine.
