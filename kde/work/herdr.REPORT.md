# Work package "herdr" — report

Status: **complete for the brief's build and test items.** The local link,
the registry mapping, variant detection, the remote snapshot loops and
`org.coucou.Sessions1` are implemented in `kde/daemon/src/herdr/`; every
unit test passes and the Phase 1 gate (private bus, `busctl Snapshot`, a
status change of a scratch agent as `Changed` within 2 s) was run and passed.
Nothing outside `kde/daemon/src/herdr/` was created or edited.

No agent was started for real. The "scratch agent" in the gate is a synthetic
one made with `herdr pane report-agent` on a pane I created; `Launch`'s
starting path was exercised up to `agent start` with a deliberately invalid
kind so that no real agent was launched.

## Files built (all new unless marked)

| File | What it is |
|---|---|
| `kde/daemon/src/herdr/mod.rs` (replaced) | `start()`: registers `org.coucou.Sessions1` on the daemon object, starts the signal forwarder and the link tasks. RFC 3339 helpers (`now_iso`, `now_iso_minute`, `iso_from_secs`) without a date dependency. |
| `kde/daemon/src/herdr/client.rs` | herdr socket client: one request per connection with a 5 s timeout, `shutdown()` before close, `session.snapshot`, `events.subscribe` returning a `Subscription`, envelope parsing for **both** wire shapes (`pane.agent_status_changed` and `pane_agent_status_changed`), herdr error replies kept as a code only. |
| `kde/daemon/src/herdr/model.rs` | typedd, tolerant shapes of `session.snapshot`, panes, tabs, workspaces, `agent_session`, `process_info`; unknown fields ignored. |
| `kde/daemon/src/herdr/variant.rs` | data-driven variant table (`fcc-claude` from `CLAUDE_CONFIG_DIR` ending `/.claude-fcc`, `claude-omni`, argv0 `fcc-claude`); `/proc/<pid>/environ` reading keeps variable **names** and the values of `CLAUDE_CONFIG_DIR` only; no value is ever logged. |
| `kde/daemon/src/herdr/link.rs` | local two-connection watcher (A topology, permanent; B status, rebuilt new-before-old from a fresh snapshot), reconnect backoff 0.5 s → 10 s, `pane_not_found` retry-once, snapshot→registry mapping (sessions, rename to native id, machine/workspaces/tabs, reconcile), status mapping, remote per-profile snapshot loops. |
| `kde/daemon/src/herdr/cli.rs` | `herdr` binary discovery (`$HERDR_BIN`, `~/.local/bin/herdr`, `$PATH`), `machine list --json`, `--machine <label> api snapshot` (5 s), remote actions (10 s), `kill_on_drop`. |
| `kde/daemon/src/herdr/iface.rs` | `org.coucou.Sessions1`: `Snapshot`, `Get`, `ReadScreen`, `Focus`, `Reply`, `SendKeys`, `DropFiles`, `Launch`, `Resume`, `History`, `MarkSeen`; `Changed`/`Removed`/`TopologyChanged` from `registry.subscribe()`; `org.coucou.Error.*`; `caller_allowed(&header)` returns true with a TODO, used by every caller-checked method. |

Behaviour delivered as briefed:

- One session per pane that holds an agent: machine `local`, harness from
  herdr's label refined by `variant`, key `agent_session.value` else
  `pane:<pane id>`, `Update::Rename` when the native id appears, `pane`,
  `cwd`, terminal title (stripped form preferred), source `herdr`.
- State map: `working`→working, `blocked`→blocked with `blockedOn: terminal`
  unless an approval/question is already recorded, `done`→done with
  `seen=false`, `idle`→idle with `seen=true` (so `done → idle` is "seen", not
  activity), `unknown`+`released`→gone (hook session) or removed.
- A hook-sourced session herdr loses is kept; only the `herdr` source is
  dropped. Herdr-only sessions whose pane no longer holds an agent are removed.
- `Update::Machine` for `local` with workspaces and their tabs; a remote
  machine with its label, `remote: true`, `reachable`, `lastSeen`.
- Remote: every enabled profile from `herdr machine list --json` gets its own
  15 s loop; a slow/unreachable machine only marks its own `Machine`
  unreachable and keeps its sessions; it cannot delay the local link.
- `SendKeys` accepts only `up down left right enter esc tab y n 1-9`
  (case-insensitive input, normalised to lower case); anything else is
  `org.coucou.Error.Invalid` before a byte is written.
- `Launch` parses `LaunchRequest`, refuses non-local machines, splits in the
  requested workspace, starts the harness's kind under a valid unique name,
  then prompts; returns `""` as the contract allows until the native id is
  known. `History`/`Resume` return `org.coucou.Error.Unavailable`.

## How it was tested

Build and unit tests (throwaway home and runtime dir, as the rules require):

```sh
linux/kde/build-daemon.sh build -p coucoud
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=/home/deo/.cargo RUSTUP_HOME=/home/deo/.rustup \
  linux/kde/build-daemon.sh test -p coucoud
```

Result: **33 tests passed, 0 failed** (`cargo clippy -p coucoud` reports no
warning in `herdr/`). The tests use synthetic snapshots and envelopes only
(`w1:p1`, `/tmp/scratch`, "Scratch"): both envelope shapes, snapshot mapping,
blocked/done/idle, Rename with its Removed+Changed pair, hook-session
survival, herdr-only removal, in-place status edits, approval precedence,
released agent, rebuild request for an unknown pane, remote
unreachable-with-workspaces, launch parsing, key allow-list, name generation,
error mapping, timestamps.

Live link test (gated, prints counts only):

```sh
COUCOU_LIVE_HERDR=1 HERDR_SOCKET_PATH=/home/deo/.config/herdr/herdr.sock \
  HOME="$T" ... linux/kde/build-daemon.sh test -p coucoud live_herdr -- --nocapture
```

Result: `live herdr: 8 sessions, 1 machines` (the 8 local agent panes that
were live at that moment), no titles or ids printed.

Phase 1 gate, on a private bus (`dbus-run-session -- …`,
`COUCOUD_BUS_NAME=org.coucou.Test`, `HERDR_SOCKET_PATH` set):

- `busctl … Snapshot`: local machine `reachable: true`; **8 local sessions**
  with harnesses `claude`, `codex`, `opencode` and the states herdr reported
  (`idle`, `working`, `blocked`, `done`); remote profiles also listed.
- Scratch agent: a pane I created with `herdr pane split` in my own tab,
  then `herdr pane report-agent <pane> --source … --agent claude --state
  working`, later `--state idle`. `Changed` signals arrived **+0.1 s**
  (working) and **+13–21 ms** (idle) after the report — well inside 2 s.
- Variant detection end to end: a scratch pane split with
  `--env CLAUDE_CONFIG_DIR=/tmp/.claude-fcc`, then `report-agent … --agent
  claude`: the snapshot listed `local/fcc-claude/pane:<id>` with
  `harness: fcc-claude`, `state: working`. After `herdr pane close`, the
  session was gone. (This proves the env-value rule; no real value was read
  or logged.)
- Actions on that scratch pane: `Get`, `ReadScreen`, `Focus`, `Reply`
  (typed `echo …` + Enter), `SendKeys [enter]`, `DropFiles`, `MarkSeen` all
  returned success. `SendKeys [ctrl+c]` returned
  `org.coucou.Error.Invalid`; `Get`/`ReadScreen`/`Reply` on a missing session
  returned `org.coucou.Error.NotFound`; `History`/`Resume` returned
  `org.coucou.Error.Unavailable`.
- `Launch` with an empty workspace → `Invalid`; with `machine: "other"` →
  `Unavailable`; with an unknown harness kind → split happened, `agent start`
  failed, the herdr code was surfaced as `Unavailable`, and the leftover pane
  was closed by me.
- herdr absent (`HERDR_SOCKET_PATH` pointing at a missing file): the daemon
  stayed up and served `Snapshot`; `local` was `reachable: false`, no local
  sessions; the remote loops kept working through the CLI. The log had one
  rate-limited line, no pane data.

Cleanup: every pane I created (`w4:pC`, `w4:pD`, `w4:pE`, `w4:pF`, `w4:pG`)
was released and closed; the workspace's pane list is back to its original
five; no `coucoud` process was left running.

## What is not done, and what does not work

- **Remote actions are implemented but not exercised.** `ReadScreen`, `Focus`,
  `Reply`, `SendKeys`, `DropFiles` use `herdr --machine <label> …`; rule 5
  forbids writing to panes I did not create, and every remote pane belongs to
  the user. I did verify the CLI argument shapes I use (`pane read`,
  `pane send-text`, `pane send-keys`, `agent focus`) against a local scratch
  pane; remote behaviour is unverified. Note `herdr pane focus` is
  directional-only, so remote `Focus` uses `herdr agent focus <pane-id>`.
- **`Launch`'s success path is unverified** because it would start a real
  agent (rule 6). `worktree` and `project` are parsed past (ignored);
  `Launch.machine != "local"` is `Unavailable`.
- **`History`/`Resume`** are `Unavailable`, as the brief says.
- **Remote profiles are read once** (retried until the first successful
  `machine list`). A profile added or disabled while the daemon runs is not
  picked up; its loop would have to be restarted.
- **Remote `lastSeen` has minute precision.** Every remote snapshot changes
  `Machine.lastSeen`, and the registry signals every Machine change as
  `TopologyChanged`; second precision would make every UI take a snapshot
  every 15 s per machine. One update per minute per machine remains.
- **Focus flags in `Machine`** (`workspace.focused`, `tab.focused`) refresh on
  the next snapshot only. `pane.focused`/`tab.focused`/`workspace.focused`
  are deliberately ignored to avoid topology churn; nothing in the contract's
  session view depends on them.
- **A rebuild has the spike's small blind window**: a status change between
  the fresh snapshot and `subscription_started` (milliseconds) is not
  re-polled; the next topology event's snapshot, or the next status event,
  corrects it. The spike measured the same window at 0.209 s with no loss.
- **Variant detection** covers only the agents named in the rule table
  (`claude`); every other agent uses herdr's label. Only
  `CLAUDE_CONFIG_DIR` values are compared; the `claude-omni` and argv0 rules
  are unit-tested but no live pane used them. Remote panes are not probed
  (`/proc` is on the other machine), so a remote `fcc-claude` shows as
  `claude` with its native id — a documented limitation, not a bug in the
  mapping.
- **Protocol mismatch**: the local link logs `herdr speaks protocol N, this
  build speaks 22`, marks `local` unreachable and stops retrying (by design);
  the rest of the daemon keeps running. Remote machines with another protocol
  are marked unreachable each poll.
- **No status polling fallback**: if herdr's event stream is unavailable the
  daemon has no sessions for local panes; the spike's fallback to
  `herdr api snapshot` polling was not implemented (the brief asks for the
  socket link).
- `caller_allowed()` deliberately returns true; the real `/proc/<pid>/exe`
  check is the coordinator's to wire. Every sensitive method already routes
  through it.

## Requests for files I do not own

One cosmetic bug found while running the gate: `main.rs` prints the compiled
default bus name even when `COUCOUD_BUS_NAME` selects another one (my test
daemon said `on org.coucou.Daemon` while serving `org.coucou.Test`). Exact
diff:

```diff
--- a/kde/daemon/src/main.rs
+++ b/kde/daemon/src/main.rs
@@ -21,7 +21,10 @@
     herdr::start(registry.clone(), &conn).await?;
     approvals::start(registry.clone(), &conn).await?;
     dbus::claim_name(&conn).await?;
-    eprintln!("coucoud {} (contract {CONTRACT}) on {BUS_NAME}", env!("CARGO_PKG_VERSION"));
+    let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| BUS_NAME.to_string());
+    eprintln!("coucoud {} (contract {CONTRACT}) on {name}", env!("CARGO_PKG_VERSION"));
     tokio::signal::ctrl_c().await?;
     Ok(())
 }
```

No change to `registry.rs`, the contract, `kde/dbus/` or any other path is
needed.

## Rules

No git writes; no commit. No edits or writes outside
`kde/daemon/src/herdr/` (all test scripts and logs lived under
`/tmp/opencode/`). No hook installation, no `~/.config`/`~/.claude*`/… edits,
no `sudo`, no package installs, no systemd changes, no `plasmashell` restart,
no `herdr server …`. herdr was only read from, except on the scratch panes I
created in my own tab and closed. Reports, logs and fixtures contain no pane
text, titles, paths or environment values; the report names no machine label
and no real session id.
