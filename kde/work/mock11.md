# Work package "mock 1.1": Chat1, Storage1, Voice1 in the mock

## You own
`kde/mock/` only (main checkout). Plus your report.

## Build
Extend `kde/mock/coucoud-mock.py` to serve the three 1.1 interfaces from their
XML (`kde/dbus/org.coucou.{Chat1,Storage1,Voice1}.xml`) with synthetic data in
the fixture, and `ContractVersion` `1.1`:
- Chat: three models (one unavailable with a `why`), `Send` streams a canned
  answer word by word as `Delta` over ~2 s then `Done`; `--chat-fail` makes
  every turn `Failed`; `Stop` works; history kept in memory.
- Storage: Dropbox `uptodate`, Google Drive `unmounted`, two projects with
  cloud targets, ten recent files; `FileTo`/`Upload` run a fake job with
  `JobProgress` ticks and `JobDone`, applying the TransferOptions refusals
  (case collision, >500 MB without confirmLarge using a fake size, raw
  extensions without confirmRaw); `ShareLink` returns a fake URL.
- Voice: Hex `running`; `StartDictation` → state recording, `StopDictation`
  after it → transcribing for 1 s → result (`chars` only; for `chat` targets
  start a chat turn); meetings list of three.
Add scenarios `chat`, `storage`, `voice` that exercise them. Keep every
existing test passing and add tests for the new interfaces in `test_mock.py`.

## Done when
`dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py` passes and
`kde/mock/README.md` documents the new scenarios.
