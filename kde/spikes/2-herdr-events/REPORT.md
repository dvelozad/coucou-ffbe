# Spike 2 — herdr socket API: following every session without polling

herdr 0.9.5, protocol 22, local socket `$HERDR_SOCKET_PATH`
(`~/.config/herdr/herdr.sock`), server/client compatible (`herdr status`).
All experiments ran on this machine, 3 Dec 2026, while four workspaces and
several agents (claude, codex, opencode) were live.

Everything was read-only: `session.snapshot`, `events.subscribe`, `events.wait`
(one error probe), `pane.process_info`, `herdr api schema`, `herdr api
snapshot`, `herdr agent list`, `herdr machine list`. Three `ping` requests were
sent while testing whether a connection serves more than one request (no side
effects). Nothing was written to a pane, no layout changed, herdr was never
restarted.

Privacy: every pane title, cwd, path, command line and machine label below is
replaced by `<redacted>`. Only ids (`w4:p1`, …), event types, statuses and
counts are reproduced.

---

## 1. Wire protocol — what actually works

**Observed.** The socket is a Unix stream socket carrying one JSON object per
line. The request form is exactly as documented:

```json
{"id": "1", "method": "session.snapshot", "params": {}}
```

Reply:

```json
{"id": "1", "result": {"type": "session_snapshot", "snapshot": {…}}}
```

Errors come back as `{"id": …, "error": {"code": …, "message": …}}`; the
socket is closed in both cases.

### 1.1 One request per connection (the main surprise)

A second request on the same connection always fails. Measured three ways
(`probe2.py`):

```
ping then ping:      reply "1" -> second send: BrokenPipeError(32)
snapshot then ping:  reply "1" -> send: BrokenPipeError(32)
ping then snapshot:  reply "1" -> send: BrokenPipeError(32)
```

So a *streaming* connection is not a duplex channel: it is one `events.subscribe`
request, `subscription_started`, then a push-only stream. Every other request
(snapshot, `agent list`, `events.wait`) needs its own short-lived connection.

**Inference.** The daemon's herdr client must be built around "one request per
connection"; connections are cheap (see §6), so this is not a performance
problem, only a design constraint.

### 1.2 Subscribe request and push envelopes

```json
{"id":"sub","method":"events.subscribe",
 "params":{"subscriptions":[{"type":"pane.updated"},
                            {"type":"pane.agent_status_changed","pane_id":"w4:p1"}]}}
→ {"id":"sub","result":{"type":"subscription_started"}}
```

Push frames carry **no `id`**. Two different envelope flavours arrive on the
same socket:

```json
{"event":"pane.agent_status_changed",
 "data":{"pane_id":"w4:p1","workspace_id":"w4","agent":"claude","agent_status":"done"}}

{"event":"pane_focused",
 "data":{"type":"pane_focused","pane_id":"w4:p8","workspace_id":"w4"}}
```

Surprises worth writing down for the implementer:

- **Two naming conventions.** Subscription names are dotted
  (`pane.agent_status_changed`, `pane.updated`); the `event` field of the
  general envelope is underscored (`pane_agent_status_changed`, `pane_focused`)
  and its `data` repeats `type` in underscored form. Subscription events (the
  three `pane.*` stream types) use the dotted name in `event` and have **no**
  `data.type`. A client must switch on `event` correctly in both shapes.
- **The schema's event list is wider than the subscription list.** `EventKind`
  has 26 types including `pane_output_changed`, which cannot be subscribed to;
  `Subscription` has 27 variants, three of which are the streaming ones.
- `pane.agent_status_changed` needs `pane_id`; `agent_status` is an optional
  filter. `events.wait` for a status change needs `agent_status` too
  (`invalid_request: missing field agent_status` without it).
- An unknown subscription type fails the **whole** request:
  `invalid_request: unknown variant … expected one of workspace.created, …`.
- A pane id that is not in the session fails the whole request:
  `pane_not_found: pane w9:pZ not found`. One stale pane id therefore kills the
  entire subscription set — the reconnect path must handle exactly this race.
- `events.subscribe` with an empty list is accepted (`subscription_started`).
- Size is not a constraint: 5 000 entries (295 KB request) was accepted in
  378 ms; 1 000 entries in 75 ms.
- No idle timeout was observed: a subscription with no events stayed open for
  300 s without traffic and needed no heartbeat.

### 1.3 Snapshot shape (values redacted)

Top-level keys of `result.snapshot`: `version`, `protocol`, `workspaces`,
`tabs`, `panes`, `layouts`, `agents`, `focused_workspace_id`, `focused_tab_id`,
`focused_pane_id`.

| object | fields |
|---|---|
| workspaces[] | `workspace_id, number, label*, focused, pane_count, tab_count, active_tab_id, agent_status` |
| tabs[] | `tab_id, workspace_id, number, label*, focused, pane_count, agent_status` |
| panes[] | `pane_id, terminal_id, workspace_id, tab_id, focused, cwd*, foreground_cwd*, label*, agent, agent_status, agent_session{source,agent,kind,value}, scroll{offset_from_bottom,max_offset_from_bottom,viewport_rows}, revision, title*, terminal_title*, terminal_title_stripped*` |
| agents[] | the pane fields that matter plus `name` (only when set), `state_change_seq`, `revision`, sometimes `completion_seq`, `interactive_ready`, `screen_detection_skipped` |
| layouts[] | `workspace_id, tab_id, zoomed, area{x,y,width,height}, focused_pane_id, panes[{pane_id,focused,rect}], splits` |

\* redacted. A snapshot is 11.5 KB for this session and takes ~1 ms over the
socket (`herdr api snapshot` is the CLI form, same shape under
`result.snapshot`).

`protocol: 22` and `version: "0.9.5"` are inside every snapshot, so the version
check needs no extra request. `ping` additionally returns
`capabilities{live_handoff, detached_server_daemon, endpoint_protocol_generation,
health_check, ssh_agent_registration, surface_interest}` in 0.4 ms.

---

## 2. How to learn about **every** agent status change

### 2.1 A global subscription is not enough

`pane.updated` is a global subscription and its payload contains the pane's
`agent_status`, so it looks sufficient. It is not.

Two clean global-only runs (18 global subscriptions, no per-pane ones), each
with a parallel 2-second `herdr agent list` reference:

| run | window | reference status changes | delivered by `pane.updated` | `pane_updated` frames at all |
|---|---|---|---|---|
| round 1, global phase (`run-global`, 0–660 s) | 11.0 min | 2 | **0** | 0 |
| round 2 (`run2-global`) | 20.0 min | 3 | **0** | 0 |

All five changes were delivered to the per-pane subscription stream of the
same wall-clock window, so the changes existed and were event-worthy — the
global subscription simply does not report them.

**Inference.** `pane.updated` fires on pane-content changes (title, cwd, agent
exit), not on agent status transitions. Where it does fire near a status change
it is coincidence: in one calibration window `pane_updated` followed a
`blocked → idle → working` sequence with the right status 0.7 s later, because
the agent was also rewriting its terminal title. In the two long runs
`pane_updated` never once carried a status that differed from the last one the
watcher already knew — its only frames near a status change were three repeats
of an unchanged `idle` during one agent exit. Do not build status on it.

### 2.2 Per-pane subscriptions, all in one request

A single `events.subscribe` request can carry the globals **and** one
`pane.agent_status_changed` per pane:

```json
{"subscriptions":[
  {"type":"pane.created"},{"type":"pane.closed"},{"type":"pane.updated"},
  {"type":"pane.focused"},{"type":"pane.exited"},{"type":"pane.agent_detected"},
  {"type":"tab.created"},{"type":"tab.closed"},{"type":"workspace.created"},
  {"type":"layout.updated"},
  {"type":"pane.agent_status_changed","pane_id":"w3:p1"},
  {"type":"pane.agent_status_changed","pane_id":"w2:p4"}
]}
```

Subscribe for **every pane in the snapshot, including panes with no agent**.
Subscribing to an existing pane that currently has no agent is accepted (two
empty-shell panes were in the list of every run without error), which is what
*should* make a later agent start in that pane visible without reconnecting;
that last step was not observed end to end (no agent started in an empty pane
during a watched window), so it is inference, not evidence.

### 2.3 Comparison against the 2-second reference

Two independent runs. In round 2 each watcher ran its own 2 s `herdr agent
list` poll in the same process. In round 1 the reference poll ran in the sibling
`run-global` process (same script, started 1 s earlier, same window) because the
`run-full` process was deliberately left poll-free to measure the pure event
cost; its poll file was supplied to the analyzer with `--ref`. Delay = (first
poll that shows the new state) − (event timestamp); it is bounded below by the
poll, so a value between 0 and 2 s with a median near 1 s means the event
arrived essentially at the change.

| run | mode | window | ref changes | matched | missed | delay |
|---|---|---|---|---|---|---|
| `run-full` (round 1) | globals + per-pane | 22.0 min | 7 | **7** | **0** | +0.71 … +1.84 s, median +1.27 |
| `run2-full` (round 2) | globals + per-pane | 20.0 min | 3 | **3** | **0** | +0.68 … +1.76 s, median +1.05 |

Total: **10 of 10** reference status changes reported, zero missed, in 42
minutes of run across two 20+ minute windows.

The four runs, exactly as executed (each in this folder):

```sh
/usr/bin/python3 watch.py --out run-full    --mode full   --poll 0 --seconds 1320 --reconnect-at 660
/usr/bin/python3 watch.py --out run-global  --mode global --poll 1 --seconds 1320 --reconnect-at 660
/usr/bin/python3 watch.py --out run2-full   --mode full   --poll 1 --seconds 1200 --reconnect-at 600
/usr/bin/python3 watch.py --out run2-global --mode global --poll 1 --seconds 1200 --reconnect-at 600
/usr/bin/python3 analyze.py run2-global run2-full          # and: analyze.py run-full --ref run-global
```

The single event the polls never confirm is a real one the poll cannot see:
`w4:pA idle → unknown`, the agent exiting. `herdr agent list` simply stops
listing the pane, whereas the event stream says `unknown` (with
`pane_agent_detected {released: true}`). A daemon should treat that as "agent
gone", not as a status change.

Verbatim excerpt of one run's analysis (`analyze.py run2-full`):

```
reference transitions (2 s poll): 3
-- per-pane pane.agent_status_changed only: event transitions=3 matched=3 missed=0 event-only=0
   delay (first poll showing the state - event): n=3 min=+0.681s median=+1.050s p90=+1.050s max=+1.764s
```

### 2.4 A nuance the comparison hides: `done` vs `idle`

`done → idle` can happen with no agent activity: the TUI marking a finished
turn as seen. In `run-full`, `w4:p1 done → idle` at `…296.563` came 16 ms after
`pane_focused w4:p8` (a tab switch). A daemon must not read `done → idle` as
"started working again"; only `working`/`blocked` mean activity.

---

## 3. Adding and dropping subscriptions on a live connection

**No.** Because the server closes the connection after the single request
(§1.1), a second `events.subscribe` on a live stream is refused by the kernel:

```
second events.subscribe on the same socket -> ConnectionResetError(104)
plain session.snapshot on the event socket -> BrokenPipeError(32)
```

Consequences:

- To cover a **new pane** you must open a new subscription connection (with the
  new pane in the list) and close the old one — there is no way to add one
  entry to a running stream.
- A new *agent* in an existing pane should need no reconnect, because that pane
  was already subscribed (inference: the per-pane stream is the same whether or
  not the pane holds an agent at subscribe time; not observed end to end).
- A closed pane needs no action until the next rebuild; its subscription simply
  stops producing. Trying to rebuild with a `pane_id` that has meanwhile closed
  fails the whole request with `pane_not_found`, so the rebuild must be based
  on a fresh snapshot (and retried once without the lost pane if it races).
- The gap can be made zero: build the replacement connection first, wait for
  `subscription_started`, then close the old one.

---

## 4. Remote machines

`herdr machine list --json` shows two enabled saved profiles (labels redacted
here). Forwarding works, once each:

| machine | `--machine <label> api snapshot` | snapshot |
|---|---|---|
| A | **1.40 s** | protocol 22, 0.9.5, 22 workspaces / 50 tabs / 54 panes / 34 agents, 63.8 KB |
| B | **0.50 s** | protocol 22, 0.9.5, 6 workspaces / 8 tabs / 13 panes / 6 agents, 13.0 KB |

Same protocol, same version, same snapshot keys as local.

**Forwarded client sockets** (`/tmp/herdr-ssh-21009-<machine-id>.sock`, one per
profile) are **not** a transparent JSON-line endpoint:

- `session.snapshot` on the socket: no reply within 20 s, twice (once per
  socket).
- `events.subscribe` on the socket: connection accepted, zero bytes and zero
  pushes in 60 s, twice.

**Inference.** The client's per-machine sockets speak the client's own private
framing (the `herdr status` output distinguishes `protocol` from
`private_protocol` and `endpoint_protocol_generation`), not the public API. A
third-party watcher cannot use them without reverse-engineering that handshake,
which this spike did not attempt.

**Remote events: not available through the documented surface.** The CLI
exposes only `herdr api snapshot` and `herdr api schema`; there is no
`--machine api events.subscribe`. With the forwarded sockets silent, a remote
status feed was **not obtained**. `--machine api snapshot` polling works and
costs 0.5–1.4 s per call, so a remote machine can only be served by a slower
snapshot loop today (undetermined whether a newer herdr exposes remote events).

---

## 5. Harness-variant detection

Three independent sources are visible to a watcher, all read-only:

1. **`snapshot.panes[].agent`** — herdr's own label (`claude`, `codex`,
   `opencode`, …). Coarse. `snapshot.agents[].name` exists only when the agent
   was started with `agent start --name` (3 of the 8 live agents here; absent
   otherwise).
2. **`pane.process_info`** — `foreground_process_group_id`, `shell_pid`, and
   `foreground_processes[]` each with `pid`, `name`, `argv`, `cmdline`, `cwd`.
   That is the real command line of the agent, including wrapper arguments:
   `claude --resume <id>`, `opencode <args>`, extra MCP child processes
   (`argv_count` 2 vs 3 distinguishes two opencode invocations here).
3. **`/proc/<pid>/environ`** — readable for **every** foreground agent process
   in every pane (same user, no setuid, no hardening). 61 variables for an
   agent process, 24–25 for a shell.

Comparing panes that herdr labels identically (three `opencode` panes, three
`claude` panes): the environment **name sets were identical** (61 names); only
pane-specific values differed (`HERDR_PANE_ID`, `HERDR_TAB_ID`,
`HERDR_WORKSPACE_ID`, `PWD`, `GPG_TTY`, `_P9K_*`). So:

- A wrapper that exports a distinguishing variable (the `fcc` gateway case,
  `ANTHROPIC_BASE_URL`-style routing, a model override) is detectable: the
  variable name appears in `/proc/<pid>/environ` even when the exe and the herdr
  label are unchanged. A variant that only changes a *value* of an existing
  variable is equally detectable by comparing values.
- What is **not** possible is naming the variant from herdr alone: herdr
  reports the same `agent` for both. The daemon has to carry a small mapping
  (env name/value → variant label), or read `agent.explain`.
- `agent.explain` returns herdr's own decision: `manifest_source`,
  `manifest_version`, `matched_rule{id,priority,region,state}`, `state`,
  `visible_blocker`, `visible_idle`, `screen_detection_skipped`, and the list of
  `evaluated_rules` with regexes and a **`region_preview` containing screen
  text**. That preview is the user's screen and must never be logged.
- Environment values are secrets (API keys, tokens). The daemon may read them
  to classify a variant but must never persist, log or transmit them; record
  variable *names* and a boolean "differs", as this spike did.

One more thing this makes possible: a pane's foreground process tells you if an
agent is a wrapper at all (`argv[0]` basename vs the label), which is exactly
the case herdr cannot express.

---

## 6. Cost, reconnects and protocol changes

Cost, measured over the two 20-minute runs:

| quantity | value |
|---|---|
| event stream only, no poll (`run-full` round 1, 22 min) | **0.129 s CPU** total (≈0.01 % of one core) |
| watcher + its own 2 s reference poll (`run2-full`, 20 min) | 0.98 s self + 2.13 s children CPU |
| bytes received by the event stream (20 min, incl. one reconnect) | **2 380 B** (≈7 KB/h) |
| bytes sent (two subscribe requests) | 2 308 B |
| connect → `subscription_started` | 0.1–0.2 ms |
| same cost with polling: `herdr agent list` every 2 s | 774 B/call, 6.7 ms/call incl. spawn, **1.77 MB / 20 min ≈ 5.3 MB/h** |
| snapshot (needed once per connect) | 11.5 KB, ~1 ms |

So the event stream costs roughly **three orders of magnitude less** than a
2-second poll and is idle-CPU at rest.

**Reconnect (own connection only; server never touched).** Four reconnects
(two per long run). Each closed the stream, reopened, re-snapshotted and
resubscribed:

- blind window close → subscription active: **0.209 s** (round 2; round 1's
  6.0 s was a deliberate pause in my test code, not the protocol);
- state after the new snapshot identical to the state before, every time
  (`"state consistent=True"`, `diff={}`);
- no reference transition fell inside a reconnect window, so no change was lost
  in practice. In production, a resubscribe-then-close rebuild makes the gap
  zero.

A naive detail worth keeping: `socket.close()` from another thread does not wake
a blocking `recv` promptly (one leaked reader survived ~380 s and then raised
`EBADF`); call `shutdown()` before `close()`.

**Protocol version.** `herdr status` reports protocol 22 for client and server
and a separate `endpoint_protocol_generation: 1`; both are also in `ping` and in
every snapshot. A daemon should compare `snapshot.protocol` (no extra request)
against the constant it was built for and refuse politely on mismatch instead
of guessing — the schema does evolve (`schema_version: 1` in the schema dump),
and `pane_output_changed` already exists as an event that cannot be subscribed
to.

---

## 7. Verdict on the pass condition

> *A single connection (or a stated small number of them) reports every local
> agent status change seen by the 2-second reference poll during a 20-minute
> run, with no polling of its own.*

**Met**, with one stated qualification.

- With globals **plus one `pane.agent_status_changed` per pane in a single
  `events.subscribe`**, the watcher reported **10 of 10** status changes seen by
  the 2-second reference across 42 minutes (two runs of 22 and 20 minutes),
  with zero misses. The one extra event (agent exit → `unknown`) is one the poll
  cannot represent.
- One connection is enough **for a fixed pane set**. Because subscriptions
  cannot be added to a live connection, a pane appearing or closing forces a
  rebuild on a new connection. The robust shape is therefore **two
  connections**: one stable global/topology connection that is never rebuilt,
  and one status connection that is rebuilt from a fresh snapshot when the pane
  set changes (built before the old one is closed, so no change is missed).
  Both are within "a stated small number".
- No polling is done by the watcher; the 2 s `herdr agent list` was the
  reference only. `pane.updated` alone is **not** sufficient (0 of 5 changes
  over 31 minutes of global-only observation).

Limits of the evidence, stated plainly:

- 10 reference changes is a small sample, and 8 of them are one Claude pane
  cycling `working ↔ done ↔ idle`. Panes that are `blocked` (approval dialogs)
  were seen only outside the comparison windows, so `blocked` coverage rests on
  the same mechanism, not on a counted instance.
- No pane was created or closed during either run, so "subscribe for a new pane
  on a new connection" is reasoned from the one-request-per-connection finding,
  not observed end to end. A live agent starting in a pane that was empty at
  subscribe time was likewise not observed (subscribing to such a pane is
  accepted).
- `pane.agent_status_changed` may coalesce very short transitions
  (`working → blocked → working` inside one detection cycle); the 2 s poll
  cannot reveal this either, so it is not established by this spike.
- One watcher bug: in round 1 the reconnect reset the mode, so `run-global`
  silently switched to full subscriptions at 11 min. Its clean global-only
  phase is the first 11 min (0/2); its post-11-min events are per-pane events
  and were excluded from the global-only verdict above. Round 2 (`run2-global`,
  20 min, 0/3) is the clean global-only run. The analyzer also briefly
  mis-seeded the post-reconnect state, which made one delivered event look
  missed in `run-global`; the raw events show it was delivered.

---

## 8. Recommended daemon design for the herdr client *(judgement, not measurement)*

1. **Connection A — topology, permanent.** `events.subscribe` with the global
   types only (`pane.created|closed|exited|moved|focused|updated|agent_detected`,
   `tab.*`, `workspace.*`, `layout.updated`). Never rebuilt; it tells the daemon
   when the pane set changed and carries focus/title/cwd updates for the UI.
2. **Connection B — status, rebuildable.** `events.subscribe` with one
   `pane.agent_status_changed` per pane *from a fresh snapshot* (all panes,
   agents or not). On `pane.created`/`pane.closed`: snapshot → open B′ → wait
   for `subscription_started` → close B. Zero-gap, and `pane_not_found` on the
   race is retried once against the newer snapshot.
3. **Start-up:** one snapshot (11 KB) gives the pane/tab/workspace tree, the
   initial statuses and `protocol`. Compare `protocol` with the supported
   constant and degrade to a slow `herdr api snapshot` loop (or to the CLI) if
   the socket is missing; refuse politely on a protocol mismatch, with a
   visible reason, rather than half-working.
4. **Event handling:** de-duplicate by `(pane_id, agent_status)` against the
   last known status. `unknown` + `pane_agent_detected{released:true}` = agent
   gone. `done`→`idle` is "seen", not "working". `pane.updated` is used for
   titles/cwd, never as the status source.
5. **Reconnect:** on EOF/error, exponential backoff 0.5 s → 10 s, then
   snapshot + resubscribe; never `herdr server stop`/`reload-config`. Use
   `shutdown()` before `close()`.
6. **Remote machines:** keep them on `herdr --machine <label> api snapshot` on
   their own slow timer (0.5–1.4 s per call), cache the result, and never let
   one slow machine delay the local list. Do not attempt the
   `/tmp/herdr-ssh-*.sock` sockets; they are not the public protocol. Treat
   remote event streaming as unavailable until a future herdr documents it.
7. **Variant detection:** herdr's `agent` label plus `pane.process_info`
   (`argv`) plus, when needed, `/proc/<pid>/environ` compared against a small
   name/value→variant map. Persist names and classifications only, never values.
8. **Budget:** ~7 KB/h of socket traffic and ~0.01 % CPU for the whole local
   session tree; a snapshot per reconnect. No polling.

---

## Files in this folder

| file | what it is |
|---|---|
| `watch.py` | the watcher: `--mode global|full`, own 2 s reference poll, reconnect test, cost counters. Writes `events.jsonl`, `polls.jsonl`, `summary.json`, `watch.log` |
| `analyze.py` | reference vs events: counts, misses, event-only, delay distribution, reconnect |
| `probe1.py` | snapshot shape + first push dump |
| `probe2.py` | one request per connection |
| `probe3.py` | subscribe with globals + per-pane status |
| `probe4.py` | `events.wait` requirements (`agent_status` mandatory for a status wait) |
| `probe5_subscriptions.py` | add a second subscription live; idle-stream lifetime |
| `probe6_remote_sockets.py` | `/tmp/herdr-ssh-*.sock` once each |
| `probe7_variants.py` | argv/exe + `/proc/<pid>/environ` variable names |
| `probe8_variants.py` | same-label pane comparison, env equality only |
| `probe9_errors.py` | `pane_not_found`, unknown type, filter, subscribe latency |
| `probe10_size.py` | subscription list size limit |
| `run-full/`, `run2-full/`, `run-global/`, `run2-global/`, `run-cal/` | the runs' raw `events.jsonl`, `polls.jsonl`, `watch.log`, `summary.json` (events already redacted by the watcher) |
| `schema.json` | `herdr api schema --json` (protocol 22) |
| `remote_A_redacted.json`, `remote_B_redacted.json` | the two remote `api snapshot` replies, all titles/paths/labels replaced by `<redacted>`; machine labels are not reproduced |
