# Work package "lab": report

Branch `wt/lab`, worktree `$HOME/coucou-wt/lab`. Nothing was committed.
**As delivered `kde/daemon/Cargo.toml`, `kde/daemon/src/main.rs` and `kde/Cargo.lock`
are unchanged**, so `kde/daemon/src/lab/` is not compiled until the two diffs
under Requests are applied — that is how everything below was built and tested,
then reverted. The third request is a note about the contract header, which the
append-only rule put out of my reach.

## What was built

| Path | Lines | What it is |
|---|---|---|
| `kde/daemon/src/lab/mod.rs` | 350 | `Lab`: the last good sections, the attention gate, the poll loop, the `Changed` gate, `start(conn)` |
| `kde/daemon/src/lab/source.rs` | 446 | The dashboard's answers → the contract's sections: cleaning, caps, ordering, and every field mapping |
| `kde/daemon/src/lab/http.rs` | 76 | One GET: no redirects, 5 s, bounded body, no proxy, configured addresses only |
| `kde/daemon/src/lab/bases.rs` | 75 | `missionControl` from the daemon's settings, through the companion that owns the file |
| `kde/daemon/src/lab/iface.rs` | 107 | `org.coucou.Lab1`: `Snapshot`, `Changed`, and the frozen-XML test |
| `kde/daemon/src/lab/time.rs` | 57 | RFC 3339 for `asOf` (the fourth copy of the helper; see Notes) |
| `kde/daemon/src/lab/tests.rs` | 538 | A tiny tokio HTTP server, the whole path, the gate, the signal, and the gated bus test |
| `kde/dbus/org.coucou.Lab1.xml` | 19 | The interface |
| `kde/dbus/CONTRACT.md` | +74 | Appended "Added in 1.7: Mission Control" only |

One dependency, already in the workspace: `reqwest` (Request 1 says why). No
`unwrap()` on anything from the socket, a file or JSON.

## What the dashboard serves (found read-only)

On this machine the first address in `missionControl` is a loopback one, and it
answered. Every check was a `curl` GET to that address: no credentials added, no
redirects followed, nothing written. The repository's pointers in the brief were
stale: `windows/src-tauri/src/lab.rs` in this tree is the **project register**
(162 lines, no HTTP), and `windows/src/lab/` does not exist. The Mission Control
client is `windows/src/hub/pages/labmail.ts` and the Plasma widget's
`linux/plasma/org.coucou.lab/contents/{ui/*.qml,code/lab.js}`; the endpoints below
come from those and from what answered.

| Endpoint | Answer | What it holds |
|---|---|---|
| `GET /api/state` | 200, ~24 KB | everything the Today card shows: `agenda`, `mail`, `jobs`, `deadlines`, `health`, `capture`, `telos`, plus `generated*` and a per-section `status` |
| `GET /api/mail?limit=60&role=inbox` | **500** ("Internal Server Error") | the mailbox the old Mail page reads; `{items:[{id, account, folder, role, subject, from, date, is_read, has_attach, snippet}]}` per `labmail.ts` |
| `GET /api/profile` | 200, 529 B | `mail_highlights` (the tones the old widget colours senders with) |
| `GET /api/party` | 200, 68 KB | the Camp party and sprite sheets — already read by `companion/mission.rs`, not this package's business |
| `GET /api/telos`, `GET /api/health` | 200 | the same goals as `state.telos`, and host health |
| `/api/goals`, `/api/jobs`, `/api/agenda`, `/api/calendar`, `/api/tasks`, `/api/deadlines`, `/api/capture` | 404 | the dashboard only exposes these through `/api/state` |

Field shapes, as served:

- `agenda[]`: `key` (a date), `label`, `events[]` with `title`, `start`/`end`
  **as "HH:MM" only**, `sort` (a full date-time), `location`, `account`,
  `all_day`.
- `mail` in `/api/state`: `items[]` with `account`, `subject`, `from`, `when`
  (a preformatted label, not a timestamp), `id`; plus `unread`, `total`,
  `hidden`, `shown`, `accounts`.
- `jobs[]`: per cluster `cluster`, `ok`, `running`, `pending`, `failed`, `names`,
  `jobs[]` with `id`, `name`, `state` (upper case), `elapsed`, `limit`, `partition`,
  `nodes`, `nnodes`, `reason`, `deps`, `cpus`, `mem`. No start time.
- `deadlines[]`: `title`, `due`, `due_label`, `days_left`, `project`.
- `telos.goals[]`: `title`, `current`, `ideal`, `progress` (an integer percent;
  `current`/`ideal` are free text, not numbers).

**Which sections exist on this machine:** all five. Mail, calendar, cluster jobs,
goals and deadlines are served; the dedicated mailbox endpoint is erroring today,
so the mail rows come from the dashboard's own summary in `/api/state` (see
below). The per-section `status` block in `/api/state` said the same.

## Behaviour, and why it is this way

**The shape.** `Snapshot()` returns `{ "reachable", "asOf", "mail", "calendar",
"jobs", "goals", "deadlines" }` as the brief gives it, with two additive parts
the dashboard serves and the old widget showed: `jobs.clusters` and the whole
`deadlines` section. The contract allows added fields, and a UI written to the
brief's four sections ignores both. `asOf` is RFC 3339 UTC.

**No section, no invention.** A section is present only when the answer held it.
`jobs` absent means "the dashboard does not serve jobs", not "zero jobs"; a
served empty list is present with `items: []`. The same rule applies inside a
section: `goals.done` is `null` rather than 0 when the dashboard gave no
percentage, `jobs.clusters[].running` is `null` rather than 0 when it gave no
count, and `deadlines.daysLeft` is `null` when it gave no days.

**Mail.** The rows come from `GET /api/mail` (an ISO `date`, `is_read`,
`account`). When that endpoint fails, as it does on this machine today, the rows
from `/api/state`'s `mail.items` are used instead: they carry no ISO time, so
`at` is `""` and the dashboard's own label travels in an extra `when`, rather
than the daemon making a timestamp up. `unread` is the dashboard's own count for
the inbox; when it gave none but gave rows, the rows are counted; when it gave
neither, the section is absent.

**Calendar.** The event's clock is joined to the day the agenda row names
("2026-12-04" + "10:00" → "2026-12-04T10:00"), because the events carry no date
of their own. A time in another shape is passed through as it came. `allDay` is
the dashboard's flag.

**Jobs.** Every cluster's jobs are flattened. The dashboard lists 88 on this
machine and the cap is 40, so the list is ordered running, pending, failed, then
the rest (cancelled and finished), each in the dashboard's own order — otherwise
all 40 that survived the cap would be pending, which is what a naive flatten did
in the first draft. `state` is lowercased to match the rest of the contract.
`since` is empty: the dashboard reports `elapsed`, not a start time, and the
daemon does not derive one from it; `elapsed` travels beside it. `jobs.clusters`
carries the per-cluster line the old Today card showed (`ok`, `running`,
`pending`, `failed`).

**Goals.** The dashboard gives a percentage (`progress`), not a count: `done` is
that percentage, `total` is 100, and `current`/`ideal` carry the two free texts
that say what it means.

**Untrusted text.** Everything from the dashboard is cleaned in `source.rs`:
every control character and whitespace run becomes one space, each string is
capped at 200 characters (ids, accounts, dates and states tighter), and each
section at 40 items (clusters at 8). Nothing is interpreted — a UI must draw the
strings as text, which the contract section says.

**Reachability.** A poll is `/api/state` from the first configured address that
answers, then `/api/mail` from that same address. `reachable` is whether the
*last* poll got an answer, so it turns false within a minute of the dashboard
going away; the last good sections and their `asOf` stay, so a UI can show them
with their age instead of an empty card. `asOf` is `null` before the first
answer.

**Polling on attention only.** `Snapshot()` records that a UI looked. A 5 s tick
asks the dashboard when somebody looked within the last 5 minutes and the last
answer is at least 60 s old (or there is none): `at most once a minute`, and no
request at all on a desktop where nobody is looking — the gate is a pure
function (`due_at`) and is unit-tested, and one integration test runs the real
loop against the test server and watches it stop. A failed poll is retried on the
minute, not on every tick.

**No redirects, nothing else leaves.** One GET at a time to a constant path, to
an address from `missionControl` only (normalised: http/https, no credentials,
loopback spelled 127.0.0.1), 5 s budget, bounded body, no proxy. The client is
built with `redirect(Policy::none())`, so a 302 is a failure and the redirected
host is never visited — the test proves it with two servers. Nothing from the
dashboard is written to a file or logged; the module logs nothing at all, not
even the address (README rule 7).

## How it was tested

Builds through `linux/kde/build-daemon.sh` with the system compiler, throwaway
home and `CARGO_HOME`/`RUSTUP_HOME` as fixed paths (README rule 4), with the two
Requests applied so the module is compiled:

1. **This package:** `… test -p coucoud lab::` → **30 passed, 0 failed** (a
   filtered run; the same filter reports the other 358 tests as filtered out).
2. **The whole suite:** `… test -p coucoud` → **387 passed, 0 failed, 1
   ignored**. The suite was 357 passed and 1 ignored before this package (the
   ignored one is the pre-existing live Claude-API test), so the 30 above are
   all of the difference. Every warning is pre-existing and outside `lab/`: the
   two unused imports in `core/src/platform/linux.rs`, and in `herdr/` one
   unused `client::at` in the test build (four unused items in the plain build);
   none from `lab/`.
3. **The bus surface on a private bus:**
   `… COUCOUD_TEST_BUS=1 dbus-run-session -- … test -p coucoud lab::`
   → **30 passed**, including `the_bus_surface_answers_and_signals_the_first_answer`
   (`Snapshot` answers `{"reachable":false,"asOf":null}`; the first answer
   arrives as `Changed`; `Snapshot` then carries the sections).
4. **A live shape check against the real dashboard** (a temporary `#[ignore]`d
   test, run once, then removed — no value printed and none kept): `reachable`
   true, `asOf` set, and all five sections with exactly the keys documented
   above; the mail rows came from the `/api/state` fallback with `when`, as
   designed. It took 0.04 s.

| Brief's requirement | Tests |
|---|---|
| The shape | `the_snapshot_has_the_contracts_shape`, `iface::tests::a_snapshot_before_any_answer_is_unreachable_and_empty` |
| Caps and cleaning | `long_text_and_many_jobs_are_capped_before_they_reach_a_ui`, `source::tests::text_is_cleaned_capped_and_never_markup`, `source::tests::every_list_keeps_at_most_forty_items` |
| An absent section | `a_section_the_dashboard_does_not_serve_is_absent`, `source::tests::a_section_that_is_not_served_is_none` |
| Unreachable keeps the last good data with its `asOf` | `an_unreachable_dashboard_keeps_the_last_good_answer_and_says_when` |
| The polling pause | `an_idle_desktop_makes_no_requests`, `the_gate_asks_only_while_a_ui_is_looking_and_then_once_a_minute` |
| At most one `Changed` a minute | `changed_is_emitted_when_the_snapshot_changes_and_at_most_once_a_minute`, `a_first_answer_after_an_empty_snapshot_is_announced` |
| No redirects to another host | `a_redirect_is_not_followed_to_another_host` |
| The 5 s timeout | `a_dashboard_that_is_too_slow_is_a_failure` (100 ms budget in the test) |
| Mail without its dedicated endpoint | `mail_falls_back_to_the_dashboards_own_list_when_the_endpoint_fails` |
| Field mappings | `source::tests::{calendar_events_are_flattened_in_order, jobs_are_flattened_active_first_and_capped, goals_are_their_own_percentage_out_of_a_hundred, deadlines_keep_negative_days_and_no_invented_ones, mail_rows_come_from_the_dedicated_endpoint_or_from_state}` |
| The contract XML | `iface::tests::the_interface_matches_the_frozen_xml` |
| The addresses | `bases::tests::{the_list_is_read_in_order_and_bounded, an_empty_list_means_no_dashboard_and_a_missing_key_means_the_default, every_address_in_use_is_non_empty}` |
| The bus | `the_bus_surface_answers_and_signals_the_first_answer` (gated) |

## What does not work / is not done

- **The module does not compile as delivered**: `kde/daemon/Cargo.toml` needs
  `reqwest` (Request 1) and `main.rs` needs the two lines (Request 2). Until
  then `lab/` is a folder of uncompiled source, exactly as `storage/` and
  `usage/` were before their own requests landed.
- **The mailbox endpoint is down on this machine** (`/api/mail` → 500), so the
  mail rows here come from the dashboard's summary: no ISO `at`, no `is_read`,
  no snippet, and the dashboard's `when` label instead. The primary path is
  exercised only against synthetic JSON, in the documented shape of
  `labmail.ts`, and will be exercised for real when the endpoint answers again.
- **`jobs.since` is always empty.** The dashboard gives `elapsed`, not a start
  time; deriving one would invent a fact. `elapsed` is carried beside it.
- **Read-only only.** The DESIGN's sketch of `Lab1` also names `MarkRead`,
  `Capture`, `DeadlineDone`, `JobHold`, `JobCancel`; none exist, by this brief.
  There is no `Mail`/`Agenda`/`Jobs`/`Deadlines` split either — one `Snapshot`.
- **Not carried from the old clients:** `/api/profile`'s `mail_highlights` (the
  priority/bulk colouring the old Mail page and widget do with regexes), the
  mail `snippet`, the mail account chips and filters (a UI's job — every row
  carries `account`), the `capture` list, `telos.focus`, and `health`. GitHub
  notifications in the Today card came from `gh api`, not the dashboard, so
  they are not here.
- **A configured but empty `missionControl` looks like a dashboard that is
  down** (`reachable: false`, `asOf: null`): the shape has no "not configured"
  field. One could be added additively.
- **The first `Snapshot` after five idle minutes is empty** (`reachable:false`,
  `asOf:null`); the poll it triggers answers within seconds and arrives as
  `Changed`. A UI that never listens for `Changed` would show "unreachable"
  until it asks again — the contract's "a UI takes a new Snapshot when it wants
  fresh data" plus `Changed` is the intended pattern.
- **Nothing about the dashboard is logged.** A failure is visible only as
  `reachable: false` on the bus; logging an address or a section's content would
  break README rule 7, and a line that says neither was not wanted yet.
- **The brief's pointer to the old client is wrong for this tree** (first
  section); the coordinator may want to correct `kde/work/lab.md` before the next
  reader follows it into the project register.

## Requests (files I do not own)

1. **`kde/daemon/Cargo.toml`** — one dependency, already in the workspace
   (`kde/Cargo.toml`'s `[workspace.dependencies]`, and `coucou-core` depends on
   it). It is what lets the client refuse a redirect; `coucou_core::net::client`
   follows up to ten, and the brief forbids following any:

   ```diff
   --- a/kde/daemon/Cargo.toml
   +++ b/kde/daemon/Cargo.toml
   @@ -16,6 +16,9 @@ serde = { workspace = true }
    serde_json = { workspace = true }
    tokio = { workspace = true }
    libc = { workspace = true }
   +# Mission Control (kde/daemon/src/lab): the client is built here so a redirect
   +# can be refused (`Policy::none()`); coucou-core already depends on it.
   +reqwest = { workspace = true }
    zbus = { version = "5", default-features = false, features = ["tokio"] }
    # The harness registry (harnesses/registry.rs). Parse only: the daemon reads
    # TOML and never writes it.
   ```

   If a dependency in the daemon's own manifest is refused, the alternative is
   to use `coucou_core::net::client` and check `response.url()`'s host against
   the configured one before reading the body — but reqwest has then already
   followed the redirect and contacted that host, which is exactly the sentence
   the brief writes in bold. `Cargo.lock` gains `reqwest` in `coucoud`'s
   dependency list; it was reverted with the rest and is regenerated by this
   line.

2. **`kde/daemon/src/main.rs`** — compile the module, serve the interface, bump
   the contract. Verified by building and running the whole suite with exactly
   this applied (`git diff` of the tree as tested):

   ```diff
   diff --git a/kde/daemon/src/main.rs b/kde/daemon/src/main.rs
   --- a/kde/daemon/src/main.rs
   +++ b/kde/daemon/src/main.rs
   @@ -10,6 +10,7 @@ mod companion;
    mod dbus;
    mod harnesses;
    mod herdr;
   +mod lab;
    mod math;
    mod registry;
    mod remote;
   @@ -21,7 +22,7 @@ mod voice;
    
    use std::sync::Arc;
    
   -pub const CONTRACT: &str = "1.6";
   +pub const CONTRACT: &str = "1.7";
    /// Overridden by COUCOUD_BUS_NAME, so tests and a second build never collide.
    pub const BUS_NAME: &str = "org.coucou.Daemon";
    pub const OBJECT_PATH: &str = "/org/coucou/Daemon";
   @@ -47,6 +48,7 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
        usage::start(&conn).await?;
        // After approvals (it listens to Approvals1), before the name is claimed.
        companion::start(registry.clone(), &conn).await?;
   +    lab::start(&conn).await?;
        voice::start(registry.clone(), &conn).await?;
        dbus::claim_name(&conn).await?;
        let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| BUS_NAME.to_string());
   ```

   `lab::start` goes after the companion because the addresses it polls are the
   companion's settings; it does not block on them (they are read at poll time).

3. **`kde/dbus/CONTRACT.md`, header only** — I appended the 1.7 section as the
   brief says; the bullet at the top that lists the interfaces (still up to the
   1.1 ones) and the `ContractVersion` sentence are an earlier part of the file
   the append-only rule forbade me to touch. The merge owner should add
   `org.coucou.Lab1` (added in 1.7) there, as the section itself notes.

## Notes for the merge

- `lab/time.rs` is the **fourth** copy of the RFC 3339 helper
  (`approvals/timefmt.rs`, `storage/time.rs`, `usage/time.rs`, now this one). All
  four say in their header that hoisting one into the crate root is a one-line
  change for whoever merges; this package only needs the writer.
- There are now two things called "lab": `coucou_core::lab` is upstream's
  **project register** (`lab-projects.json`, re-exported through `kde/core` and
  used by storage), and `crate::lab` is this package's Mission Control reader.
  They do not collide at the compiler and neither imports the other, but the
  module comments say which is which because the names are one keystroke apart.
- `source.rs` owns the section JSON shapes, so a later field is added in one
  place and the contract section is the only doc to update.
- The poll gate is a pure function with its own test, so a future change to the
  interval or the window does not need a timing-driven test.
