# Work package "recap" — report

Branch `wt/recap`, worktree `$HOME/coucou-wt/recap`. Nothing was committed;
no git writes were made. The tree as delivered contains only this package's own
paths: `kde/daemon/src/recap/` (new), `kde/dbus/org.coucou.Recap1.xml` (new) and
the appended section in `kde/dbus/CONTRACT.md`. `main.rs` and `Cargo.lock` are
unchanged; **the module is not compiled until the `main.rs` diff in request 1 is
applied** (that is how it was built and tested, then reverted, as the earlier
usage package did).

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/src/recap/mod.rs` | 505 | `Recap`: the history in memory, the registry feed, the approvals-signal feed, `stats`, `week`, `start(registry, conn)` |
| `kde/daemon/src/recap/history.rs` | 302 | The event shape, the line format, loading, the 0600 append and the 5 MB rotation |
| `kde/daemon/src/recap/stats.rs` | 486 | `Stats`/`Week` aggregation: totals, by harness/machine/project/day, busiest hour, longest session, the week's facts |
| `kde/daemon/src/recap/clock.rs` | 289 | Local dates and Monday weeks through `libc::localtime_r`/`mktime`, no date dependency |
| `kde/daemon/src/recap/iface.rs` | 134 | `org.coucou.Recap1`: `Stats`, `Week`, `org.coucou.Error.Invalid`, the frozen-XML test |
| `kde/daemon/src/recap/tests.rs` | 473 | The whole path on a throwaway home, plus the gated private-bus approvals test |
| `kde/dbus/org.coucou.Recap1.xml` | 20 | The interface |
| `kde/dbus/CONTRACT.md` | +101 | Appended "Added in 1.8: history and recap" only |

No dependency was added (`serde`, `serde_json`, `tokio`, `zbus` and `libc`
were already there). No `unwrap()` on a file, a socket or JSON read from
outside: the history loader skips bad lines, the bus payloads are parsed
fallibly, and a missing local time is `Unavailable` rather than a panic.

## Behaviour, and why it is this way

### What is recorded, and what is not

One JSON object per line in `~/.local/share/coucou/kde-history.jsonl` (0600,
append; rotated to `kde-history.jsonl.1` when the next line would pass 5 MB, one
old file kept and replaced on the next rotation):

```json
{"kind":"finish","at":1796400000,"harness":"claude","machine":"local","project":"coucou","durationSecs":3600}
{"kind":"error","at":1796400100,"harness":"codex","machine":"local","project":"side","durationSecs":120}
{"kind":"decision","at":1796400200,"outcome":"allow","harness":"claude","machine":"local","project":"coucou"}
{"kind":"question","at":1796400300,"outcome":"answered","harness":"claude","machine":"local","project":"coucou"}
```

- **`finish`** is a working episode ending: `Done`, an interrupt (`Idle` from
  Working/Blocked), or the session disappearing (`Removed`) — or the session
  going silent for two hours, closed at its last event (upstream's
  `pruneStale` rule). **`error`** is the same ending on `Error`.
  `durationSecs` is the time since the episode started working.
- **`decision`** is an approval resolved, with `Resolved`'s outcome: `allow`,
  `deny`, `rule`, `terminal`, `expired`, `gone`. A `plan` request counts as one.
- **`question`** is only a question that was **answered**; a question handed
  back to the terminal is not an answer and is not recorded.
- `project` is the project register's id when the session has one, else **the
  last component of its working folder** — never the path. `machine` is the
  registry's id; a query maps it to the machine's label from the Sessions
  snapshot. `harness` is the registry's harness id.
- **Never written**: prompts, commands, tool input, titles, cwd, file paths,
  screen text, any text. The history's whole key set is what the four lines
  above show; a test asserts the key set of a finish line and that the
  approvals test's synthetically "dangerous" command text is nowhere in the
  file.
- A line that cannot be parsed, or whose `kind`/`outcome`/duration is not one
  of ours, is skipped on read: a crash that leaves half a line costs that line,
  never the history. A file larger than 20 MB is not read at all (it is not
  one we wrote).

### The two feeds

- **The registry**: `registry.subscribe()`, the same broadcast `herdr/iface.rs`
  forwards as `Sessions1` signals. A `Changed` value is deserialised as
  `registry::Session` (the actual type, not a hand-rolled subset). The feed
  follows **working episodes**: `Working`/`Blocked` start one (a session already
  working when the daemon starts begins at the first change it sees, which
  under-reports by that gap), `Done`/`Error`/`Idle`/`Gone` end it. A second
  working change updates the episode (harness/project may change); `Blocked`
  time counts as working. `Removed` ends an episode unless it is a provisional
  `pane:` id, which is a rename: the following `Changed` adopts the episode by
  pane, so a rename is one session and its clock survives (tested). A session
  removed while it was working without a `Done` still counts, at the removal
  time.
- **Approvals**: the daemon's own `org.coucou.Approvals1` `Requested` and
  `Resolved` signals, read **from the bus** (a proxy on the daemon's unique
  name). The approvals package already emits exactly what is needed, so it is
  **not edited and not asked for a callback**: no diff to `approvals/` is
  needed. `Requested` is remembered (id → harness/machine/project/kind) so the
  following `Resolved` can be recorded with a machine and a project. A request
  whose `Requested` was missed (the daemon started mid-card, or the map was
  cleared) is skipped rather than invented with an unknown harness. A private-bus
  test proves the self-subscription works against a stand-in `Approvals1`.

### Reuse of upstream `recap.rs`

**Not reused as code.** `windows/src-tauri/src/recap.rs` is Tauri-bound
(`AppHandle`, `State`, `Emitter`, `#[tauri::command]`, `crate::island::…`,
`crate::platform::local_time`, `crate::i18n`), so compiling it through
`kde/core` would drag the whole Tauri surface and the UI modules into the
daemon for a few dozen lines of counting. Its weekly aggregation is
TypeScript (`src/recap/summary.ts`) because the webview has the user's time
zone. What I reused is the **documented logic**, reimplemented headless: a turn
ends at Stop/StopFailure/Interrupt/SessionEnd, a silent turn closes at its last
event after two hours, the project is the cwd's last component with control
characters removed and 64 characters at most, weeks are Monday–Sunday local.
No `kde/core` change was needed.

### The numbers

`Stats("today" | "week" | "month" | "all")` and `Week(offset)`, both served as
JSON, both defined in CONTRACT.md 1.8. In short:

- totals: finishes, errors, worked seconds (and hours to one decimal),
  approvals by all six outcomes, answered questions;
- per harness/machine/project: finishes, errors and worked seconds, busiest
  first (ties by name), machine label included;
- per day: one bar per local day from the range's first day to its last, zeros
  included (the chart); for `all`, from the earliest event;
- busiest local hour (0–23, earliest on a tie) and the longest session, both
  `null` when there is nothing;
- `Week` adds `weekStart`/`weekEnd` (local dates), `offset`, the same `stats`
  object and 2–3 facts chosen by rule with fixed templates: the busiest machine
  ("Most of the work was on PCKR258"), approvals ("12 approvals, all allowed",
  "all in the terminal", or the allowed/denied/terminal counts), and the
  session count with the time worked; an empty week says only "No activity this
  week."
- `Stats("week")` runs Monday → now; `Week(offset)` covers the whole
  Monday–Sunday week (offset 0 includes its remaining days as zeros). Weeks and
  days are local time, through `mktime`/`localtime_r`; a midnight that a DST
  jump skips is resolved to the first instant of that day (an hour off in that
  zone, never a day). `range` outside the four and `offset` outside 0–520 are
  `org.coucou.Error.Invalid`.

## How it was tested

Everything through README rule 4 (system compiler, throwaway home, private
runtime dir, fixed `CARGO_HOME`/`RUSTUP_HOME`). The module was compiled by
temporarily adding the `main.rs` lines of request 1 — the counts below are from
that build; the lines were removed afterwards.

```sh
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud

# the recap package alone, and its one bus test on a private bus
… linux/kde/build-daemon.sh test -p coucoud recap::
… COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p coucoud recap::
```

| What | Before | After |
|---|---|---|
| `coucoud`, whole suite | **396 passed**, 0 failed, 1 ignored¹ | **420 passed**, 0 failed, 1 ignored (+24) |
| `coucoud`, filter `recap::` | — | **24 passed**, 0 failed (the bus test skips itself unless `COUCOUD_TEST_BUS=1`) |
| gated bus test (`COUCOUD_TEST_BUS=1`, private bus) | — | `the_daemons_own_approval_signals_are_recorded` passed |

¹ Measured on a clean `git archive HEAD` copy (`/tmp/opencode/recap-base`), not
inferred. The only warnings in the tested build are pre-existing ones from
`core/src/platform/linux.rs` and `herdr` (unused imports and functions); none
come from `recap/`.

What the tests cover (all events synthetic, all files in their own 0700 temp
home; never the real history):

| Area | Tests |
|---|---|
| File format, permissions, rotation | `history::tests::the_file_is_appended_0600_and_read_back` (one JSON object per line, key set, 0600), `history::tests::bad_lines_are_skipped_and_the_good_ones_kept`, `history::tests::the_file_rotates_once_it_would_pass_five_megabytes` (one `.1` kept, the next rotation replaces it), `history::tests::an_event_round_trips_and_names_are_never_empty` |
| The registry path | `a_finished_session_is_one_line_of_counts_and_names` (duration, project name not path, the whole key set, a restart reads it back), `an_error_is_an_error_and_a_rename_does_not_split_a_session` (pane→native adoption keeps one session and its clock), `a_stale_session_is_closed_at_its_last_event` (two hours) |
| The approvals path | `approvals_and_questions_are_recorded_without_their_text` (allow/terminal/question, a question in the terminal is not answered, an unknown request is not invented, no command/tool/questions/cwd/text key), plus the gated bus test |
| Each statistic | `each_statistic_comes_from_the_events_in_its_range` (totals, hours, all six outcomes, byHarness/byMachine/byProject, byDay, busiestHour, longestSession; a 40-day-old event in `all` and in no shorter range), `stats::tests::totals_and_rows_come_from_the_events_in_the_window`, `the_busiest_hour_is_the_earliest_of_a_tie`, `durations_are_short_and_readable` |
| Week boundaries, facts | `weeks_start_on_monday_in_local_time_and_carry_plain_facts` (Monday 00:00 and Sunday 23:00 in the week, next Monday and previous Sunday out; the facts, the empty week), `clock::tests::weeks_start_on_monday`, `a_week_window_is_monday_to_the_next_monday`, `a_month_runs_from_the_first_to_the_next_first`, `today_is_one_day`, `known_dates_round_trip_through_libc` (TZ-independent round trips) |
| Empty history | `an_empty_history_is_zeros_without_inventing_a_plan` (zeros, one empty bar for today, null busiest/longest, "No activity this week.", no file written) |
| The interface | `iface::tests::the_interface_matches_the_frozen_xml` (served == XML both ways), `iface::tests::a_bad_range_or_offset_is_an_invalid_error` |

## What does not work / is not done

- **The module is not compiled and the interface is not served until request 1
  is applied.** As delivered, `coucoud` builds and runs exactly as before; the
  daemon's contract still says 1.7.
- **A request whose `Requested` was missed is not counted.** If the daemon
  starts while a card is already up and it is resolved before a `Requested` is
  seen (impossible in practice: `Requested` precedes every card), or the
  request map was cleared (512 concurrent requests), the `Resolved` is dropped
  rather than recorded with a guessed harness. The cap is a leak guard, not a
  normal path.
- **A session that is already working when the daemon starts** begins its
  episode at the first change seen, so that episode is shorter than reality by
  the time before the daemon started. A session that ends without any observed
  working state (a restart right at Stop) is not counted. This is the same
  limitation upstream has for drafts it did not see start.
- **A provisional `pane:` session removed for good** is not recorded at the
  removal; the two-hour stale rule closes it at its last event instead. The
  rename path is exact; a real disappearance loses up to two hours of the final
  duration (it still counts as a session).
- **Only the current history file is read at start.** After a rotation, the
  `.1` file is kept as a backup but a restart's `all` starts at the newest
  file. 5 MB is months of events, so this is a safety valve rather than an
  expected path.
- **`byDay` can grow with the file.** `all` draws from its first event to today;
  with a very old file that is a long array (the history is capped at ~5 MB, so
  at most a few thousand days). A UI may want to window it; no cap is invented
  here.
- **The chart counts sessions and errors only**, not approvals or questions per
  day; the brief asks for "per day (for a bar chart)" without naming fields, and
  coding activity is what a bar chart usually shows.
- **No UI page.** The weekly recap picker/picture, the share image, the
  "Keep a history" preference and "Clear history" are not in this package
  (`Recap1` has no setter; the brief asks for data only). Nothing deletes the
  file either; that belongs with a settings page and its explicit click.
- **The mock daemon does not answer `Recap1`.** It reads `kde/dbus/*.xml` at
  start, so after this branch merges it will expose the interface and answer
  `org.coucou.Error.Invalid` to `Stats`/`Week` until the mock worker adds
  handlers. That is a note for the mock owner, not a request for this package.
- **A nonexistent local midnight** (a DST jump at 00:00 in some zones) starts
  the range at the first instant of that day: the range is an hour off in such
  a zone, never a day. Every test is TZ-independent (round trips), so this is
  correct in any zone, not only the one that ran the suite.

## Requests for files I do not own

### 1. `kde/daemon/src/main.rs` — compile, serve, start, and the contract version

```diff
--- a/kde/daemon/src/main.rs
+++ b/kde/daemon/src/main.rs
@@ -12,6 +12,7 @@ mod harnesses;
 mod herdr;
 mod lab;
 mod math;
+mod recap;
 mod registry;
 mod remote;
@@ -22,7 +23,7 @@ use std::sync::Arc;
 
-pub const CONTRACT: &str = "1.7";
+pub const CONTRACT: &str = "1.8";
 /// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
 pub const BUS_NAME: &str = "org.coucou.Daemon";
@@ -40,6 +41,9 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
     let conn = dbus::connect().await?;
     caller::init(&conn);
     herdr::start(registry.clone(), &conn).await?;
+    // Before approvals: it listens to Approvals1's own signals and to the
+    // registry changes of the feeds already started.
+    recap::start(registry.clone(), &conn).await?;
     approvals::start(registry.clone(), &conn).await?;
```

Verified by building and running the whole suite with exactly this applied, then
reverting it (the `recap` module compiled, the interface served, the observers
started). The three edits are `mod recap;`, the `recap::start` call right after
`herdr::start` (before `approvals::start`, so the approval signals are
subscribed before any card can exist) and the version. The placement before
`approvals::start` also means the registry changes of startup are seen.

### 2. Nothing else is required for this package.

The approvals package was **not** edited: its `Requested`/`Resolved` signals
already carry what the history needs and are observed over the daemon's own
bus (a test proves the self-subscription on a private bus). `kde/core` was not
touched: upstream's `recap.rs` is Tauri-bound and its aggregation is TypeScript,
so reusing it headless would cost more than the counting rules it documents
(see "Reuse" above).
