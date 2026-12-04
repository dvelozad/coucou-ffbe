# Work package "desktop" — report

Branch `wt/desktop`, worktree `$HOME/coucou-wt/desktop`. Nothing was
committed; no git writes were made.

The tree as delivered contains only this package's paths:

| Path | State | What it is |
|---|---|---|
| `kde/ctl/Cargo.toml` | new | The crate `coucou-ctl`, two binaries |
| `kde/ctl/src/lib.rs` | new, 18 | The module tree |
| `kde/ctl/src/client.rs` | new, 214 | The D-Bus client (`Status`, `Snapshot`, `Rules`, `Transcript`, `Usage`, `Lab`, `Focus`, proposed `OfferFiles`) with 5 s timeouts and error sentences |
| `kde/ctl/src/format.rs` | new, 651 | Pure output formatting: status, sessions table/JSON, usage, lab, rules, transcript, drop count |
| `kde/ctl/src/matching.rs` | new, 373 | Pure KRunner matching and ranking |
| `kde/ctl/src/krunner.rs` | new, 116 | The `org.kde.krunner1` service |
| `kde/ctl/src/cli.rs` | new, 264 | `coucouctl` argument parsing, commands, exit codes |
| `kde/ctl/src/bin/coucouctl.rs` | new, 6 | The CLI binary |
| `kde/ctl/src/bin/coucou-krunner.rs` | new, 32 | The runner binary (claims the name, exits on Teardown/Ctrl-C) |
| `kde/ctl/tests/desktop.rs` | new, 218 | The private-bus test against the mock |
| `linux/kde/install-desktop.sh` | new, 68 | Install/uninstall for this user; **not run** |
| `linux/kde/krunner/org.kde.coucou.runner.desktop` | new | The KRunner plugin file |
| `linux/kde/krunner/org.kde.coucou.runner.service.in` | new | The D-Bus activation file (absolute `Exec` filled in at install) |
| `linux/kde/servicemenus/coucou-send.desktop.in` | new | The Dolphin "Send to Coucou" menu (absolute `Exec` filled in at install) |
| `kde/Cargo.toml` | one line | `members = [..., "ctl"]` |
| `kde/Cargo.lock` | expected | The new package's entry only (10 lines); the merge keeps this |

No dependency was added to the workspace: the crate uses `serde`,
`serde_json`, `tokio` and `zbus` at the versions the daemon already pins. No
`main.rs`, `dbus.rs`, XML, `docs/` or `windows/` file was touched.

## What was built

### `coucouctl`

```
coucouctl status          # version, contract, herdr, relay, presenters, hex
coucouctl sessions [--json]
coucouctl focus <session>
coucouctl usage
coucouctl lab
coucouctl rules
coucouctl transcript <session> [--limit N]
coucouctl drop <files…>
coucouctl help
```

- All calls are read-only except `focus` (Sessions1.Focus), and none is
  caller-checked; if a daemon refuses one anyway, the CLI prints "The daemon
  refused: this program is not one of Coucou's UI windows." and exits 1. It
  never works around the check.
- Every D-Bus call has a 5 s timeout, so a wedged daemon cannot hang the
  terminal; a missing daemon says so ("Coucou is not running …").
- `sessions` is a table with ID, machine, state, harness, project and title,
  waiting sessions first (blocked, error, working, done, idle, gone), titles
  reduced to one line and 60 characters. `--json` prints the Session array
  pretty-printed.
- `status` is four lines; missing fields read `?` rather than a crash.
- `usage` prints each plan, its source, `stale`/`asOf`, and one line per window
  (`5h 41% resets …`); `lab` prints only the sections Mission Control served,
  with five items per section and "… and N more"; `rules` prints one rule per
  line (id, harness/tool, the quoted match, folder, creation time); `transcript`
  renders user/assistant/tool/plan/question/note items, the activity line and a
  one-line status, and says plainly when the daemon has no transcript.
- `drop` prints how many files it was given, calls the proposed
  `Daemon1.OfferFiles`, and — because no daemon serves it yet — prints the
  daemon's answer and "Nothing was sent.", exit 2 for an unknown method. The
  call is already written, so the day the method lands the CLI needs no change.
- Exit codes: 0 success, 1 daemon/bus failure, 2 usage error or a method this
  daemon does not have.
- Parsing is pure and unit-tested: unknown flags, a missing session id, a
  `--limit` outside 1–400, `focus` with two ids, `drop` with no files are all
  refused before any bus call.

### `coucou-krunner`

`org.kde.krunner1` at `/coucou`, bus name `org.kde.coucou.runner`, started on
demand by KRunner through the installed service file.

- `Match(query)` reads `Sessions1.Snapshot` and ranks sessions (pure
  `matching::rank`):
  - `coucou` alone lists the sessions waiting for the user first, then the
    others by last activity;
  - `coucou <text>` searches `<text>` with waiting sessions still ahead;
  - any other query searches title, project, harness and harness label,
    case-insensitively: exact field > prefix > word prefix > substring >
    all-words-somewhere;
  - at most 8 results, each `Open <title> (<harness>, <machine>)`, one line,
    control characters flattened;
  - the match id is the session id, handed back unchanged to `Run`.
- `Run(id, action)` calls `Sessions1.Focus`; the id is used only as the daemon
  gave it, an empty id is ignored, and failures are logged as one sentence with
  no id, title or path.
- `Actions()` is empty, `Config()` is `{}`, `SetActivationToken` is ignored (no
  window is opened), `Teardown` lets the binary exit; the next query
  re-activates it.
- It never answers a permission request, never sends keys and never types into
  a session.

### Desktop files and installer

- The runner `.desktop` (validated with `desktop-file-validate`) matches the
  system's own D-Bus runners: `X-Plasma-API=DBus`,
  `X-Plasma-DBusRunner-Service=org.kde.coucou.runner`,
  `X-Plasma-DBusRunner-Path=/coucou`, minimum 2 letters.
- The D-Bus service file and the Dolphin service menu are templates with
  `@BIN@`; `install-desktop.sh` substitutes the absolute path at install time
  (a user D-Bus service cannot rely on `PATH`).
- The menu is `MimeType=all/allfiles;` — the KDE pseudo-MIME for "every file" —
  with one action, `Exec=<coucouctl> drop %F`, and no confirmation of its own:
  the Drop page still asks where the files go.
- `install-desktop.sh` builds `-p coucou-ctl` with `linux/kde/build-daemon.sh`,
  then copies to `~/.local/bin`, `~/.local/share/krunner/dbusplugins/`,
  `~/.local/share/dbus-1/services/` and `~/.local/share/kio/servicemenus/`,
  and runs `kbuildsycoca6` (failure ignored). `--uninstall` removes exactly the
  five files. **It was not run**: installing into the user's home is the
  coordinator's step.

## How it was tested

README rule 4 throughout (system compiler, throwaway home, fixed
`CARGO_HOME`/`RUSTUP_HOME`):

```sh
# the crate, unit tests
… linux/kde/build-daemon.sh test -p coucou-ctl

# the whole workspace (the daemon's 437 tests plus this crate)
… linux/kde/build-daemon.sh test

# the one bus test, on a private bus against the mock daemon
… COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p coucou-ctl

# the install script's build step (release binaries)
… linux/kde/build-daemon.sh build --release -p coucou-ctl
```

| What | Result |
|---|---|
| `coucou-ctl` unit tests | **20 passed, 0 failed** |
| `coucou-ctl` private-bus integration test | **1 passed** (`the_command_line_and_the_runner_work_against_the_mock`) |
| Whole workspace | daemon **437 passed, 0 failed, 1 ignored** (its pre-existing ignored test); `coucou-ctl` **20 + 1** as above |
| Release build | `coucouctl` and `coucou-krunner` built |
| `desktop-file-validate` | clean on the runner `.desktop`; the service menu shows only the same warnings every KDE service menu shows (`Type=Service` with `MimeType`/`Actions`, and `all/allfiles` not being a registered media type) — `/usr/share/kio/servicemenus/installfont.desktop` shows exactly the same two warnings |
| `sh -n install-desktop.sh` | clean; the script was not executed |

The integration test (gated, so the default suite never meets the user's bus)
does this on a private bus, against `kde/mock/coucoud-mock.py`:

1. with no daemon: `coucouctl status` exits 1 and says Coucou is not running;
   the runner's `Match("coucou")` is empty;
2. starts the mock; `status`, `sessions`, `sessions --json`, `focus`, `rules`
   and `transcript --limit 5` all succeed and print the expected shapes;
3. `usage` against the mock says no plan usage is known (the mock answers its
   generic `Snapshot` for any interface that declares one — see the note
   below);
4. `drop a b` prints `2 files selected.` and fails naming `OfferFiles`, with
   "Nothing was sent.";
5. `Match("coucou")` offers the fixture's blocked session first; `Match("Codex")`
   returns Codex sessions with the harness in the text;
6. `Run(firstId, "")` makes the mock log a `focus` event; `Actions`, `Config`,
   `SetActivationToken` and `Teardown` answer as KRunner expects.

Unit tests cover the formatters (status defaults, table order and truncation,
usage windows and stale, lab sections and absence, rules, transcript kinds and
status, drop count, line flattening), the matcher (empty/one-letter queries,
`coucou` order, project/harness/title search, exact/prefix/substring ranking,
`coucou <text>`, the 8 cap, one-line text, snapshot parsing with machine
labels), the CLI parser (every command, every refusal) and the error sentences
(`Failure::sentence`).

## What does not work / is not done

- **`coucouctl drop` cannot send anything yet.** `Daemon1.OfferFiles` does not
  exist; request 1 is its exact specification and diff. The CLI prints the
  count, calls it, and reports the daemon's refusal with "Nothing was sent."
  (exit 2 when the method is missing). Nothing is copied, uploaded or written.
- **The widget's Drop page does not listen for the proposed signal.** Even once
  request 1 lands, the page needs a `FilesOffered` handler (kde/widget, not this
  package). The contract proposal is written so that page only has to show the
  files it is handed.
- **The mock daemon has no `OfferFiles`**, and it answers any interface's
  `Snapshot` with the sessions snapshot, so `coucouctl usage`/`lab` against the
  mock print "No plan usage is known"/the session snapshot rather than the real
  interfaces. A note for the mock owner; the CLI's own missing-interface
  sentence is unit-tested.
- **No KRunner actions** (e.g. "Allow", "Deny", "Reply"): deliberate, the brief
  asks for one action and this runner never answers approvals. `Actions()` is
  empty.
- **No CLI write commands** beyond `focus`: no reply, keys, launch, install or
  settings. That is the brief's "read-only plus focus"; a user who wants those
  uses the widget.
- **The runner's `Match` reads the whole snapshot on every query** (a few KB,
  a mutex read and JSON build in the daemon, ms). A daemon on a far machine is
  not involved; this is the local daemon.
- **The installer assumes a normal `$HOME`** (no spaces) because D-Bus service
  `Exec` lines and the service menu need an absolute path. It also does not
  create `~/.local/bin` on its own — `install -D` does.
- **The servicemenu is offered for every file type** (`all/allfiles`), which is
  what "Send to Coucou" should do; a directory gets the menu too via
  `inode/directory` only if a later change adds it (this one does not).
- **Nothing was installed** and no service was started: `install-desktop.sh` is
  the coordinator's step, as the brief says.

## Requests for files I do not own

### 1. `kde/dbus/org.coucou.Daemon1.xml` and `kde/daemon/src/dbus.rs` — `OfferFiles`

**Specification.** `Daemon1.OfferFiles(paths as) -> s` hands a set of local file
paths to Coucou's Drop page. It is **not caller-checked** (the CLI is not one of
the UI binaries, and the method starts no transfer; the Drop page still asks
where the files go), it keeps only regular files and directories that exist,
absolute, at most 64 per call and 4096 characters per path, and it never reads,
copies, moves or uploads anything. The reply is:

```json
{ "id": "drop-1796400000123",
  "files": [ { "path": "/home/…/a.pdf", "name": "a.pdf", "size": 48213 } ] }
```

or `{ "id": "", "files": [] }` when no path was usable. The daemon then emits
`FilesOffered(json)` with the same object and keeps it as the last offer, so a
Drop page opened after the signal can ask `OfferedFiles() -> s` and show it.
Paths are the user's own and are not logged.

```diff
--- a/kde/dbus/org.coucou.Daemon1.xml
+++ b/kde/dbus/org.coucou.Daemon1.xml
@@
     <method name="Companion">
       <arg name="json" type="s" direction="out"/>
     </method>
+    <!-- Added in 1.9 (proposed). Hold these local files for the widget's Drop
+         page: JSON {id, files:[{path,name,size}]}, or {id:"",files:[]} when
+         none is usable. Not caller-checked: nothing is copied, moved or
+         uploaded; the page still asks where. -->
+    <method name="OfferFiles">
+      <arg name="paths" type="as" direction="in"/>
+      <arg name="json" type="s" direction="out"/>
+    </method>
+    <!-- The last OfferFiles reply, for a page opened after the signal. -->
+    <method name="OfferedFiles">
+      <arg name="json" type="s" direction="out"/>
+    </method>
+    <signal name="FilesOffered">
+      <arg name="json" type="s"/>
+    </signal>
     <signal name="Reaction">
       <!-- greet | happy | alert | gulp | sleep | wake | dizzy | love | annoyed -->
       <arg name="mood" type="s"/>
     </signal>
```

`kde/daemon/src/dbus.rs` (the exact additions; `Path` and `Mutex` are the only
new imports, both in std):

```diff
-use std::time::SystemTime;
+use std::path::Path;
+use std::sync::Mutex;
+use std::time::{SystemTime, UNIX_EPOCH};
@@
 use crate::companion::{self, settings::SettingsError};
+
+/// At most this many paths in one OfferFiles call.
+const MAX_OFFERED: usize = 64;
+/// The last offer, for a Drop page that was not open when it was announced.
+static OFFERED: Mutex<Option<Value>> = Mutex::new(None);
+
+/// Only real, absolute paths, with the name and size the page shows. Never the
+/// file's contents; nothing is read.
+fn offer(paths: &[String]) -> Value {
+    let files: Vec<Value> = paths
+        .iter()
+        .take(MAX_OFFERED)
+        .filter_map(|path| {
+            let path = path.trim();
+            if path.is_empty() || path.len() > 4096 || !Path::new(path).is_absolute() {
+                return None;
+            }
+            let meta = std::fs::metadata(path).ok()?;
+            if !meta.is_file() && !meta.is_dir() {
+                return None;
+            }
+            Some(json!({
+                "path": path,
+                "name": Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path),
+                "size": meta.len(),
+            }))
+        })
+        .collect();
+    if files.is_empty() {
+        json!({ "id": "", "files": [] })
+    } else {
+        let id = format!(
+            "drop-{}",
+            SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0)
+        );
+        json!({ "id": id, "files": files })
+    }
+}
@@ impl Daemon1 {
+    /// See CONTRACT.md, OfferFiles: hold local files for the Drop page.
+    #[zbus(name = "OfferFiles")]
+    async fn offer_files(
+        &self,
+        paths: Vec<String>,
+        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
+    ) -> String {
+        let offer = offer(&paths);
+        *OFFERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(offer.clone());
+        if offer["id"].as_str().is_some_and(|id| !id.is_empty()) {
+            if let Err(err) = Daemon1::files_offered(&emitter, &offer.to_string()).await {
+                eprintln!("daemon: FilesOffered not emitted: {err}");
+            }
+        }
+        offer.to_string()
+    }
+
+    /// The last offer, or an empty one.
+    #[zbus(name = "OfferedFiles")]
+    async fn offered_files(&self) -> String {
+        OFFERED
+            .lock()
+            .unwrap_or_else(|poisoned| poisoned.into_inner())
+            .clone()
+            .unwrap_or_else(|| json!({ "id": "", "files": [] }))
+            .to_string()
+    }
@@
     #[zbus(signal, name = "Reaction")]
     async fn reaction(emitter: &SignalEmitter<'_>, mood: &str) -> zbus::Result<()>;
+
+    #[zbus(signal, name = "FilesOffered")]
+    async fn files_offered(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
 }
```

And one test beside the frozen-XML test:

```rust
#[test]
fn an_offer_keeps_only_real_absolute_paths() {
    assert_eq!(offer(&["relative".into(), "/does/not/exist".into()]), json!({ "id": "", "files": [] }));
    let dir = std::env::temp_dir();
    let value = offer(&[dir.to_string_lossy().to_string(), "relative".into()]);
    assert_eq!(value["files"].as_array().map(Vec::len), Some(1));
    assert_eq!(value["files"][0]["path"], dir.to_string_lossy().as_ref());
}
```

`coucouctl drop` already calls this method and would start working unchanged
(its success path prints the offer id and "Nothing is copied or uploaded until a
destination is chosen"). The widget page would need a `FilesOffered` handler and
an `OfferedFiles()` call on open — a kde/widget change, outside this package.

### 2. `kde/mock/coucoud-mock.py` — not a request, a note

The mock's dispatch falls back to `h_Snapshot` for any interface whose XML
declares `Snapshot`, so `Usage1.Snapshot`/`Lab1.Snapshot` answer the sessions
snapshot; and it would answer a future `OfferFiles` with its own `Invalid`
"unknown method" error unless a handler is added. No change is needed for this
package's tests (they assert the CLI's behaviour against whatever the daemon
answers), but a UI developer will see the fallback.

### 3. `kde/Cargo.lock` — expected

Adding the workspace member adds the `coucou-ctl` package entry (10 lines). The
merge should keep it; it is generated, not hand-edited.

### 4. No `main.rs` change

Unlike the daemon-side packages, nothing here is wired into `coucoud`: both are
standalone binaries that talk D-Bus. `linux/kde/install-desktop.sh` places them
in `~/.local/bin`, and it was not run.
