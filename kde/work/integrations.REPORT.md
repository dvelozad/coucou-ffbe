# Work package: integrations (GitHub and the phone) — report

Status: **built and tested; not yet reachable from the widget, and the contract
major needs one UI line** (both are merge requests below, not defects in this
package). Everything in this report is work in this worktree only; no commit was
made.

## What was built

| Path | What it is |
|---|---|
| `kde/daemon/src/integrations/mod.rs` | `Integrations`: the cached snapshot, the attention-driven poll gate, `OpenUrl`, `Ping`, `start()` |
| `kde/daemon/src/integrations/gh.rs` | the four GitHub reads through `gh`, their parsing, caps and "not available" reasons |
| `kde/daemon/src/integrations/phone.rs` | the device list through `kdeconnect-cli`, and pairing / reachability / battery through KDE Connect's D-Bus (`Bus` trait, so tests need no phone) |
| `kde/daemon/src/integrations/cmd.rs` | one command runner: an explicit PATH, a hard timeout, `kill_on_drop`, a child HOME for the tests, and the detached `xdg-open` |
| `kde/daemon/src/integrations/text.rs` | control characters out, whitespace collapsed, string caps, the GitHub-URL rule, RFC 3339 |
| `kde/daemon/src/integrations/iface.rs` | `org.coucou.Integrations1`: `Snapshot`, `Changed`, caller-checked `OpenUrl` and `Ping` |
| `kde/daemon/src/integrations/tests.rs` | fake `gh` / `kdeconnect-cli` / `xdg-open` scripts, a fake KDE Connect bus, the caps, the gates, both signals, and one opt-in bus test |
| `kde/dbus/org.coucou.Integrations1.xml` | the frozen interface |
| `kde/dbus/CONTRACT.md` | appended section "Added in 2.0: integrations" |
| `contents/ui/IntegrationsPage.qml` | the page: GitHub (review requests, then your pull requests with a check dot), Phone (devices, battery, Ping) |
| `contents/ui/IntegrationsBus.qml` | the page's own D-Bus client (no change to `Daemon.qml`) |
| `contents/code/integrations.js` | the pure half: rows, caps, ages, check tones, review words, battery, device state, "interface missing" |
| `kde/widget/tests/integrations.test.mjs` | `node --test` for that half |
| `contents/ui/NavButton.qml` | one new mark, `"links"` (two chain links) |

`kde/daemon/src/main.rs` and `contents/ui/main.qml` are **not** edited: their
exact diffs are in *Requests* below.

## How it works

**Two sources, one snapshot.** `Snapshot()` returns the last answer and marks
that a UI is looking; a background loop (5 s tick, woken at once by a call) does
the reading. GitHub is read at most once every **5 minutes**, and only while a
`Snapshot` arrived within the last **10 minutes** — a closed page therefore
stops GitHub traffic by itself (tested). The phone is read at most once a
minute in the same window. Each `gh` / `kdeconnect-cli` command is capped at
**20 s**; the three GitHub list reads run concurrently.

**Nothing is invented.** Before the first round a section is *absent*. A tool
that is missing, not logged in or not answering makes its section
`available: false` with a short `why`; `login` is `""`, `notifications` is
`null`, both lists are `null`. A list that could not be read is also `null`,
while `[]` means "read, and there is none" — the page says different sentences
for the two. `notifications` counts unread notifications from one page of at
most 100 (documented in the contract).

**GitHub is untrusted text.** Every string has control characters and
whitespace runs removed and is capped (title 200, repo 100, author 80, stamp 40);
lists are capped at 30. A `url` survives only if it starts with
`https://github.com/` **and** has a path; the row stays with `url: ""` and is not
clickable. `checks` is `passing|failing|pending|none`, `reviewDecision` is
`approved|changes_requested|review_required|""`, rows are newest first.

**The phone.** Ids and names come from `kdeconnect-cli -l --id-name-only` (the
human list's status words are translated, so they are never parsed).
`paired`/`reachable`/`battery` come from `org.kde.kdeconnect`
(`/modules/kdeconnect/devices/<id>[/battery]`, properties `isPaired` (or
`isTrusted`), `isReachable`, `charge`), each with a 2 s cap. They are `null`
when that service does not answer — not `false`.

**The only write is `Ping`.** Caller-checked; the id must be a well-formed KDE
Connect id *and* one of the paired devices in the last snapshot, otherwise
`false`. It sends `kdeconnect-cli --ping --ping-msg …`. `OpenUrl` is
caller-checked too and refuses anything that is not a GitHub link with
`org.coucou.Error.Invalid`; it starts `xdg-open` detached, one argument, no
shell. `Changed(json)` carries the whole snapshot, at most once a minute, only
on a real change.

**The page.** Instantiates `IntegrationsBus` itself; reads on appear and once a
minute while visible; shows "Coucou is not running", "This Coucou does not have
integrations yet" (UnknownInterface/UnknownMethod), the section's `why`, or the
rows. A click on a row calls `OpenUrl`; Ping is a button on a paired device.
Every string is drawn with `Text.PlainText`.

## Tests and results

All Rust commands below were run with **request 1 applied temporarily** (without
it `main.rs` does not compile the module, so the package's tests would not run at
all); `main.rs` was then restored byte for byte (sha256 unchanged:
`4844c0a1…762e`).

Daemon, this package only:

```sh
linux/kde/build-daemon.sh test -p coucoud integrations
# 32 passed; 0 failed
```

The whole workspace, with the throwaway home from README rule 4 (`HOME`,
`XDG_*`, a private `XDG_RUNTIME_DIR`; `CARGO_HOME`/`RUSTUP_HOME` given as fixed
paths):

```sh
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
# Under zsh, $HOME inside the same prefix list expands after HOME="$T":
# give CARGO_HOME/RUSTUP_HOME as fixed paths (README rule 4).
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test
# 469 (daemon) + 20 (core) + 1 (ctl) passed; 0 failed
```

The opt-in bus test, which also reads a fake KDE Connect service's properties
over a real private bus (so the `isPaired` / `isReachable` / `charge` path is
exercised, not merely compiled):

```sh
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  dbus-run-session -- sh -c \
  'COUCOUD_TEST_BUS=1 linux/kde/build-daemon.sh test -p coucoud integrations -- --test-threads=1'
# the_bus_surface_answers_and_reads_kde_connect: ok
```

What the daemon tests cover, with fake scripts on a throwaway PATH and HOME:

- the contract's shape, field by field, for both sections;
- 40 rows → 30; a 4,000-character title → 200 characters; control characters
  gone; `javascript:` / `http://` / a bare `https://github.com/` URL dropped;
- a missing `gh` (or `kdeconnect-cli`): `available: false`, the right `why`, no
  numbers; not logged in: `gh is not logged in` and the login check is the only
  call; a failed list: `null` + `why`, the other lists still travel; a
  non-JSON answer: `null`, not `[]`;
- a hung `gh` cut at its limit (`exec sleep 5` with a 150 ms limit);
- the gate (pure) at 5 min / 10 min, and live: an idle desktop runs neither
  tool, a `Snapshot` wakes a round at once, and a page that stops asking stops
  the calls within the window;
- `Changed`: only on a change, at most once a minute;
- `OpenUrl`: the fake `xdg-open` receives exactly one GitHub URL and nothing
  else; a machine without `xdg-open` answers `false`;
- `Ping`: only a paired device from the last snapshot reaches the CLI, with
  `-d <id>`; unknown → `false`, `--shutdown` and `../../x` → `Invalid`, an
  unpaired device → `false` and no call;
- the interface matches the frozen XML exactly (served and only served members).

**The real binary, on a private bus** (with the `main.rs` diff from request 1
applied temporarily, fake tools on PATH, a throwaway HOME and
`COUCOUD_BUS_NAME=org.coucou.TestIntegrations`, so the user's daemon was never
touched):

```
first Snapshot:  ('{}',)
second Snapshot: ('{"github":{"available":true,…,"login":"octocat",
                  "reviewRequests":[…],"myPullRequests":[… "checks":"passing",
                  "reviewDecision":"approved" …],"notifications":2,"asOf":"…"},
                  "phone":{"available":true,…,"devices":[],"asOf":"…"}}',)
ContractVersion: (<'2.0'>,)
OpenUrl("http://example.com/x") from gdbus:
  Error: org.coucou.Error.Refused: caller is not a Coucou UI
```

so the package is wired through `start()` for real, the first call is empty and
the round it wakes fills the snapshot, and the caller check refuses a bus tool.

Widget:

```sh
node --test kde/widget/tests/*.test.mjs
# 181 passed; 0 failed (9 of them in integrations.test.mjs)

for f in kde/widget/org.coucou.panel/contents/ui/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f"; done
# clean for IntegrationsPage.qml, IntegrationsBus.qml and NavButton.qml
# (two pre-existing info-level "unused import" notes remain in files I did not touch)
```

**Live page probe (scratch copy, nothing installed for the user).** A copy of
the mock in `/tmp` was taught to answer `Integrations1.Snapshot` with a
synthetic snapshot and, 1.5 s later, to emit `Integrations1.Changed` with a
different one; a copy of the widget had the `main.qml` diff below applied, and
`plasmawindowed` ran on a private bus with a throwaway HOME. Result: no QML
error or binding loop; the page (started on `links`) first showed the snapshot
(`review 2, mine 3, devices 2, notifications 3, login "octocat", gh true,
first "owner/repo#12"`) and then the `Changed` payload
(`notifications 9, login "changed-login"`), so the undocumented
`dbusChanged` dispatch works on this instance too; a programmatic row click and
Ping reached the mock as `Integrations1.OpenUrl` (37-char URL) and
`Integrations1.Ping` (right device id), both `true`.

**Against the real tools (shape only, nothing printed):**

- `gh api user --jq .login` → exit 0, a login (not logged-out path);
- `gh search prs … --json repository,number,title,author,url,updatedAt` → the
  keys my parser reads are there: `repository.nameWithOwner`, `author.login`,
  `number` as an integer;
- the exact GraphQL query → `data.search.nodes[]` with `repository.nameWithOwner`,
  `reviewDecision` (string or null), `commits.nodes[0].commit.statusCheckRollup.state`;
- `gh api "notifications?per_page=100"` → a JSON array;
- `kdeconnect-cli -l --id-name-only` → exit 0, `0 devices found` on this machine.

Those calls were read-only and I printed key names, never values.

**A known test-harness mistake, disclosed.** An early version of the
`xdg-open` test did not set `HOME` for the detached child, so the fake viewer
wrote one line to `~/calls.log`. The file was removed at once, and
`cmd::spawn_detached` now sets the child's HOME exactly as `cmd::Programs::run`
does; the test asserts the fake writes only into its own directory. Separately,
one page probe was started *before* I wrapped it in `dbus-run-session`; the mock
tried to own `org.coucou.Daemon` on the user's session bus, the real daemon
already owned it, and the mock's log shows `name_lost` — it claimed nothing and
did not touch any pane or file. Every probe after that ran under
`dbus-run-session`.

## What is not done, and what does not work

- **The page is not reachable in the shipped widget** until the `main.qml` diff
  below is applied (server-side only: the page and its bus file are complete).
- **A daemon reporting contract 2.0 is refused by the current widget**
  (`logic.acceptsContract` accepts 1 only). The one-line request is below; until
  it is applied, either the daemon keeps 1.9/1.10 or the whole widget refuses.
- **No phone is paired on this machine**, so the live `kdeconnect-cli` → D-Bus
  path was only exercised against a fake service on a private bus. The
  `--id-name-only` separator was not observed with a real device: the parser
  accepts `id name`, `id: name` and `id:name`, and ignores the count line.
- **GitHub data was synthetic.** This account currently has no review requests
  and no open pull requests, so the page was seen with synthetic rows, and the
  real reads were checked for shape only.
- **No browser was opened for real**: `OpenUrl` was tested with a fake
  `xdg-open`; calling it live would have opened the user's browser.
- `notifications` counts at most 100 (one page); the contract says so.
- The battery is a percentage only (no charging flag, no per-device battery age).
- No `coucouctl` subcommand and no settings page: not asked for.
- The mock (`kde/mock`) does not serve `Integrations1`; a page probe against it
  therefore shows "not available" unless the handler below is added. Not
  required for the page to work against the real daemon.
- `kde/widget/README.md`'s package table does not list the three new files
  (it is not mine to edit): `IntegrationsPage.qml`, `IntegrationsBus.qml`,
  `contents/code/integrations.js` (+ `tests/integrations.test.mjs`).

## Requests (files I do not own)

### 1. REQUIRED: `kde/daemon/src/main.rs` — register the package

The package is not compiled until this is applied. I used exactly this to build
and test, then restored the file byte for byte (sha256 unchanged:
`4844c0a1…762e`).

```diff
@@
 mod harnesses;
 mod herdr;
+mod integrations;
 mod lab;
@@
     lab::start(&conn).await?;
+    integrations::start(&conn).await?;
     voice::start(registry.clone(), &conn).await?;
@@
-pub const CONTRACT: &str = "1.9";
+pub const CONTRACT: &str = "2.0";
```

### 2. REQUIRED with 2.0: `kde/widget/org.coucou.panel/contents/code/logic.js`

Without this the widget refuses a 2.0 daemon outright (Daemon.qml's
`acceptsContract` check), so none of the popup works — not just this page. The
interface is additive, so accepting 2 is safe.

```diff
 /** A UI refuses a contract it does not know (CONTRACT.md, version 1.0). */
 function acceptsContract(version) {
     var major = parseInt(String(version === undefined ? "" : version).split(".")[0], 10);
-    return major === 1;
+    return major === 1 || major === 2;
 }
```

and its test, `kde/widget/tests/logic.test.mjs`:

```diff
     assert.equal(L.acceptsContract("1"), true);
-    assert.equal(L.acceptsContract("2.0"), false);
+    assert.equal(L.acceptsContract("2.0"), true);
```

(If the coordinator prefers to keep the daemon on a 1.x number instead, drop the
`CONTRACT` line in request 1 and the "2.0" wording in the contract section; the
XML and the code do not depend on the number.)

### 3. REQUIRED to see the page: `kde/widget/org.coucou.panel/contents/ui/main.qml`

Four hunks; applied verbatim in the scratch copy that was probed live.

```diff
@@ header, after the Recap NavButton
                 NavButton {
                     mark: "recap"
                     name: i18n("Recap")
                     current: root.page === "recap"
                     onChosen: root.page = "recap"
                 }
+                NavButton {
+                    mark: "links"
+                    name: i18n("Integrations")
+                    current: root.page === "links"
+                    onChosen: root.page = "links"
+                }
@@ pageHost.shown
                 readonly property var shown: root.page === "home" ? homeLoader.item
                                            : root.page === "detail" ? detailLoader.item
                                            : root.page === "new" ? newLoader.item
                                            : root.page === "chat" ? chatLoader.item
                                            : root.page === "drop" ? dropLoader.item
                                            : root.page === "lab" ? labLoader.item
-                                           : root.page === "recap" ? recapLoader.item : voiceLoader.item
+                                           : root.page === "recap" ? recapLoader.item
+                                           : root.page === "links" ? linksLoader.item
+                                           : voiceLoader.item
@@ loaders, after recapLoader
                 Loader {
                     id: recapLoader
                     anchors.fill: parent
                     active: root.page === "recap"
                     sourceComponent: recapPage
                 }
+                Loader {
+                    id: linksLoader
+                    anchors.fill: parent
+                    active: root.page === "links"
+                    sourceComponent: linksPage
+                }
@@ components, after recapPage
     Component {
         id: recapPage
         RecapPage {
             daemon: daemon
         }
     }
+
+    Component {
+        id: linksPage
+        IntegrationsPage {
+            daemon: daemon
+        }
+    }
```

### 4. Optional, for page probes against the mock: `kde/mock/coucoud-mock.py`

The mock loads every XML in `kde/dbus`, so it already *registers*
`Integrations1` after this merge — and then answers `Invalid` because it has no
handler. Two small additions make it useful for UI work (the first is enough to
render the page):

```diff
@@ before "    def h_Snapshot(self, params, invocation, caller):"
+    def h_Integrations1_Snapshot(self, params, invocation, caller):
+        self.return_json(invocation, {
+            "github": {"available": True, "why": "", "login": "octocat",
+                       "reviewRequests": [], "myPullRequests": [],
+                       "notifications": 0, "asOf": "2026-12-04T09:02:10Z"},
+            "phone": {"available": True, "why": "", "asOf": "2026-12-04T09:02:10Z",
+                      "devices": []},
+        })
+
@@ in CALLER_CHECKED
     ("org.coucou.Voice1", "MeetingToProject"),
+    ("org.coucou.Integrations1", "OpenUrl"),
+    ("org.coucou.Integrations1", "Ping"),
```

Note: with the two caller-checked entries, a probe must pass
`--allow /usr/bin/plasmawindowed`, exactly as `run-scenario.py` does for the
approval methods; otherwise the mock refuses them (the daemon does too, unless
`COUCOUD_DEV_CALLERS=1`).

### 5. Notes for the merge

- `kde/dbus/CONTRACT.md`'s header still reads "version 1.9" and its interface
  list stops before this package: like the other appended sections, the section
  says the merge amends both. Suggested header: `version 2.0`, and
  `org.coucou.Integrations1` (2.0) added to the interface list and to the
  `ContractVersion` sentence.
- `text::rfc3339` is the fifth copy of the same 20 lines (approvals, storage,
  usage, lab, now this). Each header says so; hoisting one into the crate root is
  a one-line change for whoever merges.

## How to check that approval notifications reach the phone

KDE Connect mirrors notifications on its own; this package does not send cards.
To check it on a real pair:

1. On the desktop, KDE Connect → the phone → Plugins → **Notifications**
   enabled (this is the "send the desktop's notifications to the phone"
   direction). On the phone, KDE Connect → Plugin settings → **Notifications**
   enabled, and the app allowed to post notifications (Android 13+ also asks for
   notification-listener access for the phone → desktop direction).
2. From a terminal on the desktop: `notify-send "Coucou" "an approval is
   waiting"`. It should appear on the phone within a second or two. The same
   path carries an approval card's notification (action: **Open** only — Allow
   and Deny stay on the card, per contract 5.3).
3. If it does not arrive: check both plugins, the phone's notification
   permission, and that `kdeconnect-cli -l` shows the device as paired and
   reachable on the desktop. The Integrations page's Phone section shows the
   same pairing/reachability; its **Ping** button is the deliberately separate,
   click-only test that the link works at all.
