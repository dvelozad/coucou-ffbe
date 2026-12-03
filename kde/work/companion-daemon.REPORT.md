# companion-daemon — report

Brief: `kde/work/companion-daemon.md`. Worktree: `$HOME/coucou-wt/companion`
(branch `p2-companion`). Nothing committed; `main.rs` is untouched in the final
tree — the two lines it needs are under **Requests** below, and they must be
applied for the tree to build (I applied them locally to build, test and run the
gate, then restored the file byte for byte; `git diff -- kde/daemon/src/main.rs`
is empty).

## What was built

Seven files, all new except `dbus.rs`:

| File | What it holds |
|---|---|
| `kde/daemon/src/companion/mod.rs` | `Companion`: the object `Daemon1` serves. Owns the registry watcher, the debouncing reaction task, the sleep ticker, the Mission Control refresh, the per-session unit assignment written through `Update::Edit`, the settings store handle, `Companion()` and `Status`'s extra fields. |
| `companion/state.rs` | Pure: `overall(pending, sessions) -> Overall` with the priority blocked > error > working > done-unseen > idle; `asleep(now, last, min)`; the resting `mood` named as `logic.js`'s `moodFor` names it. |
| `companion/reactions.rs` | Pure: the nine contract moods, `transition(old, new, blockedOn)` (greet / alert / annoyed / happy), `outcome_mood(allow/deny/expired)`, and `Debounce`: one fixed 200 ms window per burst, most urgent mood wins. |
| `companion/units.rs` | The exact port of `windows/src/mochi/units.ts`: `unit_tiers`, `unit_hash` (UTF-16 code units, mod 2³²), `assign_units` (kept units, party first, deterministic start index, repeats when short). Tests pin the numbers `lab.js`/`units.ts` produce for the same fixtures. |
| `companion/mission.rs` | `MissionControl` trait + `Http` (through `coucou_core::net`, 4 s timeout, 2 MiB read cap, loopback first then the configured addresses, curated list optional), `Catalogue` (tiers, party API, unit names, `leader` resolution) and the in-test `Fixture`. |
| `companion/settings.rs` | `Settings` (the five keys), lenient reading of a hand-edited `kde.json`, strict validated merge, atomic write (temp file in the same directory, then rename, 0600), `SettingsStore`. |
| `kde/daemon/src/dbus.rs` | Rewritten: `Daemon1` with `Status`, `ContractVersion`, `GetSettings`, `SetSettings`, `SettingsChanged`, `Companion`, `Reaction`; `org.coucou.Error.*` errors; an introspection test against the frozen XML. |

### Behaviour as built

- **Overall state** (`Companion().state`): `blocked` (a waiting request, or any
  session in `blocked`, including `blockedOn: terminal`) > `error` > `working` >
  `done` and unseen > `idle`. `mood` is the loop mood (`alert`, `annoyed`,
  `happy`, `sleep`, else `""`). `asleep` after `asleepAfterMin` minutes in which
  the state stayed `idle` (so a done-but-unseen session keeps it awake) and
  nothing touched the registry or the approval queue.
- **Reactions** (`Reaction(mood)`), debounced into one per 200 ms window:
  a new session `greet`; a finish `happy`; an error `annoyed`; a card
  (`blockedOn` approval/question) `alert`; `Resolved` allow `love`, deny `gulp`,
  expired `dizzy`; `terminal`/`answered`/`gone` nothing; falling asleep `sleep`,
  waking `wake`. (`expired` is covered at the unit level only: reaching it over
  the bus takes the queue's own 108 s deadline.) Two sources feed it: the
  registry broadcast (`Change::Changed`, compared with the last state seen per
  session) and the daemon's own
  `Approvals1.Requested`/`Resolved`, read from a `MessageStream` whose match rule
  is sender = this connection's unique name + interface `org.coucou.Approvals1`
  (no edit to `approvals/`). A request and its blocked transition collapse into
  one `alert`.
- **Units**: keys are session ids (`local/<harness>/<native>`), values are Camp
  sprite directories, written into `Session.unit` through `Update::Edit` only
  when they change (the registry turns an identical edit into no signal). A
  session keeps its unit for its life in this run; a unit whose art disappears
  from the tiers is replaced, and a session that ends gives its unit back without
  moving anyone else. Mission Control is read at start and every 10 minutes, and
  again immediately when `missionControl` is changed; a failure keeps the last
  good party (sessions keep their units).
- **The companion itself**: `companion` `""` → `u206003007` (Mog),
  `"u100008806"` → the classic Moogle, `"leader"` → Mission Control's active
  party leader (falls back to Mog when the party is not known yet), anything else
  must be a sprite directory (`[A-Za-z0-9_-]{1,40}`) or it is refused by
  `SetSettings` and falls back to Mog when it came from the file. The name comes
  from the party API's `members[].name` when it names that directory, else "Mog" /
  "Moogle" / `""`.
- **`Status`**: `version`, `contract`, `started`, `herdr`, `relay`, `presenters`,
  `hex`. See "What does not work": three of those are null.

### Settings file

`$XDG_CONFIG_HOME/coucou/kde.json`, else `$HOME/.config/coucou/kde.json`, else
memory only (a test). Created by the first successful `SetSettings`, never by a
read. It is not upstream's `settings.json`: on this machine `~/.config/coucou/`
already holds the Tauri build's `settings.json` and `update.json`, and `kde.json`
appears beside them without either being read or touched.

| Key | Type | Range | Default |
|---|---|---|---|
| `companion` | string | `""`, `"leader"`, or `[A-Za-z0-9_-]{1,40}` | `""` |
| `sounds` | bool | | `true` |
| `missionControl` | array of strings | ≤ 8 http(s) base URLs, canonicalised (`127.0.0.1:8811` → `http://127.0.0.1:8811`, a pasted `/api` suffix removed) | `["http://127.0.0.1:8811"]` |
| `asleepAfterMin` | integer | 0–1440, 0 = never sleep | `10` |
| `cardTimeoutHint` | integer | 0–3600 seconds | `108` |

`SetSettings` validates the whole object first (a good key followed by a bad one
changes nothing), refuses unknown keys (`org.coucou.Error.Invalid`, message
`key not settable: …`), writes then answers with the whole settings object, and
emits `SettingsChanged` after the write. It is caller-checked
(`crate::caller::allowed`); a refusal is `org.coucou.Error.Refused`.
`cardTimeoutHint` is a hint for the UI only: the daemon's own card deadline is
`Timings::decision` (108 s) in `approvals/queue.rs`, which is not mine.

## How it was tested

All with `linux/kde/build-daemon.sh` and the system compiler.

1. Whole suite, ordinary run:

   ```
   linux/kde/build-daemon.sh test -p coucoud
   → test result: ok. 147 passed; 0 failed; 0 ignored
   ```

   Same with the README's throwaway home (`HOME`, `XDG_CONFIG_HOME`,
   `XDG_DATA_HOME`, `XDG_RUNTIME_DIR` under `mktemp -d`): 147 passed. Only
   pre-existing warnings remain (`coucou-core`'s unused imports in
   `platform/linux.rs`, `herdr::client::at` never used); my files add none.

2. New tests, by area (all in the same binary):

   - `state`: priority order, a waiting request blocking, `blockedOn: terminal`,
     seen vs unseen done, gone ignored, the ten-minute/zero-minute sleep
     arithmetic and a backwards clock, the resting moods.
   - `reactions`: transitions only on change, cards vs hand-back, the three
     outcomes with a face, the others quiet, burst collapsing, the deadline not
     sliding, mood names vs the contract list.
   - `units`: the TypeScript fixtures (`unitTiers` with `"u1"`, `"leader"` and the
     Moogle; `unitHash` = 111447811 / 111507390 / 1333588253; and the four
     `assignUnits` rounds of `windows/tests/units.test.mjs` pinned value by value
     against `lab.js`), kept units across comings and goings, stale units
     replaced, only real directories accepted.
   - `settings`: defaults with no file, no file created by a read, atomic write
     and 0600, a second store reading what the first wrote, seventeen refused
     inputs (unknown key, wrong type, path traversal, `file://`, nine addresses,
     a float, out of range, empty object, a string, an array), a refused key not applying
     the good ones before it, canonicalisation, a hand-edited file, a corrupt
     file, memory-only mode.
   - `mission`: first address that answers wins and the others are not asked, a
     dead loopback falls through to the tailnet address, no answer at all, the
     leader from the party and the Mog fallback, names, the companion not being
     its own session's unit.
   - `companion` (through the real watcher, debounce task and timer):
     greet/happy/annoyed/alert per transition, a burst being one reaction, the
     state priority, sleep and wake, a quiet unseen finish staying awake,
     `asleepAfterMin: 0`, units reaching the registry and `Companion().units`,
     the party going down keeping the last good list, `"leader"` / Moogle / Mog
     naming, the companion never being a session's unit, `status_extra`, the five
     settings keys, a refused setting leaving the old one.
   - `dbus`: the served interface equals `kde/dbus/org.coucou.Daemon1.xml` (and
     serves nothing extra), the error names, `Status` without a companion,
     `Companion`/`GetSettings` answering `Unavailable` before the companion runs.

3. **The gate, on a private bus.** One test does the end-to-end check; it returns
   immediately unless `COUCOUD_TEST_BUS=1`, because it claims a bus name and
   binds the relay socket. Command (also in "Reproduce"):

   ```
   T=$(mktemp -d); mkdir -p "$T/run"; chmod 700 "$T/run"
   dbus-run-session -- env COUCOUD_TEST_BUS=1 COUCOUD_BUS_NAME=org.coucou.Test \
     HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
     XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
     linux/kde/build-daemon.sh test -p coucoud -- --test-threads=1 a_hook_event_on_a_private_bus
   → test result: ok. 1 passed
   ```

   It asserts: `GetSettings` (defaults), `Companion` (idle, Mog, units object),
   `Status` (contract), then over the relay socket with synthetic payloads:
   `SessionStart` → `Reaction greet`; `Stop` → `happy`; `Companion().state` =
   `done` with mood `happy`; `RegisterPresenter` (allowed through
   `COUCOUD_ALLOW_EXE`, the test binary) → `PermissionRequest` → `alert` →
   `Shown` → (700 ms, past the 600 ms click guard) `Decide allow` → `love` and
   the relay's one line `allow`; `SetSettings {"sounds":false}` → the file on disk
   and `SettingsChanged` carrying the same JSON; `SetSettings {"theme":"dark"}` →
   `org.coucou.Error.Invalid`. `--test-threads=1` because the test sets process
   environment variables.

4. **The real binary**, with the `main.rs` lines applied, built with
   `build-daemon.sh build -p coucoud` and run inside `dbus-run-session` with
   `COUCOUD_BUS_NAME=org.coucou.Test`, a throwaway `XDG_RUNTIME_DIR`/`HOME`, and
   `gdbus` as the client:

   - `Daemon1.Status` → `{"version":"0.1.0","contract":"1.0","started":…,
     "herdr":{"connected":null,"protocol":null,"machines":[]},
     "relay":{"listening":null},"presenters":null,"hex":{"running":false}}`.
   - `Daemon1.GetSettings` → `{"companion":"","sounds":true,
     "missionControl":["http://127.0.0.1:8811"],"asleepAfterMin":10,
     "cardTimeoutHint":108}`.
   - `Daemon1.Companion` → `{"state":"idle","mood":"","asleep":false,
     "companion":{"dir":"u206003007","name":"Mog"},"units":{}}`, and after hook
     events state/mood/units follow the registry.
   - `Properties.Get ContractVersion` → `'1.0'`.
   - `SessionStart` then `Stop` over the relay socket → `Reaction ('greet',)`,
     then `('happy',)` on `gdbus monitor`; the session's `Changed` carried its
     `unit`.
   - `SetSettings` from `gdbus` → `org.coucou.Error.Refused: caller` and no file
     written, which is the caller check working (gdbus is in `NEVER`).
   - Mission Control was up on this machine, so the units came from the real
     party; the local herdr server was up too, so the daemon also learned the
     sessions already running. Nothing about either is reproduced here.

   The daemon only read from herdr (`session.snapshot`, `events.subscribe`) and
   Mission Control (`GET /api/party`, `/static/companion/party.json`); it wrote
   nothing outside its throwaway runtime and configuration directories, installed
   no hook, and claimed only `org.coucou.Test`.

## Reproduce

```sh
# build + unit tests (no bus, no network)
linux/kde/build-daemon.sh test -p coucoud

# the bus gate (after applying the main.rs diff below)
T=$(mktemp -d); mkdir -p "$T/run"; chmod 700 "$T/run"
dbus-run-session -- env COUCOUD_TEST_BUS=1 COUCOUD_BUS_NAME=org.coucou.Test \
  HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup \
  linux/kde/build-daemon.sh test -p coucoud -- --test-threads=1 a_hook_event_on_a_private_bus
```

## Requests for files I do not own

### 1. `kde/daemon/src/main.rs` — required, two lines

```diff
--- a/kde/daemon/src/main.rs
+++ b/kde/daemon/src/main.rs
@@ -4,6 +4,7 @@
 
 mod approvals;
 mod caller;
+mod companion;
 mod dbus;
 mod herdr;
 mod registry;
@@ -22,6 +23,7 @@ async fn main() -> Result<(), Box<dyn std::error::Error>> {
     caller::init(&conn);
     herdr::start(registry.clone(), &conn).await?;
     approvals::start(registry.clone(), &conn).await?;
+    companion::start(registry.clone(), &conn).await?;
     dbus::claim_name(&conn).await?;
     let name = std::env::var("COUCOUD_BUS_NAME").unwrap_or_else(|_| BUS_NAME.to_string());
     eprintln!("coucoud {} (contract {CONTRACT}) on {name}", env!("CARGO_PKG_VERSION"));
```

`companion::start` must run after `approvals::start` (it subscribes to
`Approvals1` signals) and before `claim_name` (so `Companion`/`GetSettings` can
answer the moment the name appears). Until this is applied, `crate::companion`
does not exist and the daemon does not compile.

### 2. `approvals/`: `presenters` and `relay.listening` for `Status`

`Status` reports `presenters: null` and `relay.listening: null` because
`approvals/` exposes neither. Exact diffs, all additive:

```diff
--- a/kde/daemon/src/approvals/queue.rs
+++ b/kde/daemon/src/approvals/queue.rs
@@ -424,6 +424,17 @@ impl Queue {
     #[cfg(test)]
     pub fn presenter_alive(&self, now: Now) -> bool {
         alive(&self.lock(), now.mono, self.timings.heartbeat)
     }
 
+    /// How many surfaces can show a card now, for `Daemon1.Status`.
+    pub fn live_presenters(&self, now: Now) -> usize {
+        let inner = self.lock();
+        inner
+            .presenters
+            .values()
+            .filter(|p| now.mono.saturating_duration_since(p.seen) <= self.timings.heartbeat)
+            .count()
+    }
+
     /// The contract's pending array, for `Pending` and for `Snapshot`.
     pub fn pending(&self) -> Vec<Value> {
```

```diff
--- a/kde/daemon/src/approvals/relay.rs
+++ b/kde/daemon/src/approvals/relay.rs
@@ -5,6 +5,7 @@
 use std::io;
 use std::os::unix::fs::PermissionsExt;
 use std::path::{Path, PathBuf};
+use std::sync::atomic::{AtomicBool, Ordering};
 use std::sync::Arc;
 use std::time::Duration;
@@ -64,8 +65,18 @@ pub fn bind(path: &Path) -> io::Result<UnixListener> {
     Ok(listener)
 }
 
+/// Whether the relay socket is served now, for `Daemon1.Status`.
+static LISTENING: AtomicBool = AtomicBool::new(false);
+
+pub fn listening() -> bool {
+    LISTENING.load(Ordering::Relaxed)
+}
+
 pub async fn run(app: Arc<Approvals>, path: PathBuf) {
     let listener = match bind(&path) {
-        Ok(listener) => listener,
+        Ok(listener) => {
+            LISTENING.store(true, Ordering::Relaxed);
+            listener
+        }
         Err(err) => {
             eprintln!("approvals: cannot serve the relay socket: {}", err.kind());
             return;
```

```diff
--- a/kde/daemon/src/approvals/mod.rs
+++ b/kde/daemon/src/approvals/mod.rs
@@ -55,6 +55,15 @@
 const RECORDED: usize = 256;
 
+/// The running queue, so a bus adapter that needs a figure can ask for it
+/// (`Daemon1.Status` wants the presenter count). Set once by `start`.
+static CURRENT: std::sync::OnceLock<Arc<Approvals>> = std::sync::OnceLock::new();
+
+pub fn current() -> Option<Arc<Approvals>> {
+    CURRENT.get().cloned()
+}
+
 pub struct Approvals {
@@ -227,6 +236,16 @@ impl Approvals {
     pub(crate) async fn register(&self, surface: &str) -> String {
         self.queue.register(Now::now(), surface)
     }
+
+    /// How many surfaces can show a card now (`Daemon1.Status`).
+    pub fn presenters(&self) -> usize {
+        self.queue.live_presenters(Now::now())
+    }
+
+    /// Whether the relay socket is being served (`Daemon1.Status`).
+    pub fn relay_listening(&self) -> bool {
+        relay::listening()
+    }
```

```diff
--- a/kde/daemon/src/approvals/mod.rs
+++ b/kde/daemon/src/approvals/mod.rs
@@ -407,6 +407,7 @@ pub async fn start(registry: Arc<Registry>, conn: &zbus::Connection) -> zbus::Result<()> {
     let emitter = SignalEmitter::new(conn, crate::OBJECT_PATH)?;
     let app = Arc::new(Approvals::with_emitter(registry, Timings::default(), emitter));
+    let _ = CURRENT.set(app.clone());
     conn.object_server()
```

Then `status_extra` in `companion/mod.rs` gains those two figures (my side, once
the above lands):

```rust
let approvals = crate::approvals::current();
json!({
    "herdr": { "connected": Value::Null, "protocol": Value::Null, "machines": machines },
    "relay": { "listening": approvals.as_ref().map(|a| a.relay_listening()) },
    "presenters": approvals.as_ref().map(|a| a.presenters()),
    "hex": { "running": false },
})
```

### 3. `herdr/`: `connected` and `protocol` (sketch — the link's owner should place it)

`Status` reports `herdr.connected: null` and `herdr.protocol: null`; the machine
list does come from the registry. `herdr/link.rs` holds the two connections and
the protocol check (`PROTOCOL`, `End::Refused`), so it is the only place that
knows:

```rust
// kde/daemon/src/herdr/link.rs
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
static CONNECTED: AtomicBool = AtomicBool::new(false);
static SEEN_PROTOCOL: AtomicU32 = AtomicU32::new(0); // 0: not known yet

pub fn connected() -> bool { CONNECTED.load(Ordering::Relaxed) }
pub fn protocol() -> Option<u32> { Some(SEEN_PROTOCOL.load(Ordering::Relaxed)).filter(|p| *p != 0) }
```

set `CONNECTED` true and `SEEN_PROTOCOL` to the snapshot's protocol in
`local_once` once connection A is streaming, and false in every error arm and on
return. I did not write this one out as a diff: where exactly the stream counts
as "connected" (after the first snapshot, or after `events.subscribe` answers) is
a judgement call for whoever wrote the two-connection link, and a wrong placement
would report a healthy herdr as down.

## What does not work, or works with a caveat

- **`Status` is honest but thin**: `herdr.connected`, `herdr.protocol`,
  `relay.listening` and `presenters` are null until the accessors above land.
  `herdr.machines` is filled from the registry. `hex.running` is always `false`:
  this daemon does not run or talk to Hex yet, so there is nothing to read.
- **`main.rs` is not patched in this tree** (rule 1). The branch does not build
  until request 1 is applied; everything above was built and run with it applied,
  and the file was then restored exactly (`git diff` clean).
- **The first snapshot greets once**: a daemon that starts beside sessions that
  are already running sees each of them as "new" and emits one `greet` (the
  debounce makes it one). Intended — the character says hello to what is there —
  but worth knowing when reading the log.
- **A unit is not carried across a rename**: when a provisional `pane:<id>`
  session becomes a native id (`Update::Rename`), the assignment is dropped and
  the session is dressed again, possibly as another Camp member. The window is
  short and the loss is cosmetic; carrying it over would need a `Rename`-aware
  hook in the registry, which is not mine.
- **Assignments live in memory**: a daemon restart reassigns from the hash (the
  same set of sessions usually reproduces the same units, because the rule is
  deterministic, but a different set can shift a later session's unit).
- **`cardTimeoutHint` and `sounds` are stored and returned, nothing more**: the
  card deadline and sound playback belong to the UI and to
  `approvals/queue.rs` (not mine). `asleepAfterMin` and everything unit- and
  character-related are live.
- **No `Companion1` interface** (`State`, `Units`, `Poke`, `SetCompanion` in
  DESIGN.md 5.6): the frozen contract only has `Daemon1.Companion`/`Reaction` and
  the brief asked for those. `Poke`/`SetCompanion` will need a new interface
  version, i.e. a contract decision, not a change here.
- **Unit order for non-ASCII session ids**: `assign_units` sorts ids with Rust's
  byte order where the TypeScript sorts UTF-16 code units. Session ids are
  machine / harness / native id and are ASCII in practice (harness ids are
  `[a-z0-9-]` by validation), and the hash itself matches exactly
  (`encode_utf16`), so this can only matter for an id with characters outside the
  basic plane.
- **Stacked moods are lost by design**: within one 200 ms window only the most
  urgent mood is shown (`alert` > `gulp` > `love` > `annoyed` > `dizzy` >
  `happy` > `greet` > `wake` > `sleep`). A burst of four finishes is one `happy`.
- **`Reaction` is emitted from the companion's own `SignalEmitter`** created in
  `start` (as `approvals/` does); if the bus connection is replaced the emitter
  goes with it, and the daemon would have to restart. The same is true of
  `approvals/` today.
