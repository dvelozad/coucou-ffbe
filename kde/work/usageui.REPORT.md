# Work package "usageui" — report

Branch `wt/usageui`, worktree `$HOME/coucou-wt/usageui`. Nothing was
committed; no git writes were made. All paths in `git status` are this
package's own, and `kde/Cargo.lock` is restored byte for byte after the builds
(the newer local cargo rewrites three blank lines in it every run; the
coordinator should expect that to reappear whenever cargo is run).

## What was built

| File | Change | What it is |
|---|---|---|
| `kde/daemon/src/usage/claude.rs` | +110/−9 | `from_screen` (Anthropic's own status line → a Claude plan with source `screen`), `screen_reading` (the three fields of a parsed screen), and the cache learning `resetsAt` as an option |
| `kde/daemon/src/usage/plan.rs` | +52/−10 | `Source::Screen`, `Window.resets_at: Option<SystemTime>` (a window with no known reset is still a reading), `percent_number` |
| `kde/daemon/src/usage/codex.rs` | +1/−1 | Its windows carry `Some(resets_at)` as before |
| `kde/daemon/src/usage/mod.rs` | +67/−4 | `Inner.screen`, `Usage::note_screen`/`note_screen_at`, the module entry points `note_screen`/`note_screen_status`, and the one-Claude-entry preference in the snapshot |
| `kde/daemon/src/usage/tests.rs` | +102 | Five whole-path tests for the screen source, the preference and staleness |
| `kde/widget/org.coucou.panel/contents/code/usage.js` | new, 91 | The gauge's pure half: tones (75/90), bar fractions, `percent`, `resets in …`, `as of … ago`, plan views |
| `kde/widget/org.coucou.panel/contents/ui/UsageGauge.qml` | new, 128 | The gauge: a compact card-free row per plan, one thin bar per window, amber/red, dimmed with "as of 20 min ago" |
| `kde/widget/tests/usage.test.mjs` | new, 101 | Seven `node --test` tests for `usage.js` |

No dependency was added. No `unwrap()` on anything from a screen, a file or
JSON: the new parsing is `Option`-based like the rest of `usage/`.

## Behaviour, and why it is this way

**The reading.** `claude::from_screen(provider, label, used_pct, as_of)` is the
only place that decides whether a screen line is a plan reading:

- the provider must be **`Anthropic`** (case-insensitive, trimmed). A gateway —
  `FCC`, `FCC LAB`, any proxy — is not Anthropic's plan quota and is ignored;
- the label is the status line's own window (`5h`, `7d`), kept only when it is
  1–8 ASCII alphanumerics (a pill, not free text from a terminal);
- `used_pct` obeys the same rule as every other source: finite, 0–200; 100–200
  is a plan over its limit and is shown full as 100 %;
- `as_of` is when the screen was parsed (a status line has no timestamp);
- `resets_at` is `None`. The contract says to leave `resetsAt` out rather than
  invent it, so the JSON window is `{label, usedPct}` and the gauge shows no
  countdown for a screen reading.

**One Claude entry, relay first.** `Inner` keeps the relay's plan and the
screen's plan separately; `snapshot_at` takes the first of `[claude, screen]`
whose `to_json(now)` is not `None`. So the status-line relay (both windows and
their resets) wins while it has a live window; the screen answers only when the
relay has no plan at all or every relay window has passed its reset time. A
fresh screen number never displaces a relay that still has numbers. This is the
brief's "preferred when it has numbers", read literally: a stale relay reading
that still has a live window is preferred too, and its `stale` flag says how old
it is.

**Staleness.** The screen plan's `asOf` is the last screen parse, so `stale`
turns true after 15 minutes without one — the existing `plan::STALE_AFTER`
rule, nothing new. A stale reading is not hidden (the contract says `stale` does
not hide numbers); it stays until a new parse replaces it. There is no reset
time to expire it, which is the point.

**One window per reading.** `read_status` writes one `quotaLabel`/`quotaPct`
pair per screen (for a line with both, the last window it sees wins), so
`note_screen` replaces the screen plan with a single window. Two readings with
different labels do not accumulate; the gauge then has one bar for the screen
source. (The relay source, when installed, has both.)

**Not persisted.** Unlike the relay's numbers (which the cache file keeps so a
restart does not blank the gauge), the screen reading is not written to
`kde-usage.json`: the file keeps what the relay last said, and a restart reads
the screen again as soon as a session's status lines are next parsed (the
`Transcript` call site, or the 30 s sweep). Persisting it would mislabel the
cache's source and could show a day-old screen number after a restart.

**The gauge.** `UsageGauge` takes `plans` (Daemon's `usagePlans`), draws nothing
when the list is empty (`visible: rows.length > 0`, `implicitHeight: 0`), and
moves its clock once a minute while visible (and on a new snapshot) so the two
sentences stay true. The visual language is `SessionDetail.qml`'s status chips:
an uppercase DemiBold plan label at 0.58 × gridUnit, monospace percentages at
0.64 ×, the same amber `#f5c542` from 75 % and `Kirigami.Theme.negativeTextColor`
from 90 %, a 4 × gridUnit track 3 px high.

## How it was tested

Every daemon command follows README rule 4 (system compiler, throwaway home,
private runtime dir; `CARGO_HOME`/`RUSTUP_HOME` fixed because of the zsh
expansion note):

```sh
# whole daemon suite
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud

# the usage part alone, and the gated bus test on a private bus
… linux/kde/build-daemon.sh test -p coucoud usage::
… COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p coucoud usage::

# the widget
node --test kde/widget/tests/*.test.mjs
for f in kde/widget/org.coucou.panel/contents/ui/*.qml; do
  /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml "$f" || echo "FAIL $f"
done
```

| What | Before | After |
|---|---|---|
| `coucoud`, whole suite | **357 passed**, 0 failed, 1 ignored¹ | **366 passed**, 0 failed, 1 ignored (+9) |
| `coucoud`, filter `usage::` | 27 | **36** |
| gated bus test (`COUCOUD_TEST_BUS=1`, private bus) | — | 36 passed, including `the_bus_surface_answers_and_signals_a_change` |
| `node --test kde/widget/tests/*.test.mjs` | 132 | **139 passed** (+7) |
| `qmllint` on every `contents/ui/*.qml` | — | no error or warning; only the two pre-existing `unused-imports` infos in `BattleStrip.qml` and `NewSessionPage.qml` |

¹ The baseline was measured on a clean `git archive HEAD` copy of this branch
(`/tmp/opencode/usageui-base`), not inferred.

The nine new daemon tests:

| Area | Tests |
|---|---|
| The reading (`claude.rs`) | `a_status_line_for_anthropics_own_plan_is_a_screen_reading` (label, source, `usedPct`, `resets_at` absent from the JSON; `resetsAt` left out), `a_gateway_or_a_bad_line_is_not_the_plan` (`FCC`, `FCC LAB`, empty, other proxies; bad labels; NaN/infinity/201/−0.5), `the_three_screen_fields_are_read_only_when_all_are_there` |
| A window with no reset (`plan.rs`) | `a_window_without_a_reset_time_is_still_a_reading` (still in the JSON at any later `now`, no `resetsAt` key, `source: "screen"`) |
| Whole path (`tests.rs`) | `a_status_line_on_a_screen_is_claudes_plan_without_a_reset_time` (shape, `asOf`, no cache file written), `a_gateway_or_a_bad_status_line_is_not_the_plan` (no plan, no `Changed`), `a_new_screen_reading_replaces_the_last_one`, `the_relay_is_preferred_while_it_has_numbers_and_the_screen_answers_after` (one Claude entry; relay wins; a fresh screen reading does not displace it; after both relay resets pass, the screen's last number is shown, `stale: true`), `a_screen_reading_is_stale_after_fifteen_minutes_and_a_new_one_refreshes_it` (15 min boundary, still present, a new parse refreshes `asOf` and is one `Changed`) |

The widget tests cover the thresholds, the bar fractions and percentages, the
reset sentences (3 h, 45 min, 90 min → "2 h", 36 h, 5 d, past and absent), the
age sentences ("as of 30 min ago", 3 h, 2 d, "just now"), a full plan view, and
that empty, broken or window-less plans are dropped while two good plans keep
their order.

**The QML was loaded, not just linted.** This shell has no display, so I loaded
`UsageGauge.qml` offscreen through `/usr/lib64/qt6/bin/qml` with a scratch probe
in `/tmp` (not in the tree) that assigned two synthetic plans and read the
component back after layout: `rows=2 visible=true w=303 h=52 windows=2,1
tones=plain,warn resets="resets in 3 h"|"resets in 5 d"`. No QML error at load
or on the assignment.

## What does not work / is not done

- **The daemon does not call `note_screen` yet.** The two call sites are in
  `kde/daemon/src/herdr/iface.rs`, which I do not own; the exact diff is request
  1. Until it is applied, `usage::note_screen`/`note_screen_status` are dead code
  (kept behind `#[allow(dead_code)]`, like `note_statusline` was) and the screen
  source produces nothing on a real daemon. Everything above is tested by calling
  `Usage::note_screen_at` directly.
- **The gauge is not shown yet.** Home/Daemon/Watcher wiring is in files I do not
  own; exact diffs are requests 2–4. `main.qml` needs no change (the HomePage
  instance already receives `daemon`; its `wantedHeight` is where the extra row
  is accounted for), and I say so rather than inventing an edit.
- **Only one window from a screen.** `screen.rs` parses a single
  `quotaLabel`/`quotaPct`, so the screen source is one bar (usually `7d`, the
  last window on the line), not the relay's two. Making the parser keep both is
  a `screen.rs` change outside this package.
- **`screen.rs` only reads quotas from a line containing `CONTEXT`.** A user's
  status line that prints only `5H … 7D …` with no `CONTEXT`/`CACHE`/`SESSION`
  part is not parsed, so no reading is produced. That is the parser's existing
  rule, not this package's; the brief named it as the source.
- **The contract's `source` list does not name `screen`.** The new value is
  additive JSON, but CONTRACT.md still says `statusline` or `file` (and names
  `api`). I do not own the file; request 6 appends the value.
- **A stale relay reading outranks a fresh screen reading** while the relay still
  has a live window — the literal reading of the brief. In practice the two
  cannot disagree much (a relay that is installed updates while a session runs),
  but a relay removed mid-day leaves its last number in front until its window
  resets.
- **No persistence of the screen number**, so a daemon restart leaves the gauge
  without Claude until the next `Transcript` call or sweep (≤30 s), unless the
  relay's cache has numbers. This is deliberate (see above), not an oversight.
- **The countdown's minute granularity**: the gauge updates once a minute while
  visible; a reset can read "resets in 1 min" up to a minute before it happens.
  The daemon drops the window at the reset, so the next snapshot removes it.

## Requests for files I do not own

### 1. `kde/daemon/src/herdr/iface.rs` — feed the screen source

Two call sites, exactly as the brief names them (`transcript` after the screen
is parsed, and `sweep`):

```diff
@@
         {
             if let Some(text) = screen {
                 let view = crate::screen::parse(&kind, &text);
+                // The user's own status line can carry Claude's plan when the
+                // status-line relay is not installed (usage/mod.rs).
+                crate::usage::note_screen_status(&view.status).await;
                 if value["source"] == "none" && !view.items.is_empty() {
@@
             if let Some(text) = text {
                 let view = crate::screen::parse(&session.kind, &text);
+                // The same reading as the session page: a status line is live.
+                crate::usage::note_screen_status(&view.status).await;
                 // A screen that shows no panel says nothing about the tasks: keep what is known.
```

`note_screen_status` takes the parsed `status` object, reads
`provider`/`quotaLabel`/`quotaPct`, and does nothing unless all three are
present and the provider is Anthropic's; it never awaits on I/O and never blocks
the transcript reply beyond one mutex write and the throttled signal.

### 2. `kde/widget/org.coucou.panel/contents/ui/Watcher.qml` — both `Changed` shapes

`Sessions1.Changed(id, json)`, `Usage1.Changed(json)` and `Storage1.Changed()`
share the D-Bus member name, so the one dispatcher must accept both argument
shapes:

```diff
-    property var dbusChanged: function (id, json) {
-        watcher.changed(watcher.plain(id), watcher.plain(json))
-    }
+    // Sessions1.Changed(id, json) and Usage1.Changed(json) are one member name;
+    // Storage1.Changed() has neither argument.
+    property var dbusChanged: function (a, b) {
+        if (b === undefined)
+            watcher.changed("", watcher.plain(a))
+        else
+            watcher.changed(watcher.plain(a), watcher.plain(b))
+    }
```

### 3. `kde/widget/org.coucou.panel/contents/ui/Daemon.qml` — load and apply

```diff
@@ onRegisteredChanged
                 daemon.loadChat();
                 daemon.loadStorage();
+                daemon.loadUsage();
                 daemon.loadVoice();
@@ after loadUsage()
     function loadUsage() {
         daemon.call("org.coucou.Usage1", "Snapshot", [], function (json) {
             let data = null;
             try { data = JSON.parse(String(json)); } catch (e) { data = null; }
             daemon.usagePlans = data && Array.isArray(data.plans) ? data.plans : [];
         }, function () { daemon.usagePlans = []; });
     }
+
+    // Usage1.Changed carries the whole snapshot, exactly as Snapshot returns it
+    // (CONTRACT.md, "Added in 1.6: plan usage").
+    function applyUsage(json) {
+        let data = null;
+        try { data = JSON.parse(String(json)); } catch (e) { data = null; }
+        daemon.usagePlans = data && Array.isArray(data.plans) ? data.plans : [];
+    }
@@ clearAll()
         daemon.recentFiles = [];
         daemon.projectRecents = ({});
+        daemon.usagePlans = [];
         daemon.transfer = ({});
@@ after the storageWatch block
+    Watcher {
+        id: usageWatch
+        service: daemon.service
+        path: daemon.objectPath
+        iface: "org.coucou.Usage1"
+        enabled: daemon.registered
+        // Usage1.Changed(json): the whole snapshot; the first one is Snapshot.
+        onChanged: function (id, json) { daemon.applyUsage(json) }
+    }
+
```

(`onChanged`'s first argument is the empty id and the second the snapshot,
because of request 2. Without request 2 the snapshot arrives as the first
argument; the two must be applied together.)

### 4. `kde/widget/org.coucou.panel/contents/ui/HomePage.qml` — the tools row

There is no tools row in this tree's Home yet; this adds one above the storage
line, holding the gauge (and a place for the next tool gauge), and counts its
height in the page's own height:

```diff
@@
-    readonly property real wantedHeight: Kirigami.Units.gridUnit * 7 + Math.max(Kirigami.Units.gridUnit * 6, list.contentHeight)
+    readonly property real wantedHeight: Kirigami.Units.gridUnit * 7 + Math.max(Kirigami.Units.gridUnit * 6, list.contentHeight)
+                                        + (toolsRow.visible ? toolsRow.implicitHeight + Kirigami.Units.smallSpacing : 0)
@@ before "── Storage, in one line ──"
+        // ── The tools row: how much of each AI plan is spent ────────────────
+        RowLayout {
+            id: toolsRow
+            Layout.fillWidth: true
+            visible: usage.visible
+            spacing: Kirigami.Units.largeSpacing
+
+            UsageGauge {
+                id: usage
+                Layout.fillWidth: true
+                plans: home.daemon !== null ? home.daemon.usagePlans : []
+            }
+        }
+
         // ── Storage, in one line ────────────────────────────────────────────
```

`main.qml` needs no change: `HomePage { daemon: daemon … }` already passes the
data layer, and the page's `wantedHeight` above is what the popup fits to.

### 5. `kde/widget/README.md` — list the new files

```diff
 | `contents/ui/HomePage.qml` | machine → workspace → session tree |
+| `contents/ui/UsageGauge.qml` | plan usage: one bar per window, amber/red, stale dimming |
@@
 | `contents/code/voice.js` | dictation target, Hex's state, meeting formatting |
+| `contents/code/usage.js` | the gauge's thresholds, bar fractions and two sentences |
@@
-| `../tests/logic.test.mjs`, `anim.test.mjs`, `chat.test.mjs`, `drop.test.mjs`, `voice.test.mjs` | `node --test` for the pure modules |
+| `../tests/logic.test.mjs`, `anim.test.mjs`, `chat.test.mjs`, `drop.test.mjs`, `voice.test.mjs`, `usage.test.mjs` | `node --test` for the pure modules |
```

### 6. `kde/dbus/CONTRACT.md` — name the source

```diff
-- `source` is `statusline` (Claude Code's status line, through
-  `coucou-hook --statusline`) or `file` (Codex's own session files under
-  `~/.codex/sessions`). The contract also names `api`; this version makes no
-  network call for usage, so nothing produces it.
+- `source` is `statusline` (Claude Code's status line, through
+  `coucou-hook --statusline`), `file` (Codex's own session files under
+  `~/.codex/sessions`), or `screen` (the user's own status line on a session's
+  screen, read when the relay has no numbers). The contract also names `api`;
+  this version makes no network call for usage, so nothing produces it.
```

A `screen` window has no `resetsAt` (the screen does not show it); the field is
left out rather than invented, and such a window is not dropped for a reset that
was never known.
