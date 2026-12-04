# Work package "approvals2" — report

Branch `wt/approvals2`, worktree `/home/deo/coucou-wt/approvals2`. Owner: the
approvals2 worker. Not committed, as asked; no git writes were made.

Everything I wrote is inside the paths the brief gives:

| File | State | What it is |
|---|---|---|
| `kde/daemon/src/approvals/rules.rs` | new, 749 lines | Allow rules: matching, the refusal checks, `~/.config/coucou/allow-rules.json` (0600, atomic), and their unit tests |
| `kde/daemon/src/approvals/queue.rs` | +263/-9 | `Kind::Plan`, `Outcome::Rule`, `Incoming.rule`, `answer_text`, `clean_answer_text`, `RequestInfo`; tests |
| `kde/daemon/src/approvals/mod.rs` | +217/-35 | Rules in `Approvals`, `DecideAlways`, `AnswerText`, `Rules`, `RemoveRule`, plan parsing, `kind: "plan"`; tests |
| `kde/daemon/src/approvals/iface.rs` | +107/-9 | The four new bus methods, their logs, `DecideAlways`'s JSON reply |
| `kde/daemon/src/approvals/tests.rs` | +188 | Socket tests: rule without a presenter, refused rule, typed answer, plan |
| `kde/dbus/org.coucou.Approvals1.xml` | +30/-2 | `DecideAlways`, `AnswerText`, `Rules`, `RemoveRule`; `rule` outcome documented |
| `kde/dbus/CONTRACT.md` | +93 (append only) | The new "Added in 1.6" section |
| `kde/mock/coucoud-mock.py` | +409/-10 | The four methods, rules, typed answers, plan, `ask`/`plan` scenarios, contract 1.6 |
| `kde/mock/test_mock.py` | +161/-3 | 6 new tests (3 bus, 3 pure) |

No dependency was added; no other file changed. `kde/Cargo.lock` is unchanged
(the newer local cargo rewrites blank lines in it on every build; I restored it
byte for byte after the last test run — the coordinator should expect this to
reappear if `cargo` is run again).

## What was built

### 1. Always allow

- **`Approvals1.DecideAlways(token, request, evidence) -> s`.** Allows the
  request exactly like `Decide("allow")` (presenter, shown card, 600 ms guard),
  then records a rule from the request that was actually allowed. The reply is
  JSON in every case:
  `{"allowed": true, "rule": Rule|null, "why": "…"}`. `allowed` is true whenever
  the click was accepted, even when no rule was made; a refused click answers
  `{"allowed": false, "rule": null, "why": "…"}` and never raises.
  The brief first writes `-> b` and then says "so make the reply `s`": the JSON
  reply it specifies is impossible on a boolean, so the method returns a string,
  as the parenthetical directs. `Decide` keeps its signature.
- **A rule** is `{ id, harness, tool, match, cwd, createdAt }`.
  - For Bash, `match` is the command's first two words; when the first word is an
    interpreter or wrapper (`bash`, `sh`, `python`, `perl`, `node`, `env`, `sudo`,
    `timeout`, …) or the command starts with `VAR=value`, it is the whole command.
  - For every other tool it is the exact command (`Edit` → the path).
  - `cwd` is the hook's project folder, trailing slash removed.
  - A request matches when harness, tool, match and cwd are all equal, **and** the
    full command still passes the refusal checks (see below).
- **Refusals**, checked both when a rule is made and on every later matching
  request: `rm`, `sudo`/`doas`/`su`, `curl`/`wget`/`ssh`,
  `git push`, `mkfs*`, `dd`, a redirection outside the project folder.
  I added two refusals the brief does not list, because the match is only a
  prefix and either would otherwise widen a rule: **any pipe** (`cargo test |
  tee /etc/passwd` under a rule for `cargo test`) and **any compound command**
  (`;`, `&&`, `||`, `&`, newlines, backticks, `$(`). Both only make rules rarer;
  they are recorded in CONTRACT.md 1.6 as deliberate.
- **Resolution**: a matching request is announced (`Requested`) and then ended at
  once with `Resolved(id, "rule", ruleId)`; the relay is told `allow`. No
  presenter and no card are needed (this happens even if a presenter is alive).
  The session goes from `blocked` to `working`. This is the one exception to
  "nothing approves without a click": the click was the rule's, every rule is
  visible in `Rules()` and removable with `RemoveRule`.
- **`Approvals1.Rules() -> s`** returns the rules as a JSON array (read-only, so
  not caller-checked, like `Pending`). **`Approvals1.RemoveRule(id) -> b`** is
  caller-checked and returns false for an unknown id or an unwritable file.
- **The file** is `~/.config/coucou/allow-rules.json`, `0600`, written by
  temp-file + rename (a reader sees old or new rules, never half), directory
  0700. Format `{"version":1,"rules":[…]}`; a bare array is also read. A corrupt
  file is ignored (one warning, no rules) rather than refusing every agent; one
  bad rule in a good file is skipped. An identical rule is returned, not
  duplicated. Rules are loaded once at daemon start.
- **No rule for a plan or a question**: a plan has no command, and a question is
  answered, never allowed. `DecideAlways` allows a plan request (with `rule:
  null` and `why`) exactly as `Decide` would; on a question it refuses
  (`allowed: false`), like `Decide`.

### 2. Free-text answer

- **`Approvals1.AnswerText(token, request, text, evidence) -> b`** answers a
  question with the text typed in "Other…". The text is cleaned (control
  characters removed and acting as word separators, so `"kde\nworktree"` becomes
  `"kde worktree"`), bounded at 2,000 characters, trimmed, and refused when
  nothing is left. The reply is the same shape `Answer` builds:
  `{"answers": {"<the question>": "<the text>"}}`, which the relay hands to
  Claude Code as `updatedInput.answers`.
- **One question at a time.** The method takes no question argument, so it
  answers a request that has exactly one question. A request with several
  questions is answered with `Answer`, which carries all of them; `AnswerText`
  refuses (false) rather than filling questions the user never saw with the same
  text. This is written into CONTRACT.md 1.6.
- The text is never logged or put in a signal; the log records its length only.

### 3. Plan approval

- An `ExitPlanMode` `PermissionRequest` now produces
  `kind: "plan"`, `tool: "ExitPlanMode"`, and `plan`: `tool_input.plan` verbatim,
  at most 12,000 characters (ellipsis included when cut). No `command`, no
  `questions`. `blockedOn` is `approval`, and `Decide` allows/denies like any
  permission request. A plan never makes a rule. Covered in CONTRACT.md 1.6.

## How it was tested

Commands (from the worktree root; `CARGO_HOME`/`RUSTUP_HOME` fixed because the
brief's note about zsh expansion applies — I ran it from `zsh` with fixed
paths):

```sh
# daemon: whole suite, throwaway home, private runtime dir
T=$(mktemp -d); mkdir -p "$T/run" && chmod 700 "$T/run"
HOME="$T" XDG_CONFIG_HOME="$T/.config" XDG_DATA_HOME="$T/.local/share" \
  XDG_RUNTIME_DIR="$T/run" CARGO_HOME=/home/deo/.cargo RUSTUP_HOME=/home/deo/.rustup \
  linux/kde/build-daemon.sh test -p coucoud

# mock: private session bus
dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py
```

Results:

| Suite | Before | After |
|---|---|---|
| `coucoud` (whole workspace crate) | 309 passed, 0 failed, 1 ignored | **329 passed, 0 failed, 1 ignored** (+20) |
| `coucoud`, filter `approvals` | — | **73 passed, 0 failed** |
| `kde/mock/test_mock.py` | 52 | **58, all OK** (+6) |

The end-to-end tests with the real `coucou-hook` binary still pass (allow, deny,
answered question, no presenter), so the wire protocol did not change.

Tests added, by requirement:

- **Rule matching** (`rules.rs`): first two words / whole interpreter command /
  exact non-Bash command; positive and negative for harness, tool, match and
  folder; the interpreter case (`python train.py` does not cover `python
  other.py`); every refused command from the brief plus pipes, compounds,
  `2>&1`, and redirects inside vs outside the folder.
- **Rule file** (`rules.rs`): round trip, `0600` on disk, directory created,
  atomic replace, reload in a second store, idempotent add, remove written,
  corrupt file ignored, one bad rule skipped, unique ids.
- **A matching request resolved by rule without a presenter**
  (`tests.rs::decide_always_records_a_rule_and_the_next_request_needs_no_presenter`):
  no presenter at all, the socket gets `allow` in under the 800 ms ack window,
  `Resolved(id, "rule", ruleId)`, session `working`, `pending` empty; then
  `Rules()` lists it and `RemoveRule` makes the same request go to the terminal.
  Also
  `decide_always_allows_but_makes_no_rule_for_a_refused_command` (`rm -rf`:
  allowed, no rule, next identical request → terminal) and the queue-level
  `a_matching_rule_allows_without_a_presenter`.
- **AnswerText**: the socket receives `{"answers":{"Which branch?":"kde
  worktree"}}` with control characters removed; queue-level tests for the
  2,000-character cap, wide characters, empty/control-only text, a permission
  request, and a request with two questions.
- **Plan request**: `kind`, `tool`, `plan`, no `questions`, decide allow reaches
  the relay as `allow`, and `DecideAlways` on a plan makes no rule; mapping test
  for the 12,000-character cap and for a plan with no text.

## What does not work, plainly

1. **Free-text answers are dropped by today's relay.** `coucou-hook` validates
   the answers map against the question's option labels
   (`windows/hook/src/reply.rs`, `answers_fit`); a typed "Other…" string is not
   a label, so the relay prints nothing and Claude Code asks again in the
   terminal. The daemon's half is right (the shape is the Mac's, which sends the
   text verbatim), but end-to-end the feature needs the relay change below. I
   did not add an end-to-end test for free text because it would fail for that
   reason.
2. **An allow for a plan is probably ignored by Claude Code.** The Mac relay
   notes that Claude Code ignores an `ExitPlanMode` allow without
   `updatedInput`; the Rust relay sends a plain allow, so the card can show the
   plan and Deny works, but Allow may not leave plan mode. Request 2 below fixes
   that.
3. **The plan reaches the daemon cut at 2,000 bytes.** The relay caps every
   string of a `PermissionRequest` at 2,000 bytes before forwarding, so the
   daemon's 12,000-character bound is never exercised in practice; a long plan
   arrives already shortened. Request 2 keeps it whole.
4. **The rules file is only read at daemon start.** A rule edited by hand while
   the daemon runs is not picked up until restart (removal through `RemoveRule`
   is immediate).
5. **The mock's rules live in memory.** It writes no file by design, so it
   exercises the methods, not `allow-rules.json`; the file is tested only by the
   daemon's unit tests with a temporary path.
6. **No UI uses any of this yet.** The widget has no "Always allow", no "Other…"
   field and no plan card (its `ApprovalCard.qml` and `logic.js`); the contract
   is ready but the request is for the widget owner (request 5).

## Requests for files I do not own

### 1. `kde/daemon/src/main.rs` — the contract version

```diff
--- a/kde/daemon/src/main.rs
+++ b/kde/daemon/src/main.rs
@@ -20,7 +20,7 @@
-pub const CONTRACT: &str = "1.5";
+pub const CONTRACT: &str = "1.6";
```

(`Daemon1.Status` and `Snapshot` read this constant, so both then say `1.6`.)

### 2. `windows/hook/src/reply.rs` and `main.rs` — free text and plan

**(a) Accept a typed answer.** In `reply.rs`, replace the body of
`answers_fit`'s match (remove the now-unused `labels` binding):

```diff
-        let labels: Vec<&str> = item
-            .get("options")
-            .and_then(|o| o.as_array())
-            .map(|opts| opts.iter().filter_map(|o| o.get("label").and_then(|l| l.as_str())).collect())
-            .unwrap_or_default();
         let multi = item.get("multiSelect").and_then(|m| m.as_bool()).unwrap_or(false);
         match answers.get(text) {
-            Some(Value::String(pick)) if !multi => labels.contains(&pick.as_str()),
+            // A label, or the text typed in "Other…": Claude Code takes both.
+            Some(Value::String(pick)) if !multi => !pick.is_empty(),
             Some(Value::Array(picks)) if multi => {
                 let picks: Vec<&str> = picks.iter().filter_map(|p| p.as_str()).collect();
                 let mut seen = picks.clone();
                 seen.sort_unstable();
                 seen.dedup();
-                !picks.is_empty() && seen.len() == picks.len() && picks.iter().all(|p| labels.contains(p))
+                !picks.is_empty() && seen.len() == picks.len() && picks.iter().all(|p| !p.is_empty())
             }
```

Add a test with a question whose options are `A`/`B` and an answer `"a name
nobody offered"`; it must now produce the `updatedInput` JSON. This is what the
Mac relay already does (it does not validate labels).

**(b) Keep the plan and echo it back.** `main.rs`:

```diff
 struct Event {
     line: String,
     name: String,
     /// For Claude Code's AskUserQuestion, the question as it was asked.
     question: Option<Value>,
+    /// For Claude Code's ExitPlanMode, its tool_input, echoed on allow.
+    plan: Option<Value>,
 }
@@
-        print(reply::stdout(&args.agent, name, None, None));
+        print(reply::stdout(&args.agent, name, None, None, None));
@@
-    print(reply::stdout(&args.agent, &event.name, decision.as_deref(), event.question.as_ref()));
+    print(reply::stdout(&args.agent, &event.name, decision.as_deref(), event.question.as_ref(), event.plan.as_ref()));
@@
     let question = (map.get("tool_name").and_then(Value::as_str) == Some("AskUserQuestion"))
         .then(|| map.get("tool_input").cloned())
         .flatten();
+    // A plan is read by a person and echoed back whole on Approve.
+    let plan = (map.get("tool_name").and_then(Value::as_str) == Some("ExitPlanMode"))
+        .then(|| map.get("tool_input").cloned())
+        .flatten();
@@
     truncate_payload(&mut payload, &name);
+    // Undo the 2,000-byte cap for the plan: it is what the card shows.
+    if let Some(plan) = &plan {
+        if let Some(input) = payload.get_mut("tool_input").and_then(Value::as_object_mut) {
+            input.insert("plan".into(), plan.get("plan").cloned().unwrap_or(Value::Null));
+        }
+    }
@@
-    Some(Event { line, name, question })
+    Some(Event { line, name, question, plan })
```

`reply.rs`:

```diff
-pub fn stdout(agent: &str, event: &str, decision: Option<&str>, question: Option<&Value>) -> Option<String> {
+pub fn stdout(agent: &str, event: &str, decision: Option<&str>, question: Option<&Value>, plan: Option<&Value>) -> Option<String> {
@@
-        "" | "fcc-claude" | "claude-desktop" => decision.and_then(|d| decision_json(d, question)),
-        _ => decision.and_then(|d| decision_json(d, None)),
+        "" | "fcc-claude" | "claude-desktop" => decision.and_then(|d| decision_json(d, question, plan)),
+        _ => decision.and_then(|d| decision_json(d, None, None)),
@@
-pub fn decision_json(decision: &str, question: Option<&Value>) -> Option<String> {
+pub fn decision_json(decision: &str, question: Option<&Value>, plan: Option<&Value>) -> Option<String> {
@@
-    Some(format!(
-        r#"{{"hookSpecificOutput":{{"hookEventName":"PermissionRequest","decision":{behavior}}}}}"#
-    ))
+    let mut reply: Value = serde_json::from_str(&format!(
+        r#"{{"hookSpecificOutput":{{"hookEventName":"PermissionRequest","decision":{behavior}}}}}"#
+    ))
+    .ok()?;
+    // Claude Code ignores an ExitPlanMode allow without updatedInput.
+    if plan.is_some() && matches!(decision.trim(), "allow" | "always") {
+        reply["hookSpecificOutput"]["decision"]["updatedInput"] = plan.cloned().unwrap_or(Value::Null);
+    }
+    Some(reply.to_string())
```

All `stdout`/`decision_json` call sites in `reply.rs` tests and `main.rs` need
the extra `None`/`plan` argument; the existing allow/deny expectations then stay
byte-identical (`serde_json` keeps insertion order here).

### 3. `kde/mock/README.md` — describe what the mock now serves

```diff
-`/org/coucou/Daemon`, and every interface of contract 1.1:
+`/org/coucou/Daemon`, and every interface of contract 1.6:
@@
-| `org.coucou.Approvals1` | `Pending`, `RegisterPresenter`, `Heartbeat`, `UnregisterPresenter`, `Shown`, `Decide`, `Answer`, `HandBack`, `Requested`, `Resolved` |
+| `org.coucou.Approvals1` | `Pending`, `RegisterPresenter`, `Heartbeat`, `UnregisterPresenter`, `Shown`, `Decide`, `DecideAlways`, `Answer`, `AnswerText`, `Rules`, `RemoveRule`, `HandBack`, `Requested`, `Resolved` |
```

and in the two scenario/behaviour tables:

```diff
 | `approval` | a permission request every 20 s (first after `--request-after`), expires after 60 s | approval cards, presenter lifecycle, one-answer-wins |
 | `question` | an AskUserQuestion-style request with two questions (one multi-select), first after 2 s, every 30 s, expires with `--expires` | question cards, option lists, `Answer` |
+| `ask` | one question per request (first after 2 s, every 30 s) | the "Other…" field, `AnswerText` |
+| `plan` | an ExitPlanMode request with a synthetic Markdown plan (first after 20 s, every 20 s) | plan cards, Approve / Keep planning |
```

and the tests paragraph and count:

```diff
-Fifty-two tests: the contract shape of `Snapshot`/`Status`/`Harnesses`, ...
+Fifty-eight tests: the contract shape of `Snapshot`/`Status`/`Harnesses`, ...
+Added for 1.6: `DecideAlways`'s JSON reply and its rule, `Rules`/`RemoveRule`,
+`AnswerText` on a one-question request (and that the text is not logged), the
+plan request's shape, and rule matching/refusals as pure tests.
```

Also the "Deliberately not done" list gains: "`DecideAlways` keeps its rules in
memory; the mock writes no files."

### 4. `docs/kde/FEATURES.md` — two stale lines

```diff
-| `question` | Cyan card: ... No free-text "Other…" field here (the Mac has one). | `views.ts` `buildQuestion` | yes |
+| `question` | Cyan card: ... No free-text "Other…" field here yet; the daemon's `AnswerText` (1.6) is ready for it. | `views.ts` `buildQuestion` | yes |
@@
-- No plan-mode approval card (ExitPlanMode: Auto mode / Manual / Change plan). `src/core/plan.ts` is plan *usage* only.
+- No plan-mode approval card yet (ExitPlanMode: Auto mode / Manual / Change plan); the daemon now sends `kind: "plan"` with the plan text (1.6). `src/core/plan.ts` is plan *usage* only.
```

### 5. The widget (`kde/widget`, owner: widget worker)

Not a small diff; the contract is ready:

- `ApprovalCard.qml`: a permission card gains an **Always allow** button calling
  `DecideAlways(token, request, evidence)` and reading the JSON reply (show the
  `why` when `rule` is null); a question card with one question gains an
  **Other…** field calling `AnswerText` (2,000-character limit); a card with
  `kind === "plan"` renders `plan` as Markdown with **Approve** / **Keep
  planning** calling `Decide(allow|deny)`.
- `logic.js`: a `kind === "plan"` branch in `cardKind`, `AnswerText` needs no
  answers map; `DecideAlways` needs no `answersJson` change.
- A settings/limits view can list `Rules()` and call `RemoveRule(id)`.

### 6. Not a code request, but worth knowing

The caller check is real (`kde/daemon/src/caller.rs` resolves the sender's pid
and `/proc/<pid>/exe`); the old "TODO: protection is absent" comment in
`approvals/iface.rs` was stale and is updated in my copy.
