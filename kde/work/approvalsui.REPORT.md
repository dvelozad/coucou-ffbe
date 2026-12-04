# Work package: approvalsui — report

Status: **done**, with the limits at the end. Only the files the brief lists
were created or edited; `main.qml`, `Daemon.qml` and `config/config.qml` were
not touched, and the exact diffs for them are below. No git writes were made.

## What was built

| File | State | What it is |
|---|---|---|
| `kde/widget/org.coucou.panel/contents/code/approvals.js` | new | The card's pure half: request kinds, `singleQuestion`, `planText`; `rulePattern` (a JS mirror of the daemon's `rules.rs::pattern_of`), `ruleFolder`, `ruleDraft`; `cleanAnswer` (the daemon's 2,000-character text cleaning); `alwaysText` and `failureText` (what a reply means, in words); `ruleWhen` (when a rule was made). `.pragma library`. |
| `kde/widget/org.coucou.panel/contents/ui/ApprovalCard.qml` | +247/−8 | The three new card forms (Always allow, Other…, plan) and a `look` property. |
| `kde/widget/org.coucou.panel/contents/ui/config/ConfigRules.qml` | new | The Allow rules settings page: each rule's agent, tool, pattern, folder and age; Remove asked twice; a plain empty state; errors in words. |
| `kde/widget/org.coucou.panel/contents/ui/config/RulesBus.qml` | new | Its own `org.kde.plasma.workspace.dbus` client for `Approvals1.Rules` and `RemoveRule` (the config dialog cannot reach the widget's `Daemon.qml`). Logs counts and opaque ids only. |
| `kde/widget/tests/approvals.test.mjs` | new | 10 `node --test` tests for `approvals.js`. |
| `kde/work/approvalsui.REPORT.md` | new | This file. |

`CardButton.qml` is listed as owned but needed no change: it already turns a
real tap into `(sceneX, sceneY, pointerType)`, which the new buttons reuse, so
the 600 ms guard and the real `ClickEvidence` cannot be bypassed.

### 1. Always allow

- A permission card (`kind === "permission"` with a command) gains **Always
  allow…** beside Deny and Allow. It only opens the confirmation; it decides
  nothing. The confirmation is inside the card and says, in one wrapped line:
  “Allow “`match`” in `<session cwd>` from now on, without asking”, with
  **Remember and allow** / **Cancel**, and one sentence saying the daemon may
  refuse to remember a risky command (the request would then be allowed once).
- `match` is computed by `rulePattern`, which follows `pattern_of` exactly:
  the first two words for Bash, the whole command for an interpreter/wrapper or
  a leading `VAR=value`, and the exact command for every other tool. Quotes,
  escapes and shell operators are tokenised the way the daemon tokenises them.
- The click path is the same as Allow: the button is disabled until the 600 ms
  guard is over; **Remember and allow** is a `CardButton`, so its finger/mouse
  position and pointer type are real; `performAlways` re-checks
  `Logic.clickAllowed` and builds `Logic.clickEvidence`. Y/N are ignored while
  the panel is open, so the confirmation cannot be skipped by a key.
- The card emits `alwaysAllowRequested(requestId, evidence)`; `main.qml` (diff
  below) calls `Daemon.decideAlways` and shows the JSON reply's outcome in a
  popup `Notice` for 7 s: “Remembered: …”, “Allowed once. No rule was made:
  <why>.” or “Not allowed: <why>.”. The notice lives in `main.qml`, not in the
  card, because the daemon resolves the request and the card disappears at
  once; a notice inside it would go with it. The 7 s text is
  `Approvals.alwaysText(reply)`.

### 2. Other…

- A question card with exactly one question gains **Other…** under its
  options. It opens a `PlasmaComponents.TextField` (2,000-character field
  limit) and a **Send answer** button. Enter in the field, or the button,
  calls `AnswerText` through `answeredText(requestId, text, evidence)`;
  Enter reports `pointer: "keyboard"`, the button its real pointer, both with
  the same guard and `msSinceShown` as every other decision. The text is
  cleaned and trimmed with `Approvals.cleanAnswer` before it is sent (and the
  daemon cleans it again); the text is never logged, only its length.
- The normal **Answer** button is hidden while the field is open, so a typed
  answer and a picked option cannot both be sent from one card.
- A request with two or more questions shows no **Other…**: `AnswerText`
  answers one question only (CONTRACT.md 1.6), and one text must not fill
  questions the user never saw.

### 3. Plan

- `kind === "plan"` hides the command box and shows `plan` as Markdown with
  `Md.render(text, look, null)` in a read-only, selectable, monospace-capable
  rich-text box, capped at 14 grid units and scrollable inside. The buttons
  read **Approve plan** / **Keep planning** and go through the existing
  `decide("allow" | "deny")` path; no rule is offered on a plan.
- The card has a `look` property; when the host gives none it falls back to its
  own `Look`, so the card still draws (with the desktop palette) in the click
  test and anywhere the line below has not been added. `main.qml` should pass
  the widget's palette with the one line `look: looks.look` (in the diff).
- The card's header says “has a plan”, and the keyboard hint reads
  “Y approve · N keep planning”.

### 4. Allow rules page

`ConfigRules.qml` + `RulesBus.qml`, modelled on `ConfigHooks.qml` /
`HooksBus.qml`. It reads `Approvals1.Rules` on open (and after a removal), and
lists every rule as a section: agent (harness id), tool, the quoted pattern,
the folder, and when it was made (relative plus the local date and minute).
**Remove…** turns into **Remove** / **Cancel**; only the second click calls
`RemoveRule`. The page says plainly that a rule allows one agent/tool/command
in one folder without a card even when the popup is closed. Empty, loading and
“Coucou is not running” states are in words; a `false` reply and every D-Bus
failure are shown, never swallowed.

Decisions worth knowing: `RemoveRule` is caller-checked by the daemon, so the
page works from the widget's own configuration dialog (the caller is
`plasmashell`); from another host it would show the daemon's `Refused`
sentence. The config page has no `cfg_*` options, so `contents/config/main.xml`
needs no change.

## How it was tested

From the main checkout. No Rust changed, so no daemon build was needed.

```
$ node --test kde/widget/tests/*.test.mjs
# tests 142  # pass 142  # fail 0        (132 before, +10 for approvals.js)

$ /usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml \
    kde/widget/org.coucou.panel/contents/ui/ApprovalCard.qml \
    kde/widget/org.coucou.panel/contents/ui/config/ConfigRules.qml \
    kde/widget/org.coucou.panel/contents/ui/config/RulesBus.qml
no warnings on any of the three

$ /usr/bin/python3 kde/widget/tests/card-click.py
{'ok': True, ... deny ... 'pointer': 'mouse', 'msSinceShown': 851 ...}
```

The existing off-screen card test still passes: the guard, the real deny
evidence, Reply in terminal and the multi-question Answer path are unchanged.

Two scratch probes (kept in `/tmp/opencode/approvalsui`, not in the tree, in the
same style as `card-click.py` and `page-probe.py`; the repository package was
never modified):

- **New card parts, clicked for real** (copy of the package, offscreen
  PySide6, `i18n` shim in the copy only). Result `ok: true`:
  - opening **Always allow…** shows the confirmation and sends nothing yet;
  - **Remember and allow** emits `alwaysAllowRequested` with `mouse` evidence
    and `msSinceShown` over 600, and no plain `decide` is sent;
  - a plan card renders the Markdown to 1,656 characters of rich text in the
    plan box (height under 14 grid units), reads **Approve plan** / **Keep planning**, offers no
    Always allow, and **Approve plan** sends `decision|allow`;
  - **Other…** opens the field; Enter sends the typed text with
    `pointer: "keyboard"`, the **Send answer** button with `pointer: "mouse"`,
    both with `msSinceShown` over 600 and `surface: "widget"`;
  - a two-question card offers no Other… and no field.
- **Allow rules page against the mock** (`rules-probe.py`, private bus,
  `qml-qt6` hosting a copy of the page). One rule was made through
  `RegisterPresenter`/`Shown`/`DecideAlways`, then the page listed exactly one
  rule with its harness, tool, `match`, folder and “just now · …”, asked a
  second time (`confirming` was the rule id), removed it, reloaded `Rules` and
  said “The rule was removed…”; the list was empty afterwards. Result
  `ok: true`, no QML errors.

**Widget with the proposed main.qml diff**, on a scratch copy of the package
installed into a throwaway HOME, run by `plasmawindowed` against the mock on a
private bus, scenarios `approval`, `plan` and `ask`:

All three scenarios produced a card and no QML errors: `approval` one
permission card, `plan` the plan card (and its closing note), `ask` the
one-question card. The repository package was never touched (the diff was
applied to the copy only) and `plasmawindowed` loaded it from a throwaway HOME
on a private bus. Result: `ok: true`. No clicks were injected into the user's
session, so the Always/Other click paths in the *widget* were not exercised
there; the off-screen card test above is what clicks them.

## What does not work, plainly

1. **Always allow and Other… depend on the `main.qml` diff below.** Both are
   card signals (`alwaysAllowRequested`, `answeredText`) that only `main.qml`
   can turn into `DecideAlways`/`AnswerText`; until the coordinator applies the
   diff, clicking **Remember and allow** or **Send answer** emits a signal
   nobody handles, so the request is neither allowed nor answered. This is the
   one part of the package that is not self-contained, and it is a direct
   consequence of `main.qml` not being mine. The plan card does not depend on
   it: it uses the existing `decision` signal.
2. **A typed answer is still dropped by today's relay.** The card and the
   daemon do the right thing (`AnswerText` builds `{"answers":{question:text}}`),
   but `coucou-hook`'s `answers_fit` (`windows/hook/src/reply.rs`) only accepts
   option labels, so Claude Code will ask again in the terminal until the relay
   change in `kde/work/approvals2.REPORT.md` request 2(a) is applied. I did not
   make that change or test the whole relay path; the mock tests end at the bus.
3. **An approved plan may be ignored by Claude Code** until the relay echoes
   `updatedInput` on an `ExitPlanMode` allow (approvals2 request 2(b)). Deny /
   Keep planning works today; Approve sends the right message to the daemon but
   the agent may not leave plan mode.
4. **Long plans arrive shortened.** The relay caps `PermissionRequest` strings
   at 2,000 bytes before the daemon's 12,000-character bound, so a long plan is
   already cut when the card gets it (approvals2 report, point 3).
5. **The rule folder on the Always line comes from the session's `cwd`.** The
   Request shape carries no `cwd` (CONTRACT.md 1.6); for a local session the
   hook's folder and `Session.cwd` are the same, but a session whose cwd moved
   after it started could make the line differ from the rule the daemon stores.
   The line is a description, not the rule: the daemon decides the exact rule.
6. **The rules page does not live-update.** It reads `Rules` on open and after
   its own removal. A rule removed by another surface (there is none today)
   would stay on screen until the page is reopened; `Approvals1` has no rules
   `Changed` signal to subscribe to.
7. **No translation entries were added.** Every string goes through the
   injected `i18n`, but no `.po` files exist for the widget yet.
8. **The plan and rule strings are English in `approvals.js`** (like
   `home.js`/`hooks.js`): the state sentences (`alwaysText`, `failureText`,
   `ruleWhen`) are not run through `i18n`, so they cannot be translated without
   moving them into QML.

## Requests for files I do not own

### 1. `kde/widget/org.coucou.panel/contents/ui/main.qml`

The one line the brief asks for is `look: looks.look` inside the `ApprovalCard`
instance. The same patch also wires the two new signals and the seven-second
notice; without those handlers the Always button is inert. Exact diff:

```diff
--- a/kde/widget/org.coucou.panel/contents/ui/main.qml
+++ b/kde/widget/org.coucou.panel/contents/ui/main.qml
@@ -25,6 +25,7 @@
 import org.kde.kirigami as Kirigami
 import org.kde.notification
 import "../code/logic.js" as Logic
+import "../code/approvals.js" as Approvals
 import "../code/anim.js" as Anim
 import "../code/actor.js" as Actor
 import "../code/drop.js" as Drop
@@ -55,6 +56,9 @@
     property string shareUrl: ""
     property string sharePath: ""
     property bool shareNotice: false
+    // What became of the last "Always allow" click.
+    property string ruleNotice: ""
+    property string ruleNoticeKind: "info"
 
     // Where a dictation would go from the page the user is on.
     readonly property string dictationTarget: Voice.targetFor(root.page, root.detailId)
@@ -282,6 +286,19 @@
         onTriggered: root.shareNotice = false
     }
 
+    Timer {
+        id: ruleNoticeTimer
+        interval: 7000
+        onTriggered: root.ruleNotice = ""
+    }
+
+    function showRuleResult(reply) {
+        root.ruleNotice = Approvals.alwaysText(reply);
+        root.ruleNoticeKind = reply && reply.allowed === true
+            ? (reply.rule ? "info" : "warning") : "error";
+        ruleNoticeTimer.restart();
+    }
+
     Connections {
         target: daemon
 
@@ -805,6 +822,15 @@
                 onActionTriggered: root.copyText(root.shareUrl)
             }
 
+            // The outcome of "Always allow…", kept outside the card: the card
+            // closes as soon as the daemon resolves the request.
+            Notice {
+                Layout.fillWidth: true
+                visible: root.ruleNotice !== ""
+                kind: root.ruleNoticeKind
+                text: root.ruleNotice
+            }
+
             Notice {
                 Layout.fillWidth: true
                 visible: daemon.voiceNotice === "hex-missing"
@@ -866,6 +892,7 @@
                             queueCount: daemon.requests.length
                             keyboardCard: index === 0
                             shownAtMs: daemon.shownAtFor(modelData.id)
+                            look: looks.look
                             onShowed: function (requestId) { daemon.shown(requestId) }
                             onDecision: function (requestId, decision, evidence) {
                                 daemon.decide(requestId, decision, evidence);
@@ -874,6 +901,14 @@
                                 daemon.answer(requestId, answers, evidence);
                             }
                             onHandBackRequested: function (requestId) { daemon.handBack(requestId) }
+                            onAlwaysAllowRequested: function (requestId, evidence) {
+                                daemon.decideAlways(requestId, evidence, function (reply) {
+                                    root.showRuleResult(reply);
+                                });
+                            }
+                            onAnsweredText: function (requestId, text, evidence) {
+                                daemon.answerText(requestId, text, evidence);
+                            }
                         }
                     }
                 }
```

### 2. `kde/widget/org.coucou.panel/contents/config/config.qml`

```diff
--- a/kde/widget/org.coucou.panel/contents/config/config.qml
+++ b/kde/widget/org.coucou.panel/contents/config/config.qml
@@ -20,4 +20,9 @@
         icon: "preferences-system-network-proxy"
         source: "config/ConfigHooks.qml"
     }
+    ConfigCategory {
+        name: i18n("Allow rules")
+        icon: "object-unlocked"
+        source: "config/ConfigRules.qml"
+    }
 }
```

(`contents/config/main.xml` needs no change: the page has no widget options.)

### 3. `kde/widget/org.coucou.panel/contents/ui/Daemon.qml`

**No change requested.** `decideAlways`, `answerText`, `loadRules` and
`removeRule` already exist and were used as they are; `decideAlways` already
reloads the rules and hands `{allowed, rule, why}` to its callback.

### 4. Optional: `kde/widget/README.md`

The package table and the tests list would gain `contents/code/approvals.js`,
the card's new forms, `ConfigRules.qml` + `RulesBus.qml`, and
`tests/approvals.test.mjs`. Not needed for the feature; left out because the
file is not mine.
