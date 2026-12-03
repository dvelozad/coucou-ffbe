# Spike 2: is herdr's socket API enough to follow every session without polling?

Read `../README.md` first (the rules), then `docs/kde/DESIGN.md` section 5.5.

## Background

herdr (a terminal multiplexer for coding agents; this session runs inside it)
exposes a JSON API on a Unix socket: `$HERDR_SOCKET_PATH`
(`~/.config/herdr/herdr.sock`). One JSON object per line:
`{"id": "<string>", "method": "<name>", "params": {…}}`; replies are
`{"id", "result": {…}}` or `{"id", "error": {…}}`. `herdr api schema --json`
prints the full schema; `herdr api snapshot` is the CLI form of
`session.snapshot`. Read `~/.claude/skills/herdr/SKILL.md` for the concepts.

From the schema (not yet tested live): `events.subscribe` with
`params.subscriptions: [{type: …}]` starts a stream; global types include
`pane.created|closed|updated|focused|moved|exited`, `pane.agent_detected`,
`tab.*`, `workspace.*`, `layout.updated`; `pane.agent_status_changed` appears
to need a `pane_id` per subscription.

Today's software polls three CLI commands every 5 seconds. We want one
connection that pushes changes.

## Task

Write a small watcher (Python with only the standard library, run with
`/usr/bin/python3`, or Rust) in this folder that:

1. Connects to the socket, calls `session.snapshot`, and records the shape of
   the result (field names per object; **values redacted** for titles, labels,
   cwd, any path).
2. Subscribes to events and appends every received envelope to `events.jsonl`
   as: timestamp, event type, ids, status fields. Redact titles and paths.
3. Works out, by experiment, how to learn about **agent status changes for all
   panes**: is a global subscription enough (does `pane.updated` fire when an
   agent goes idle → working → blocked → done?), or must the watcher add a
   `pane.agent_status_changed` subscription per pane as panes appear, and
   remove it as they close? Can subscriptions be added on a live connection, or
   does each need its own connection?
4. Runs for at least 20 minutes while agents on this machine are working
   (several are, including the one running you), then compares: every status
   change the watcher saw, against a parallel 2-second sample of
   `herdr agent list` taken by the same script (the reference). Report missed
   changes, spurious ones, and the delay distribution between the event and
   the first poll that shows the new state.
5. Measures cost: CPU time of the watcher over the run, and bytes received.
6. Tests reconnect **without touching the server**: close your own connection
   and reconnect; is state consistent after a new snapshot? (Never run
   `herdr server stop` or `reload-config`.)

Allowed herdr calls, all read-only: `session.snapshot`, `events.subscribe`,
`events.wait`, `agent.explain`, `server.agent_manifests`, `integration.list`,
the `list`/`get` methods, `pane.process_info`, and the CLI commands
`herdr api schema`, `herdr api snapshot`, `herdr * list`, `herdr * get`,
`herdr pane process-info`, `herdr machine list`. Nothing that writes to a pane
or changes layout.

Remote machines (two are saved; see `herdr machine list --json`): try **once
each**: `herdr --machine <label> api snapshot`. Record whether it works and how
long it takes. Then look for the client's per-machine forwarding sockets
(`/tmp/herdr-ssh-*.sock`) and test, once, whether one of them answers
`session.snapshot` and `events.subscribe` with the same protocol. If a machine
is unreachable, record that and move on; do not retry, do not run
`herdr machine reconnect`.

Also determine from the snapshot and `pane process-info` whether a watcher can
tell **which harness variant** runs in a pane when herdr labels two variants
the same (for example the same agent started through a wrapper that sets an
environment variable): what argv/exe is visible, and is `/proc/<pid>/environ`
of the foreground process readable by the same user? Report variable **names**
found, never values.

## What the report must answer

1. The exact request and envelope formats that worked (with redacted
   examples), and any schema surprises.
2. The subscription strategy that catches every status change, with the
   evidence from the comparison run (counts, misses, delays).
3. Whether per-pane subscriptions can be added and dropped on one connection.
4. Remote machines: what works (CLI forwarding, forwarded sockets, events),
   with timings.
5. Harness-variant detection: what is visible.
6. Cost numbers, and how a production client should handle reconnects and a
   protocol version change (`herdr status` shows protocol 22).
7. A short recommended design for the daemon's herdr client, labelled as your
   judgement.

## Pass condition

A single connection (or a stated small number of them) reports every local
agent status change seen by the 2-second reference poll during a 20-minute run,
with no polling of its own. The remote answer is known either way.
