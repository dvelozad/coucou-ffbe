# Work package "storage": report

Branch `p3-storage`, worktree `$HOME/coucou-wt/storage`. Nothing was
committed, and `main.rs` / `Cargo.lock` are unchanged in the tree (the two-line
`main.rs` change this package needs is the first item under "Requests").

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/src/storage/mod.rs` | 540 | The seam: `Storage`, `Failure`, `start(conn)`, the 60 s refresh, `FileTo`/`Upload` planning, the job runner, `project_for` re-export |
| `kde/daemon/src/storage/cli.rs` | 340 | The `Cli` trait (`run`, streaming `run_lines`), the real `System` with per-call timeouts and `kill_on_drop`, `program_on_path`, and the fake every test uses |
| `kde/daemon/src/storage/providers.rs` | 510 | Discovery and StorageStatus: `dropbox status`, `rclone listremotes`/`about`, systemd units, `/proc/mounts`; the 60 s cache |
| `kde/daemon/src/storage/projects.rs` | 701 | `Project`, validation, the register (atomic, 0600), seeding from `lab-projects.json`, `project_for`/`project_in` |
| `kde/daemon/src/storage/recent.rs` | 420 | The bounded walk, `rclone lsjson`, `dropbox filestatus`, the 60 s folder cache |
| `kde/daemon/src/storage/transfer.rs` | 697 | `TransferOptions` and every rule, destination naming, the three backends, `--stats` parsing, `copy_local` |
| `kde/daemon/src/storage/links.rs` | 275 | `ShareLink` (`dropbox sharelink`, `rclone link`) and `Reveal` (FileManager1, `xdg-open` fallback) |
| `kde/daemon/src/storage/iface.rs` | 233 | `org.coucou.Storage1`, the four caller checks, `org.coucou.Error.*`, the three signals |
| `kde/daemon/src/storage/time.rs` | 56 | RFC 3339 (copy of `approvals/timefmt.rs`; see Requests) |
| `kde/daemon/src/storage/tests.rs` | 714 | The whole path on a throwaway home and fake commands, plus the gated bus and live checks |

No new dependency: `serde`, `serde_json`, `tokio`, `libc` and `zbus` were
already in `kde/daemon/Cargo.toml`.

## Behaviour, and why it is this way

**Providers (brief 1).** `discover` reads `dropbox status`, `rclone listremotes`
and `rclone about … --json`, and joins them with the mount table: the user's
systemd unit is where an **unmounted** remote's path comes from (`ExecStart=…
rclone mount gdrive: /path`), `/proc/mounts` (octal-unescaped) is what says
whether it is mounted **now**. A tool that is not installed is `missing` when
some evidence of the provider exists (the Dropbox folder), and absent otherwise;
a failing client is `error`. Every call has a limit (4 s status/list/units, 6 s
about) and is killed on timeout. `Status` answers from the cache while it is
under a minute old, else reads; a read already in flight is *not* waited for by
`Status` (a UI would sit there for seconds behind `rclone about`), but the
caller-checked actions (`SetProject`, `FileTo`, `Upload`, `ShareLink`, `Reveal`)
do wait, because "not known yet" must not refuse the user. The timer emits
`Changed` only when the list really changed, and the first tick is immediate at
start, so the cache is normally warm by the time a UI asks.

**Projects (brief 2).** `SetProject` parses the contract's `Project` (unknown
fields refused), then validates: id `^[a-z0-9-]{1,40}$`, label one bounded
line, ≤20 folders each absolute and an existing directory, ≤20 workspace labels,
≤20 cloud entries with a **relative** path and a provider that is present on
this machine. The register is `~/.config/coucou/projects.json`, written whole,
through a temporary file and a rename, mode 0600. It is read leniently (one
unusable entry is dropped, never the file), and either `{"projects":[…]}` or a
bare array is accepted. `~/.config/coucou/lab-projects.json` is only ever read:
its entries are the answer while `projects.json` does not exist, and `start()`
writes the new file from them once.

`project_for(cwd, workspace_label)` matches the longest folder that contains the
cwd (a path boundary, not a string prefix), else a workspace label without case.
It reads `~/.config/coucou/projects.json` exactly as the brief names it (not
`$XDG_CONFIG_HOME`) and caches the read for 30 s; `Storage::projects()` and
`projects::project_in` are the other entry points.

**Recent (brief 3).** For each of a project's cloud folders: Dropbox walks the
synced folder with `MAX_DEPTH = 2` (files in the folder and one directory below
— the same reach as `rclone --max-depth 2`), at most 2 000 entries, never
following symlinks and skipping hidden directories; an rclone remote is walked
through its mount when it is mounted and read with `rclone lsjson … --max-depth
2 --recursive` otherwise. Newest first by RFC 3339 mtime, then path. The folder
list is cached 60 s; `synced` comes from one batched `dropbox filestatus` with
**absolute** paths (a relative one resolves against the daemon's cwd — that was
the one real bug the live check found, see below).

**Transfers (brief 4).** `FileTo` and `Upload` share `queue`: `prepare` reads
`TransferOptions` (strict object; `[]` and unknown keys are refused), then for
every path: absolute (a leading `~/` is expanded, nothing else in the
environment is), not under `/proc`, `/sys` or `/dev`, a regular file (a
directory gets a named refusal), owned by the caller's uid, not raw without
`confirmRaw`, not over 500 MB without `confirmLarge`. `existing` lists the
destination (a directory read, `dbxcli ls`, or `rclone lsjson`), `name_for`
refuses a case-only twin even with `overwrite`, and otherwise numbers the name
` (2)`, ` (3)` … Then a job id (`j-N`) is returned **before** the copy starts
and the copy runs as a task: Dropbox is a chunked async file copy into the
synced folder (copy only, source untouched), rclone is `rclone copyto … --stats
1s --stats-one-line --stats-log-level NOTICE` with its stats lines parsed into
`JobProgress`, dbxcli is `dbxcli put`. `JobProgress` is
`{job, done, total, bytes, totalBytes, file}`; `JobDone` is
`{job, ok, files:[{from,to,ok,error?}], error}` and names **every** file that
was asked for, including the ones that failed. Progress is throttled to 150 ms.
`Upload` takes `gdrive:Shared/results`, `dropbox:Research/x` or a bare
`Research/x` (Dropbox); an absolute local path is refused — that is `FileTo`.

Directories are **refused**, as the brief allows. A folder should work later by
copying each file with exactly these rules (each still needs its own size/format
confirmation), keeping the relative layout under the subdirectory, reporting
every file in `JobDone`, and deleting nothing on either side; that extension
point is the doc comment on `transfer::run`.

**Links (brief 5).** `ShareLink` locates the path (inside the Dropbox folder,
inside a mounted remote, or a `remote:path` spec), then `dropbox sharelink` or
`rclone link`, and refuses anything that is not an http(s) URL. `Reveal` calls
`org.freedesktop.FileManager1.ShowItems` through `dbus-send` with a percent-
encoded `file://` URI, and falls back to `xdg-open` of the parent folder; a
remote path has nothing local to show and is refused.

**Caller checks (brief 6).** `SetProject`, `FileTo`, `Upload` and `ShareLink`
call `crate::caller::allowed` and map a failure to
`org.coucou.Error.Refused`; `Status`, `Projects`, `Recent` and `Reveal` are not
caller-checked, as the contract's XML says.

**Contract shape deviations, all additive or internal.** (a) `dbxcli` is not a
Status row: it has no status command (DESIGN §6.5 lists its status as "n/a") and
this build has no `dbxcli`-only path; it is the Dropbox transfer fallback when
the client is installed but `~/Dropbox` is not. So `Provider.kind` is
`dropbox | rclone`. (b) An unmounted remote whose `rclone about` times out stays
`unmounted` with `free`/`total` absent, instead of becoming `error`: the mount
table is the fact, space is advisory (seen on this machine, below). (c)
`JobDone.files` entries carry `ok` and sometimes `error` beside `from`/`to`;
readers ignore unknown JSON fields.

## Rules mapped to tests

| Rule | Test |
|---|---|
| copy only, never move or delete | `storage::tests::file_to_copies_into_the_project_folder_and_leaves_the_source`, `transfer::tests::a_local_copy_reports_bytes_and_leaves_the_source_alone` |
| no case-only name collisions | `transfer::tests::a_taken_name_gets_a_number_and_a_case_twin_is_refused`, `storage::tests::an_existing_name_is_numbered_and_a_case_twin_is_refused` |
| over 500 MB needs `confirmLarge` | `transfer::tests::a_file_over_500mb_needs_a_confirmation` |
| raw formats need `confirmRaw` | `transfer::tests::raw_formats_are_the_documented_ones`, `storage::tests::the_guardrails_refuse_before_a_job_exists` |
| unique names unless `overwrite` | `transfer::tests::a_taken_name_gets_a_number_and_a_case_twin_is_refused`, `storage::tests::an_existing_name_is_numbered_and_a_case_twin_is_refused` |
| regular files the user owns; `/proc`, `/sys`, devices, directories refused | `transfer::tests::the_guardrails_apply_before_a_job_exists`, `transfer::tests::only_the_users_own_files_are_sent`, `storage::tests::the_guardrails_refuse_before_a_job_exists` |
| every file reported in `JobDone` | `storage::tests::file_to_copies_into_the_project_folder_and_leaves_the_source`, `storage::tests::a_failed_upload_is_a_job_done_with_an_error` |
| `JobProgress` bytes from `--stats` | `transfer::tests::rclone_stats_lines_give_bytes`, `storage::tests::upload_to_a_remote_runs_copyto_and_reports_its_stats` |
| dbxcli put, and its listing | `transfer::tests::a_dropbox_with_no_synced_folder_goes_through_dbxcli` |
| rclone copyto destination and args | `storage::tests::upload_to_a_remote_runs_copyto_and_reports_its_stats` |
| Dropbox copy, `Upload` to Dropbox | `storage::tests::file_to_copies_into_the_project_folder_and_leaves_the_source`, `storage::tests::upload_to_dropbox_takes_a_provider_path` |
| TransferOptions parsing | `transfer::tests::options_are_the_contracts_object_and_nothing_else` |
| Dropbox states (`uptodate`, `syncing`, `paused`, `stopped`, `missing`, `error`) | `providers::tests::dropbox_status_lines_become_states`, `storage::tests::a_missing_tool_is_missing_and_not_a_failure`, `storage::tests::a_failing_client_is_error_and_a_paused_one_is_paused`, `storage::tests::status_reports_the_dropbox_client_and_a_mounted_remote` |
| rclone remotes, about, mount from units and `/proc/mounts` | `providers::tests::remotes_are_names_without_a_colon`, `providers::tests::about_needs_free_and_total_and_a_sane_total`, `providers::tests::a_unit_names_the_mount_point_even_while_unmounted`, `providers::tests::proc_mounts_are_read_with_their_escapes`, `storage::tests::an_unmounted_remote_still_knows_where_it_would_be_mounted`, `storage::tests::status_reports_the_dropbox_client_and_a_mounted_remote` |
| status cache and 60 s freshness | `providers::tests::a_status_cache_is_fresh_only_after_a_read` |
| project id / folders / cloud-path / provider validation | `projects::tests::ids_and_cloud_paths_follow_the_rules`, `projects::tests::set_refuses_a_project_whose_shape_or_folder_is_wrong`, `storage::tests::a_project_naming_a_provider_this_machine_does_not_have_is_refused` |
| register atomic, 0600, replace by id, lenient read | `projects::tests::the_file_is_private_and_round_trips`, `projects::tests::a_project_is_replaced_by_id_not_appended`, `projects::tests::a_hand_edited_entry_that_is_unusable_is_dropped_alone` |
| seeding from `lab-projects.json`, once, read-only | `projects::tests::seeding_writes_the_old_register_once_and_only_when_there_is_one`, `projects::tests::the_old_registers_label_is_also_its_workspace` |
| `project_for`: folder beats label, longest folder wins | `projects::tests::a_folder_match_beats_a_label_and_the_longest_folder_wins`, `projects::tests::an_empty_register_matches_nothing`, `storage::tests::a_project_is_validated_saved_and_matched_to_a_folder` |
| Recent: depth, hidden dirs, count bound, order, mtimes | `recent::tests::walking_stops_at_the_depth_and_hidden_directories`, `recent::tests::walking_honours_its_count_bound`, `recent::tests::the_newest_come_first_and_ties_break_on_the_path`, `recent::tests::mtimes_are_rfc3339_so_the_order_is_lexical` |
| Recent: `synced` from filestatus | `recent::tests::a_filestatus_answer_is_matched_to_each_file_in_order`, `storage::tests::recent_lists_the_newest_files_with_their_sync_state` |
| Recent: rclone lsjson and the 60 s cache | `storage::tests::an_unmounted_remote_is_listed_once_and_cached` |
| Recent: limit bounds, unknown project | `recent::tests::the_limit_is_bounded`, `storage::tests::recent_lists_the_newest_files_with_their_sync_state` |
| ShareLink: Dropbox, rclone, refusals | `links::tests::a_path_is_read_as_dropbox_mount_or_remote`, `storage::tests::share_link_uses_the_client_that_owns_the_file` |
| Reveal: FileManager1, URI escaping, fallback, remote refused | `links::tests::a_file_uri_escapes_everything_but_unreserved_bytes`, `storage::tests::reveal_asks_the_file_manager_and_falls_back_to_the_folder` |
| caller checks accept the UI and refuse another program, by name | `storage::tests::the_bus_surface_answers_and_refuses_a_caller` |
| the interface is exactly the frozen XML; errors under `org.coucou.Error.*` | `iface::tests::the_interface_matches_the_frozen_xml`, `iface::tests::the_errors_are_under_the_daemons_name` |

## How it was tested

All Rust commands go through `linux/kde/build-daemon.sh`; tests that write files
run with a throwaway `HOME` (the README recipe, with `CARGO_HOME` and
`RUSTUP_HOME` as fixed paths), and anything that claims a bus name runs under
`dbus-run-session`.

1. Build, with the two-line `main.rs` change applied temporarily so the module
   is compiled:
   `linux/kde/build-daemon.sh build -p coucoud` — clean; the only warnings are
   two pre-existing unused imports in `core/src/platform/linux.rs`.
2. The whole suite, throwaway home, no bus flags:
   `HOME=$T … linux/kde/build-daemon.sh test -p coucoud`
   → **244 passed, 0 failed, 1 ignored** (the ignored one is the live check).
3. The storage package on a private bus:
   `… COUCOUD_TEST_BUS=1 dbus-run-session -- linux/kde/build-daemon.sh test -p
   coucoud storage::`
   → **63 passed, 0 failed, 1 ignored**, including
   `the_bus_surface_answers_and_refuses_a_caller` (Projects/Status/Recent answer;
   SetProject accepted from the allow-listed test binary; the same call refused
   as `org.coucou.Error.Refused` once the binary leaves the allow-list — the
   daemon's own log line in the run says `caller: refused Storage1.SetProject`).
4. The whole suite with `COUCOUD_TEST_BUS=1` under `dbus-run-session` is **not**
   green, and this is not storage: `dbus::tests::companion_and_settings_say_the_companion_is_not_running`
   and `companion::tests::status_reports_null_for_what_the_other_modules_do_not_expose`
   fail because `companion::tests::a_hook_event_on_a_private_bus_produces_a_reaction`
   starts the companion in the same process and its `CURRENT` is a `OnceLock`.
   Each passes on its own. Run the bus packages' tests separately, as their
   reports already do.

## The live read-only check

`COUCOU_LIVE_STORAGE=1 linux/kde/build-daemon.sh test -p coucoud live_read_only
-- --ignored --nocapture` (the real home, no throwaway, no write; states and
counts only):

```
live storage: 2 providers
  provider kind=dropbox state=uptodate mounted=false space=false
  provider kind=rclone state=unmounted mounted=true space=true
live storage: 0 projects
live storage: 5 recent files
  recent synced=true
  recent synced=true
  recent synced=true
  recent synced=true
  recent synced=true
```

Dropbox is `uptodate`; `gdrive:` is unmounted with its configured mount path and
space figures from `rclone about`. There is no project register on this machine,
so `Recent` walked the Dropbox root itself (the check's fallback) and the newest
five files all report `synced=true`. In an earlier run `rclone about` exceeded
6 s and `space=false`; the state was still `unmounted` — that is the observed
reason for the precedence rule under "Contract shape deviations". This check
caught the relative-`filestatus` bug: the first run said `synced=false` for every
file because `dropbox filestatus` resolves a relative path against the daemon's
cwd, not the Dropbox folder; absolute paths fixed it.

No live transfer, no live share link, and no live `Reveal` was performed; those
stay with the coordinator and the user, as the brief says.

## What is not done, and what does not work

- **The daemon does not serve Storage1 until `main.rs` is changed** (Requests
  item 1). Everything above was measured with that change applied and then
  reverted; in the tree as delivered the module is not compiled.
- `CONTRACT` in `main.rs` is still `"1.0"`. Storage1 alone is not 1.1 (Chat1 and
  Voice1 are also missing); bumping it belongs to whoever merges the three.
- **Directories cannot be sent** (refused with a message). The intended design
  is in `transfer.rs`'s module comment.
- **`JobDone` is not persisted and jobs cannot be cancelled or resumed.** A
  daemon restart loses a running job (the destination keeps whatever had been
  copied); a file whose copy did not finish is reported as failed, never as
  done.
- The **dbxcli destination is only reachable** when the `dropbox` client is
  installed but `~/Dropbox` is absent, and it is tested at the transfer level,
  not end to end through `FileTo` (a project needs a provider row, which needs
  either the folder or an installed client).
- `Recent` over **many projects is sequential**: one CLI call per unmounted
  rclone folder, cached 60 s afterwards. A `Recent ""` with ten remotes can take
  a while the first time.
- The **register is not watched for outside edits**: `Storage` reads it once,
  `project_for` re-reads at most every 30 s. Only `SetProject` is expected to
  write it.
- `Status`'s `free`/`total` for an rclone remote can be **absent** when `rclone
  about` is slow (6 s limit). The state is still right.
- No **`Services1`/`Lab1`** work, no Dolphin service menu (DESIGN 6.5 lists it as
  UI work), no "send to a session" (that is the herdr package's `DropPane`).

## Requests for files I do not own

1. **`kde/daemon/src/main.rs`** — compile the module and serve the interface.
   Exact diff (verified by building and testing with it applied):

   ```diff
   --- a/kde/daemon/src/main.rs
   +++ b/kde/daemon/src/main.rs
   @@ -9,6 +9,7 @@ mod dbus;
    mod harnesses;
    mod herdr;
    mod registry;
   +mod storage;

    use std::sync::Arc;

   @@ -25,6 +26,7 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
        herdr::start(registry.clone(), &conn).await?;
        approvals::start(registry.clone(), &conn).await?;
        harnesses::start(&conn).await?;
   +    storage::start(&conn).await?;
        // After approvals (it listens to Approvals1), before the name is claimed.
        companion::start(registry.clone(), &conn).await?;
        dbus::claim_name(&conn).await?;
   ```

2. **`kde/daemon/src/approvals/timefmt.rs`** (owner: approvals) — make it
   `pub(crate)` so storage can use `rfc3339` instead of the 56-line copy in
   `storage/time.rs`, or hoist it to the crate root. Purely a de-duplication;
   the copy is tested and harmless.

3. **`kde/daemon/src/registry.rs`** (owner: herdr/registry) — two small
   integrations this package exists to make possible:
   - `SessionsSnapshot.projects` is hard-coded to `[]`. It can now be filled
     with `storage::current().map(|s| s.projects()).unwrap_or_default()`.
   - A session's `project` can be set with
     `storage::project_for(&cwd, &workspace_label)` (a free function, 30 s
     cached), which is the signature the brief asked for.
   Neither is a diff I may make; both are additive.
