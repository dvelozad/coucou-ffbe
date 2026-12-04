# Work package "changes": report

Branch `wt/changes`, worktree `$HOME/coucou-wt/changes`. Nothing was
committed. As delivered, `kde/daemon/src/main.rs` is unchanged: the `changes`
module is not compiled and the daemon still reports contract `1.9` until Request
1 (three lines) is applied; it was built and tested with exactly that change,
then `main.rs` was restored from a copy. Everything else in `git status` is this
package's own files (plus the appended section in `CONTRACT.md`). No user
configuration, hook, panel or systemd unit was touched, and no editor was
started.

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/src/changes/mod.rs` | 126 | `Changes`: the session's folder from the registry, local vs remote dispatch, both methods, `start(conn)` |
| `kde/daemon/src/changes/git.rs` | 618 | the read-only git runner (5 s, byte cap, no shell, no pager), the unified-diff parser, the caps, untracked files, binary detection |
| `kde/daemon/src/changes/remote.rs` | 263 | the ssh command line (quoted script + quoted folder), the answer parser, the herdr target lookup |
| `kde/daemon/src/changes/editor.rs` | 103 | `code` / `xdg-open` / Remote-SSH command lines and the detached spawn |
| `kde/daemon/src/changes/iface.rs` | 112 | `org.coucou.Changes1`, the caller check on `OpenEditor`, the frozen-XML test |
| `kde/daemon/src/changes/tests.rs` | 349 | throwaway repositories, every status, the caps, the non-repository, the registry path, the command lines, the opt-in bus test |
| `kde/dbus/org.coucou.Changes1.xml` | 22 | the interface file |
| `kde/dbus/CONTRACT.md` | +70 | the appended section "Added in 2.0: changes", only |
| `kde/widget/org.coucou.panel/contents/code/changes.js` | 163 | the pure half: status letters and tones, counts, the flat rows for the ListView, folding |
| `kde/widget/org.coucou.panel/contents/ui/DiffView.qml` | 439 | the view: header, summary, one virtualized `ListView`, fold per file, Refresh and Open in editor |
| `kde/widget/tests/changes.test.mjs` | 146 | 9 Node tests for `changes.js` |

No dependency was added, `kde/core` is untouched, and there is no `unwrap()` or
`expect()` outside tests.

## Behaviour, and why it is this way

**The shape** is exactly the brief's: `{ "root", "branch", "files", "truncated" }`
with each file `{ path, status, added, removed, binary, hunks }` and each hunk
`{ header, lines: [{ sign, text }] }`. A rename is one file under its new path
with `status: "renamed"`; untracked files are `status: "untracked"` with their
first lines as `+`. A file has an extra `"truncated": true` only when its 300-line
cap cut it (additive; a reader may ignore it), and its `added`/`removed` still
count every changed line. `\ No newline at end of file` is a marker, not a line.

**Read-only, no shell.** Only `git rev-parse`, `git diff HEAD --no-color
--no-ext-diff` and `git ls-files --others --exclude-standard --full-name` are
run, always as an argument vector. `GIT_OPTIONAL_LOCKS=0` keeps a read from
taking the index lock, `--no-pager`/`GIT_PAGER=cat` prevent a pager, stderr is
closed (a chatty repository cannot block on a full pipe), and a command that has
not answered after 5 s is killed. Output is read in chunks and stopped at the
cap, and the child is killed before `wait`, so a 1 GB diff cannot be buffered.

**Caps.** 400 KB of raw diff in total (then `truncated: true`, cut at a line
boundary so no half line is parsed); 300 returned lines per file; 200 lines per
untracked file. The untracked files share the same 400 KB budget, so a diff that
already fills it lists no untracked content and says `truncated`.

**The repository, not the folder.** `root` is `rev-parse --show-toplevel` and
paths are relative to it; an untracked file is read at `root/path`, so a session
whose `cwd` is a subdirectory still lists the whole repository correctly. A
folder outside a repository (or an empty repository with no `HEAD`) answers
`{ "root": null, "branch": null, "files": [], "truncated": false }`; that is a
state, not an error. An unknown session is `NotFound`; a session without an
absolute working folder is `Invalid`.

**Remote.** The machine's ssh target is read from `herdr machine list --json`
(the same place the herdr link takes it), and the connection options are
`remote.rs`'s, including the same ControlMaster path. The remote command is a
fixed script plus the folder, both POSIX-quoted as separate words: the folder is
never concatenated into shell text, and no name in the repository is ever
interpreted by a shell. The script wraps `git diff` and `git ls-files` with two
marker lines and exits 91/92 for "no such folder"/"not a repository". A remote
untracked file is listed but its content is not fetched (that would be one more
command per file); this is stated in the contract section.

**OpenEditor** is caller-checked through the existing `caller::allowed`. Locally
it uses `code <folder>` when `code` is executable on `PATH`, else
`xdg-open <folder>`; on another machine `code --remote ssh-remote+<target>
<folder>`. The child is spawned with no shell and dropped, never waited on. A
caller that fails the check gets `Refused`; no editor (or one that cannot start)
gets `Unavailable` with a sentence. The folder is never logged.

**The widget.** `DiffView.qml` takes `daemon`, `sessionId` and `look`. It calls
`Changes1.Diff` through `daemon.call`, keeps `{path: true}` folding on the page,
and draws one `ListView` over flat rows (`file`, `hunk`, `line`, `note`), never
a `Repeater` of every line. Colours come only from `look` (`ok`, `bad`, `dim`,
`warn`, `link`, `codeBg`, `mono`, `monoSize`); the status letter is `M/A/D/R/?`,
`+N` is `ok`, `−M` is `bad`, binary files and cut files get a sentence. An older
daemon (`UnknownInterface`) shows "This Coucou does not show a session's changes
yet" and hides the buttons. `wantedHeight` is 44 grid units.

## How it was tested

All daemon builds and tests with the system compiler and a throwaway home, as
README rule 4 says (`CARGO_HOME`/`RUSTUP_HOME` given as fixed paths):

1. **This package alone, without the bus:** `build-daemon.sh test -p coucoud
   changes::` → **18 passed, 0 failed** (before the bus test was added).
2. **This package alone, on a private bus:** `COUCOUD_TEST_BUS=1
   dbus-run-session -- … build-daemon.sh test -p coucoud changes::` → **19
   passed, 0 failed**, including `the_bus_surface_answers_with_the_same_diff`
   (`Diff` answers on a real bus and the JSON matches the direct call).
3. **The whole suite with Request 1 applied:** `build-daemon.sh test -p
   coucoud` → **456 passed, 0 failed, 1 ignored** (the pre-existing live
   Claude-API test). The pre-existing suite is 438 (437 passed + that 1); this
   package adds 19. No warnings come from `changes/`.
4. **The delivered tree:** with `main.rs` restored, `build-daemon.sh build -p
   coucoud` is clean (only the pre-existing warnings elsewhere); `changes/` is
   not compiled until Request 1 lands.
5. **The widget's pure half:** `node --test
   kde/widget/tests/changes.test.mjs` → **9 passed, 0 failed**; `node --test
   kde/widget/tests/*.test.mjs` → **181 passed, 0 failed**.
6. **QML:** `qmllint -I /usr/lib64/qt6/qml` on `DiffView.qml` (and on every
   other `contents/ui/*.qml`) → no warnings.
7. **The view itself, offscreen:** a scratch PySide6 harness (kept out of the
   tree, in `/tmp`) loaded `DiffView.qml` in an offscreen window with a fake
   `daemon` and a synthetic diff. It called `Changes1.Diff` with the right
   session, rendered 3 file rows, folded `src/a.rs` open into one hunk and four
   lines, and kept `img/pic.png` as a binary row with `A`; no QML error.

What the tests cover:

| Area | Tests |
|---|---|
| Every status in one real repo | `a_repository_shows_modified_added_deleted_renamed_untracked_and_binary` (modified, deleted, `git mv` renamed, untracked, binary, empty untracked) |
| Caps | `a_file_keeps_three_hundred_lines_and_says_it_was_cut` (600 changed lines → 300 shown, counts kept), `a_diff_bigger_than_four_hundred_kilobytes_is_marked_truncated` (12 000-line rewrite), `an_untracked_file_shows_at_most_two_hundred_lines` |
| Non-repository | `a_folder_that_is_not_a_repository_answers_with_a_null_root` |
| Parser | `git::tests::a_modified_added_and_deleted_file_keep_their_lines`, `a_rename_takes_the_new_path_and_a_binary_file_has_no_lines`, `a_path_with_spaces_and_a_git_prefix_is_not_split_wrongly`, `a_trailing_byte_cap_cuts_at_a_line_boundary`, `quoted_paths_are_unquoted` |
| Registry path and errors | `the_registrys_folder_is_what_is_read` (unknown session, no folder), `iface::tests::an_unknown_session_is_not_found` |
| Remote command line (no ssh run) | `the_remote_command_quotes_the_folder_and_keeps_the_script_fixed` (quoting, `--`, fixed script, the folder never unquoted), `the_remote_answer_is_read_back_into_the_same_shape` (synthetic answer → root, branch, file, untracked) |
| Editor command lines (no editor run) | `editor::tests::a_local_session_prefers_code_then_the_desktop_handler`, `a_remote_session_opens_the_folder_on_its_own_machine` |
| Contract | `iface::tests::the_interface_matches_the_frozen_xml` (served methods == XML, both ways) |
| Bus | `the_bus_surface_answers_with_the_same_diff` (opt-in private bus) |
| Widget helpers | status letters/tones, counts, repository/none/no-changes, folding immutability, row order and line tones, binary note, cut notes, unique keys |

## What does not work / is not done

- **Nothing serves `Changes1` as delivered.** Request 1 is required; until then
  the widget's page would show the "not available" notice if it were hooked in.
- **The view is not on the session page.** `SessionDetail.qml` is not mine; the
  exact hookup diff is Request 2. Until it lands, `DiffView.qml` is loaded only
  by the offscreen probe.
- **Remote untracked files have no content.** They are listed with
  `status: "untracked"` and `added: 0`; fetching their first 200 lines would add
  one command per file. Local untracked files do show their lines.
- **Remote was never run against a machine.** The brief allows only a unit test
  of the command line, and that is all there is: no ssh was executed and no
  remote repository was read. The parser is tested on a synthetic answer.
- **No editor was started.** `OpenEditor`'s command lines and the spawn path are
  unit-tested without executing them; the caller check is the existing one and
  was not exercised with a real bus caller.
- **No click-through in the running popup.** The file-row tap and the two
  buttons were not clicked in a real session (the page is not hooked in). Their
  logic is the unit-tested `toggle` plus `daemon.call`; the offscreen probe
  exercised the load, the call and the fold nevertheless.
- **A detached HEAD** shows `branch: "HEAD"`; the brief asks for the branch, and
  the daemon does not invent a short sha for it.
- **Submodules and symlinked untracked entries** appear as binary (no content),
  because reading through a symlink could leave the repository.
- **`git diff` is against `HEAD`**, so changes already committed on the branch
  are not in the list; that is the brief's command.

## Requests (files I do not own)

1. **`kde/daemon/src/main.rs`** — compile the module, serve the interface and
   bump the contract. This is exactly the version the whole suite was built and
   tested against:

   ```diff
   --- a/kde/daemon/src/main.rs
   +++ b/kde/daemon/src/main.rs
   @@ -4,6 +4,7 @@
    
    mod approvals;
    mod caller;
   +mod changes;
    mod chat;
    mod codex;
    mod companion;
   @@ -23,7 +24,7 @@
    
    use std::sync::Arc;
    
   -pub const CONTRACT: &str = "1.9";
   +pub const CONTRACT: &str = "2.0";
    /// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
    pub const BUS_NAME: &str = "org.coucou.Daemon";
    pub const OBJECT_PATH: &str = "/org/coucou/Daemon";
   @@ -50,6 +51,7 @@
        chat::start(&conn).await?;
        storage::start(&conn).await?;
        usage::start(&conn).await?;
   +    changes::start(registry.clone(), &conn).await?;
        // After approvals (it listens to Approvals1), before the name is claimed.
        companion::start(registry.clone(), &conn).await?;
        lab::start(&conn).await?;
   ```

2. **`kde/widget/org.coucou.panel/contents/ui/SessionDetail.qml`** — the "Changes"
   toggle beside "Continue in terminal", and the page swap. It was applied to a
   scratch copy and `qmllint` reports no warning on the result:

   ```diff
   --- a/kde/widget/org.coucou.panel/contents/ui/SessionDetail.qml
   +++ b/kde/widget/org.coucou.panel/contents/ui/SessionDetail.qml
   @@ -45,6 +45,8 @@
        readonly property var agents: mine ? daemon.transcriptAgents : []
        // The task list starts open; the reader may fold it.
        property bool tasksOpen: true
   +    // The whole change set instead of the conversation.
   +    property bool changesOpen: false
        // How full the context is: the harness's own number, else its status line's.
        readonly property real contextPct: {
            if (session !== null && session.usage && session.usage.contextPct !== undefined && session.usage.contextPct !== null)
   @@ -81,6 +83,7 @@
        onSessionIdChanged: {
            detail.seenFor = "";
            detail.actionError = "";
   +        detail.changesOpen = false;
            talk.follow = true;
            if (sessionId !== "")
                refresh();
   @@ -154,8 +157,37 @@
                    Accessible.role: Accessible.Button
                    Accessible.name: i18n("Back")
                }
   +            // The whole change set, and the way out to the editor.
   +            FFWindow {
   +                visible: detail.session !== null
   +                anchors.right: goWindow.left
   +                anchors.rightMargin: Kirigami.Units.smallSpacing
   +                anchors.top: parent.top
   +                anchors.topMargin: Kirigami.Units.smallSpacing * 1.5
   +                width: changesLabel.implicitWidth + Kirigami.Units.gridUnit * 1.2
   +                height: Kirigami.Units.gridUnit * 1.6
   +                lit: detail.changesOpen || changesHover.hovered
   +                Text {
   +                    id: changesLabel
   +                    anchors.centerIn: parent
   +                    text: i18n("Changes")
   +                    color: "#ffffff"
   +                    style: Text.Outline
   +                    styleColor: "#0a1030"
   +                    font.family: Kirigami.Theme.defaultFont.family
   +                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
   +                    font.weight: Font.DemiBold
   +                }
   +                HoverHandler { id: changesHover; cursorShape: Qt.PointingHandCursor }
   +                TapHandler { onTapped: detail.changesOpen = !detail.changesOpen }
   +                Accessible.role: Accessible.Button
   +                Accessible.name: changesLabel.text
   +                Accessible.checkable: true
   +                Accessible.checked: detail.changesOpen
   +            }
                // More than a widget should hold: go on where the session lives.
                FFWindow {
   +                id: goWindow
                    visible: detail.session !== null && detail.session.pane !== undefined && detail.session.pane !== null
                    anchors.right: parent.right
                    anchors.top: parent.top
   @@ -395,7 +427,7 @@
                id: talk
                Layout.fillWidth: true
                Layout.fillHeight: true
   -            visible: detail.talking
   +            visible: detail.talking && !detail.changesOpen
                clip: true
                spacing: 0
                model: detail.items
   @@ -806,7 +838,7 @@
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
   -            visible: !detail.talking
   +            visible: !detail.talking && !detail.changesOpen
                radius: 6
                color: Qt.alpha(Kirigami.Theme.textColor, 0.05)
                border.width: 1
   @@ -848,6 +880,16 @@
                }
            }
    
   +        // ── The whole change set ────────────────────────────────────────────
   +        DiffView {
   +            Layout.fillWidth: true
   +            Layout.fillHeight: true
   +            visible: detail.changesOpen
   +            daemon: detail.daemon
   +            sessionId: detail.sessionId
   +            look: detail.look
   +        }
   +
            // ── What changed, and a reply ───────────────────────────────────────
            RowLayout {
                Layout.fillWidth: true
   ```

3. **`kde/dbus/CONTRACT.md`, header only** — I appended the "Added in 2.0:
   changes" section as the brief says, but the bullet at the top that lists the
   interfaces (up to `Voice1` added in 1.1) and the `ContractVersion` sentence
   belong to earlier parts of the file. The merge owner should add
   `org.coucou.Changes1` (added in 2.0) to that list, as the appended section
   itself says.

## Notes for the merge

- `CONTRACT.md` says "Added in 2.0" and Request 1 bumps `ContractVersion` to
  `2.0`, as the brief asked ("contract 2.0 additive"). The change itself is
  additive (a new interface, no existing method touched); another package
  merging before this one may want a different final number.
- `remote.rs` repeats the herdr binary lookup and the `machine list` parse from
  `herdr/cli.rs` because that module is private and this package does not own
  `herdr/mod.rs`. If a later package exposes `herdr::cli`, `herdr_target` can be
  deleted in favour of `Cli::machine_list`.
- `remote.rs` also repeats the ssh connection options of `remote.rs` in the
  crate root, on purpose: they must stay identical so both reads share one
  ControlMaster. A shared helper would be better once `remote.rs` is touched.
- The 400 KB budget is shared between the diff and the untracked contents; that
  is a deliberate reading of "400 KB of diff at most" and is written in the
  contract section.
- The bus test is opt-in (`COUCOUD_TEST_BUS=1` under `dbus-run-session`), like
  every other package's. The default suite never touches the session bus.
