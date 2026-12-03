# Work package "herdr": the herdr link and org.coucou.Sessions1

## You own
`kde/daemon/src/herdr/` (any files inside). Nothing else.

## Context
Read `kde/spikes/2-herdr-events/REPORT.md` fully, especially §1 (one request
per connection, envelopes), §2.2 (per-pane status subscriptions), §3 (rebuild
on pane changes), §5 (variants), §8 (recommended design). The registry API is
`kde/daemon/src/registry.rs` (read it; do not edit it). herdr's own concepts:
`~/.claude/skills/herdr/SKILL.md`. Schema: `kde/spikes/2-herdr-events/schema.json`.

## Build
1. **Socket client** (`herdr/client.rs`): async (tokio) one-request-per-connection
   calls to `$HERDR_SOCKET_PATH` (fall back to `~/.config/herdr/herdr.sock`),
   with a timeout; `events.subscribe` returning a stream of parsed envelopes
   (both envelope shapes); `shutdown()` before close.
2. **Local link** (`herdr/link.rs`): snapshot at start; check `protocol == 22`
   (refuse with a clear log line otherwise); connection A (topology, permanent)
   and connection B (per-pane `pane.agent_status_changed`, rebuilt new-before-old
   from a fresh snapshot when panes appear or close; retry once on
   `pane_not_found`); reconnect with backoff 0.5 s → 10 s.
3. **Mapping into the registry**: one Session per pane that holds an agent:
   machine `local`, harness from herdr's `agent` label refined by the variant
   detector (4), key = herdr's `agent_session.value` if present else
   `pane:<pane id>` (use `Update::Rename` when the native id appears), `pane`,
   `cwd`, `title` (terminal title), state mapping: working→working,
   blocked→blocked (blockedOn "terminal" unless a request says otherwise),
   done→done with `seen=false`, idle→idle, unknown with released→remove or
   `gone`. Add source "herdr". Machines: `Update::Machine` for `local` with its
   workspaces and tabs. Do not remove sessions that have the "hook" source when
   herdr loses them; just drop "herdr" from their sources.
4. **Variant detection** (`herdr/variant.rs`): from `pane.process_info` argv and
   `/proc/<pid>/environ` **variable names and only the values of an allow-list
   of variables** (`CLAUDE_CONFIG_DIR`), classify e.g. `claude` with
   `CLAUDE_CONFIG_DIR` ending in `/.claude-fcc` → harness `fcc-claude`. Keep the
   rule table small and data-driven (a const table now; the harness registry
   will replace it). Never log environment values.
5. **Remote machines**: for each enabled profile in `herdr machine list --json`,
   a loop running `herdr --machine <label> api snapshot` (CLI, 5 s timeout)
   every 15 s, mapped the same way with machine = the label; unreachable →
   `Machine{reachable:false}` and its sessions kept but marked by `lastSeen`.
   A slow machine never delays the local link.
6. **org.coucou.Sessions1** (`herdr/iface.rs`), registered in `start()` on the
   object path: `Snapshot` and `Get` read the registry; `ReadScreen`, `Focus`,
   `Reply`, `SendKeys`, `DropFiles` act through the herdr API on the session's
   pane (local machine; remote via `--machine`); `Launch` per `LaunchRequest`
   (split a pane in the requested workspace, `agent start` with the harness's
   kind, then prompt; local only for now); `History`, `Resume` return
   `org.coucou.Error.Unavailable` for now; `MarkSeen` edits the registry. The
   signals `Changed`, `Removed`, `TopologyChanged` are emitted from
   `registry.subscribe()`. Leave caller checks as a single function
   `caller_allowed(&header) -> bool` that returns true for now, with a TODO; the
   coordinator will wire the real check.
   `SendKeys` accepts only: up down left right enter esc tab y n and digits 1-9.

## Tests
Unit tests with recorded, synthetic envelopes and snapshots (no real titles or
paths). One integration test that runs only with `COUCOU_LIVE_HERDR=1`: start
the link against the real herdr, print counts only (sessions, machines), and
stop. For actions, test only on panes you create in your own tab (rule 5).

## Done when
`build-daemon.sh test -p coucoud` passes; with `dbus-run-session -- coucoud`
and `COUCOUD_BUS_NAME=org.coucou.Test` (inside that private bus), `busctl`
`Snapshot` lists the live local agents with the right harness and state, and a
status change of your own scratch agent appears as a `Changed` signal within
2 s.
