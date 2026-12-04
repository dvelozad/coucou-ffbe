# Work package "usage": report

Branch `wt/usage`, worktree `$HOME/coucou-wt/usage`. Nothing was committed. In the
tree as delivered `main.rs` and `Cargo.lock` are unchanged: the module is not
compiled until the three-line `main.rs` change below is applied (that is how it
was built and tested, then reverted). Everything else in `git status` is this
package's own files.

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/src/usage/mod.rs` | 287 | `Usage`, the running object, `snapshot()`, the 20 s poll, the `Changed` gate, the Claude cache file, `note_statusline` for the relay, `start(conn)` |
| `kde/daemon/src/usage/plan.rs` | 216 | `Plan`/`Window`/`Source`, the contract JSON, and the numeric rules both sources share (percent, reset time, window label, staleness) |
| `kde/daemon/src/usage/claude.rs` | 179 | Claude Code's `rate_limits` → windows; the cache file's shape, written and read leniently |
| `kde/daemon/src/usage/codex.rs` | 205 | The newest Codex session files under `~/.codex/sessions` → the last `token_count`'s `rate_limits` |
| `kde/daemon/src/usage/iface.rs` | 104 | `org.coucou.Usage1`: `Snapshot`, `Changed`, and the frozen-XML test |
| `kde/daemon/src/usage/time.rs` | 142 | RFC 3339 out, and in (Codex's `timestamp`), Hinnant's civil dates both ways |
| `kde/daemon/src/usage/tests.rs` | 419 | The whole path on a throwaway home, plus the gated private-bus check |
| `kde/dbus/org.coucou.Usage1.xml` | 17 | The interface |
| `kde/dbus/CONTRACT.md` | +49 | Appended "Added in 1.6: plan usage" only |

No dependency was added: `serde_json`, `tokio` and `zbus` were already in
`kde/daemon/Cargo.toml`. `kde/core` is untouched (nothing more upstream was
needed). No `unwrap()` on anything read from a socket, a file or JSON.

## Behaviour, and why it is this way

**The shape.** `Snapshot()` returns `{"plans":[…]}` exactly as the brief gives
it: `id`, `label`, `windows[{label, usedPct, resetsAt}]`, `source`, `asOf`,
`stale`. `asOf` and `resetsAt` are RFC 3339 UTC, the contract's timestamp shape.

**No source, no entry.** A plan is in the array only while it has at least one
window worth showing. Missing data is never shown as 0 %, and a number is never
estimated. Two cases this makes visible:

- a window whose `resetsAt` has passed is **left out** — the provider has reset
  it, so the last number is not a reading of now. When that leaves no window,
  the plan is absent. (Upstream's own display turns such a window into 0 % at
  draw time; the daemon cannot know what happened after the reset, so it says
  nothing instead. A UI shows the plan as unavailable.)
- a percentage outside 0–200 is not a percentage and drops its window; 100–200
  is a plan over its limit and is shown full, as upstream does.

**Claude (source `statusline`).** The numbers are Claude Code's own, handed to
its status line command and relayed by `coucou-hook --statusline`
(`windows/hook/src/statusline.rs`) as a `StatusLine` hook event carrying
`rate_limits.five_hour` / `.seven_day`. Nothing is read from
`~/.claude/.credentials.json`, nothing is fetched. The relay is not wired in this
tree (see Requests 2): `usage::note_statusline(&payload)` is the single entry
point it needs. The first numbers of a run are not a `Changed`; the last ones
are kept in `~/.local/share/coucou/kde-usage.json` (0600, written atomically,
only when they change) so a restart does not blank the gauge — upstream keeps
them in the webview's localStorage for the same reason.

**Codex (source `file`).** `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`: the
last `token_count` event in the newest session carries the `rate_limits` behind
Codex's own `/status` (`primary`/`secondary`, `used_percent`, `window_minutes`,
`resets_at`). The scan is read-only, walks only `sessions/` (the rest of
`~/.codex` is gigabytes of logs and plugin caches on this machine), reads at
most 8 session files and at most the last 256 KB of each, and uses the line's own
`timestamp` as `asOf` (falling back to the file's mtime). `window_minutes`
decides the label; without it, Codex's own meaning of the two fields applies
(5-hour, then weekly). A session that has not run a turn yet is skipped, and the
next-newest session answers — so starting Codex does not blank the gauge for the
previous numbers, whose own `asOf` says how old they are.

**Why not `codex app-server`.** `codex_plan.rs` (reused through `kde/core`) asks
`codex app-server`, `account/rateLimits/read`: a process spawn, up to 15 s, once
a minute. The session file Codex writes at its last turn already holds the same
object, so the file is read instead. `codex_plan::read()` is available if a later
package wants a live ask (for example a card's explicit refresh); it is not used
here, so no process is started and no network call is made.

**No network, and no `usage.network`.** The brief says to describe any upstream
API call made with the user's stored credentials and leave it off behind
`usage.network = false`. There is none: upstream does not query an API for plan
usage — Claude comes from the status line, Codex from its own CLI. So this build
has no network path and no such setting; inventing a setting with nothing behind
it would be a lie. `source: "api"` is in the contract for a future source and
nothing here produces it.

**Changed, at most once a minute.** The snapshot is compared with what was last
announced; the first snapshot of a run is not a change (a UI asks `Snapshot`).
A change inside the minute is held, not dropped: it stays different from what
was announced, and the first tick after the minute sends it. `Snapshot` is never
throttled. The poll is 20 s: it only walks `sessions/` metadata until a file's
mtime changes, and a Codex read happens only then. Staleness (`asOf` older than
15 minutes) is a field in the snapshot, so the minute-crossing that flips it is
announced like any other change.

**Cost.** Idle: one `readdir` walk of a 15-file tree every 20 s, no process, no
socket, no network. `Snapshot` is a mutex read and a small JSON build.

## How it was tested

All builds and tests with the system compiler, throwaway home, as README rule 4
says (`CARGO_HOME`/`RUSTUP_HOME` given as fixed paths, not `$HOME`-derived):

1. **Baseline before any change:** the whole suite, `-p coucoud`
   → **309 passed, 0 failed, 1 ignored**.
2. **This package alone:** `… linux/kde/build-daemon.sh test -p coucoud usage::`
   → **27 passed, 0 failed**.
3. **The whole suite with the `main.rs` change applied** (module compiled and
   `usage::start` called):
   `… linux/kde/build-daemon.sh test -p coucoud`
   → **336 passed, 0 failed, 1 ignored** (309 + 27; the ignored one is the
   pre-existing live Claude-API test). The only warnings are the two
   pre-existing unused imports in `core/src/platform/linux.rs` and the
   pre-existing unused `herdr::client::at`; none from `usage/`.
4. **The bus surface on a private bus:**
   `… COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p coucoud usage::`
   → **27 passed, 0 failed**, including
   `the_bus_surface_answers_and_signals_a_change` (`Snapshot` answers
   `{"plans":[]}`; the first numbers are silent; a changed number arrives as
   `Changed` with the whole snapshot; `Snapshot` then agrees).
5. **Build without the module compiled** (the delivered tree): `cargo build -p coucoud`
   is clean; `usage/` is not compiled until Request 1 is applied.

What the tests cover (all with synthetic files under their own 0700 temp home,
never the real `~/.codex`, `~/.claude` or data folder):

| Area | Tests |
|---|---|
| Claude source | `a_status_line_payload_becomes_a_claude_plan_and_is_kept_for_a_restart`, `a_status_line_without_limits_is_no_entry`, `claude::tests::both_windows_of_a_status_line_call_become_the_plan`, `claude::tests::one_window_is_enough_and_none_means_no_plan`, `claude::tests::a_bad_percentage_or_reset_time_drops_only_its_window` |
| Codex source | `a_codex_session_file_becomes_a_codex_plan`, `the_newest_session_is_the_one_read_and_an_older_one_answers_when_it_cannot`, `codex::tests::the_last_limits_of_a_session_are_the_ones_read`, `codex::tests::both_windows_are_labelled_by_their_own_duration` |
| No source: no entry | `no_codex_file_is_no_entry_and_a_bad_one_is_no_entry_either`, `a_status_line_without_limits_is_no_entry`, `iface::tests::a_snapshot_without_a_source_names_no_plan` |
| Reset passed | `a_window_whose_reset_has_passed_is_left_out`, `plan::tests::a_window_whose_reset_has_passed_is_not_a_number` |
| JSON shape | `plan::tests::the_shape_is_the_contracts`, `plan::tests::percentages_and_reset_times_outside_their_range_are_refused`, `plan::tests::windows_are_labelled_in_the_short_form_a_pill_shows` |
| Staleness | `plan::tests::numbers_older_than_fifteen_minutes_are_stale_and_a_future_one_is_not` |
| Cache file | `a_cache_file_that_is_not_ours_changes_nothing`, `a_status_line_payload_becomes_a_claude_plan_and_is_kept_for_a_restart` (0600, survives a restart with its own `asOf`), `claude::tests::the_cache_round_trips_and_refuses_garbage` |
| Once a minute | `changed_is_emitted_when_a_number_changes_and_at_most_once_a_minute` (held inside the minute, sent by the first tick after it), `the_same_numbers_are_not_a_change`, `a_plan_appearing_is_a_change` |
| Timestamps | `time::tests::known_instants_read_the_same_in_both_directions`, `time::tests::a_shape_codex_does_not_write_is_no_time`, `time::tests::a_clock_before_1970_does_not_panic` |
| Contract | `iface::tests::the_interface_matches_the_frozen_xml` (served methods/signals == XML, both ways) |

## Sources on this machine, and what is only synthetic

- **Codex: present, and expired today.** `~/.codex/sessions` holds 15 session
  files; 5 of them carry `rate_limits`; the newest one with numbers is from
  2026-11-27. Both of its windows had passed their `resets_at` by the time of
  this report, so a correct `Snapshot` on this machine today contains **no Codex
  entry** (the "reset passed → absent" rule, seen on real data). The file *shape*
  was checked read-only against that file (field names, nesting, epoch seconds,
  `window_minutes`); no value from it is in a test, a log or this report. The
  parser itself is only exercised by synthetic files.
- **Claude: no source.** The status line in `~/.claude/settings.json` belongs to
  another tool, not to `coucou-hook --statusline`, and no Coucou relay has been
  installed on this machine. So there is no Claude entry, and the plugin install
  of the relay belongs to the `harnesses` package (FEATURES 3.7.2). Every Claude
  number in the tests is synthetic.
- **Nothing was run against the real daemon:** starting `coucoud` here would
  claim `org.coucou.Daemon` on the session bus (README rule 4) and another
  `coucoud` is running. The bus check ran on a `dbus-run-session` bus instead.
- The `codex app-server` path (upstream's live ask) was **not** run — the file
  source is used, and the live ask is not needed by this shape.

## What does not work / is not done

- **The daemon does not serve Usage1 until Request 1 is applied**, and **the
  relay does not feed Claude's numbers until Request 2 is applied**. As
  delivered, `usage/` is not compiled.
- **`ContractVersion` is still `1.5`** (`main.rs`), so a UI sees a 1.5 daemon
  even once Usage1 is served. Request 1 includes the bump to `1.6`; the top of
  `CONTRACT.md` still lists interfaces up to 1.1, which the append-only rule
  forbade me to touch (Request 3).
- **No `planType`, reset credits or per-model quotas** are carried, because the
  brief's object has no field for them. Codex's file has `plan_type` and
  `credits`; adding them is an additive JSON change for whoever wants them.
- **Only local plans.** `fcc-claude`, `claude-omni`, OpenCode, Antigravity and
  Gemini have no reader: `kde/daemon/data/harnesses.toml` already gives them
  `quota = "none"`, and gives `claude` `quota = "statusline"` and `codex`
  `quota = "codex"` — the two sources this package implements. DESIGN.md 6.1
  already says each of the others needs a reader of its own before it is
  promised.
- **A Claude number is only as fresh as the status line.** Claude Code calls it
  every few seconds while a session runs; with no session the last number ages
  and is marked `stale` after 15 minutes, then disappears when its window
  resets. That is the intended behaviour, but it means the gauge is empty when
  the user has not run Claude Code for longer than the window.
- **Codex reads at most 8 session files**, in mtime order. A user whose last 8
  sessions all ran no turn would get no Codex entry until the next turn.
- **`~/.codex/sessions` is the only Codex location read.** If Codex ever moves
  rollouts (archived sessions, another profile), the reader must learn it.
- A **zbus finding worth knowing** for other package owners: serving an
  interface with `conn.object_server().at(...)` on a connection that was built
  with **no interface at build time** made every call to it hang (no reply)
  under zbus 5.19; the same code on `dbus::connect()`'s connection (Daemon1
  served at build) works. The real daemon is always the latter, and the bus test
  now mirrors `main`; but a future interface added to a bare connection would
  hit this.

## Requests (files I do not own)

1. **`kde/daemon/src/main.rs`** — compile the module, serve the interface, bump
   the contract. Verified by building and running the whole suite with exactly
   this applied (`git diff` of the tree as tested):

   ```diff
   diff --git a/kde/daemon/src/main.rs b/kde/daemon/src/main.rs
   --- a/kde/daemon/src/main.rs
   +++ b/kde/daemon/src/main.rs
   @@ -16,11 +16,12 @@ mod remote;
    mod screen;
    mod storage;
    mod transcript;
   +mod usage;
    mod voice;
    
    use std::sync::Arc;
    
   -pub const CONTRACT: &str = "1.5";
   +pub const CONTRACT: &str = "1.6";
    /// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
    pub const BUS_NAME: &str = "org.coucou.Daemon";
    pub const OBJECT_PATH: &str = "/org/coucou/Daemon";
   @@ -43,6 +44,7 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
        harnesses::start(&conn).await?;
        chat::start(&conn).await?;
        storage::start(&conn).await?;
   +    usage::start(&conn).await?;
        // After approvals (it listens to Approvals1), before the name is claimed.
        companion::start(registry.clone(), &conn).await?;
        voice::start(registry.clone(), &conn).await?;
   ```

   Three lines: the `mod`, the call after `storage::start`, and the version.

2. **`kde/daemon/src/approvals/relay.rs`** — give the relay's `StatusLine`
   events to this package, after `let event = …` in `handle`:

   ```diff
   @@ -124,6 +124,11 @@ async fn handle(app: Arc<Approvals>, stream: UnixStream) {
        let Some(payload) = peer.read_payload().await else { return };
        let event = payload.get("hook_event_name").and_then(Value::as_str).unwrap_or_default();

   +    // Claude Code's plan limits: account-wide numbers, not a session's, and no
   +    // reply is ever read for them (usage/mod.rs).
   +    if event == "StatusLine" {
   +        crate::usage::note_statusline(&payload).await;
   +    }
   +
        // Antigravity has no permission request: its relay waits for this line. Phase
    ```

   It is one small file write when the numbers change (a few hundred bytes,
   `rename`d into place) and nothing when they do not, well inside the status
   line relay's 300 ms budget for the app. Once this lands, `note_statusline`'s
   `#[allow(dead_code)]` can go.

3. **`kde/dbus/CONTRACT.md`, header only** — I appended the 1.6 section as the
   brief says, but the bullet at the top that lists the interfaces ("`org.coucou.Chat1`,
   `org.coucou.Storage1`, `org.coucou.Voice1` (added in 1.1 …)") and the
   `ContractVersion` sentence are a different, earlier part of the file. The
   merge owner should add `org.coucou.Usage1` (added in 1.6) to that list, as the
   section itself notes.

## Notes for the merge

- `usage/time.rs` is the third copy of the RFC 3339 helper
  (`approvals/timefmt.rs`, `storage/time.rs`, now this one). All three say in
  their header that hoisting one into the crate root is a one-line change for
  the merge; this package adds an RFC 3339 *parser* next to the writer, which is
  what the hoist should take.
- The `Changed` minute is measured from the last **signal**, not from the change
  (the work brief: at most once a minute). A change held for up to 60 s is the
  accepted latency; `Snapshot` is always current.
