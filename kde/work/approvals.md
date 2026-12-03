# Work package "approvals": the relay socket, the queue, org.coucou.Approvals1

## You own
`kde/daemon/src/approvals/` (any files inside). Nothing else.

## Context
Read `kde/spikes/4-approvals/REPORT.md`, `kde/dbus/CONTRACT.md` (Approvals1,
Request, ClickEvidence, "Behaviour the contract promises"), and upstream's
relay: `windows/hook/src/main.rs`, `reply.rs`, `normalize.rs` (the agent side,
reused unchanged) and `windows/src-tauri/src/pipe.rs` (the app side). The relay
writes one JSON line per event to `$XDG_RUNTIME_DIR/coucou.sock`; for a
permission request it waits for one line: `allow`, `deny`, or a JSON answer for
a question; silence (connection closed) means "ask in the terminal".

Decide whether to reuse upstream's `pipe.rs` through `coucou-core` (it emits a
`hook` event on the shim's bus and keeps its own pending map; see
`kde/shim/src/lib.rs`) or to write the server natively in this module. Either
is acceptable; explain the choice in your report. Reuse means the relay's
protocol stays upstream's automatically.

## Build
1. **Relay server**: listen on `$XDG_RUNTIME_DIR/coucou.sock` (0600, same-uid
   peers only, like upstream). Every event becomes a registry update: a
   Session keyed by `local/<harness>/<session_id>`, harness from
   `coucou_agent` (`fcc-claude`, `claude-desktop`, …) else `coucou_kind`/the
   relay's `--agent`, else `claude`; `pane` from `herdr_pane` when present;
   steps from tool events (tool name plus a short, single-line summary of the
   input: command, file path), state working/idle/done/error from the event
   kinds (`Stop` → done, `StopFailure` → error, `SessionEnd` → remove unless
   herdr still holds it), source "hook". Never store prompt text or file
   contents beyond the one-line step.
2. **Queue**: each PermissionRequest (and question) becomes a Request (contract
   shape), the session goes `blocked` with `blockedOn` approval/question, and
   `Requested` is emitted. Rules, all tested:
   - no presenter alive → close the relay connection at once (terminal asks),
     `Resolved(id,"terminal","")`;
   - presenters alive but no `Shown` within 800 ms → same;
   - after `Shown`, wait up to 108 s for `Decide`/`Answer`/`HandBack`; expiry →
     `Resolved(id,"expired","")`;
   - relay connection closed by the agent (answered in its terminal) →
     `Resolved(id,"gone","terminal")`;
   - first resolution wins; later calls return `false`; `Resolved` exactly once.
3. **Presenters**: `RegisterPresenter` → random token; alive while it sends
   `Heartbeat` within 5 s; `UnregisterPresenter`.
4. **org.coucou.Approvals1** (`approvals/iface.rs`), registered in `start()`.
   `Decide` refuses a decision arriving less than 600 ms after the request's
   `Shown`. Log every decision (request id, outcome, surface, pointer, delay)
   to the daemon log, never the command text. Leave the caller check as a single
   function `caller_allowed(&header) -> bool` returning true, with a TODO.
5. **Registry pending list**: keep `Update::Pending` in sync so `Snapshot`
   carries `pending`.

## Tests
Unit tests for every rule above with a fake relay client (a Unix socket in a
throwaway `XDG_RUNTIME_DIR`). One end-to-end test that runs the real
`coucou-hook` binary (build it from `windows/hook` with the same script, or use
`~/.local/bin/coucou-hook` read-only) against your server in a throwaway
runtime dir, feeding it a synthetic PermissionRequest on stdin, and checks the
printed decision for allow, deny, and no presenter.

You may **not** start a real agent. The coordinator runs the live test with a
throwaway Claude Code session afterwards.

## Done when
`build-daemon.sh test -p coucoud` passes with the tests above, and the report
lists each contract rule with the test that proves it.
