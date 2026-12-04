# Work package: approvalsui (the card for rules, typed answers and plans)

Rules: `kde/work/README.md` (read it first; it binds you). Main checkout, only
the files under "You own". English only.

## Goal

The daemon gained three things (`kde/dbus/CONTRACT.md`, the section "Added in
1.6: rules, typed answers and plans"; `kde/work/approvals2.REPORT.md`). Put
them on the approval card of the Plasma widget
(`kde/widget/org.coucou.panel/contents/ui/ApprovalCard.qml`, hosted by
`main.qml`'s card list). The calls already exist in `ui/Daemon.qml`:
`decideAlways(requestId, evidence, done)`, `answerText(requestId, text,
evidence)`, `allowRules`, `loadRules()`, `removeRule(id)`.

1. **Always allow.** On a permission card (kind `permission`), a third button
   "Always allow…" beside Deny and Allow. It does not act at once: it opens,
   inside the card, one line that says exactly what would be remembered
   ("Allow `cargo test` in /…/project from now on, without asking") with
   "Remember and allow" / "Cancel". Show the rule the daemon would make: for
   that, add a pure helper that mirrors the daemon's pattern (first two words
   for Bash, the whole command for interpreters and for other tools; see
   `kde/daemon/src/approvals/rules.rs` `pattern_of`), and say plainly that the
   daemon may still refuse to make a rule (risky commands), in which case the
   request is allowed once: show the daemon's `why` in a notice for a few
   seconds. The same click guards as Allow apply (the 600 ms guard, real
   pointer evidence: read how `ApprovalCard.qml` and `CardButton.qml` build the
   evidence and reuse it; never weaken it).
2. **Other…** On a question card with exactly one question, an "Other…" choice
   that opens a text field; Enter or "Send answer" calls `answerText`. Max 2000
   characters, trimmed; disabled while empty.
3. **Plan.** A request of kind `plan` shows the plan text rendered with the
   project's Markdown formatter (`contents/code/markdown.js`, `Md.render(text,
   look, null)`; get `look` the way `SessionDetail.qml` does: add a `look`
   property to the card and tell the coordinator the one line `main.qml` needs)
   in a scrollable box no taller than 14 grid units, with "Approve plan" and
   "Keep planning" (allow / deny through the existing decide path).
4. **Rules list.** A new settings page `contents/ui/config/ConfigRules.qml`
   (model it on `ConfigHooks.qml` and its `HooksBus.qml`: the config dialog
   cannot reach the widget's `Daemon.qml`, so make your own small bus object
   `RulesBus.qml` for `Approvals1.Rules` and `RemoveRule`): every rule with its
   harness, tool, pattern and folder, when it was made, and a Remove button
   (asked twice). Empty state in words.

Pure helpers go in `contents/code/approvals.js` (`.pragma library`) with
`kde/widget/tests/approvals.test.mjs`. The existing test
`kde/widget/tests/card-click.py` must still pass (run it; it needs no display
of your own, see its header), and so must `node --test kde/widget/tests/*.test.mjs`.
Lint every QML file you touch with
`/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml <file>` (no warnings).

## You own

`contents/ui/ApprovalCard.qml`, `contents/ui/CardButton.qml`,
`contents/ui/config/ConfigRules.qml`, `contents/ui/config/RulesBus.qml`,
`contents/code/approvals.js`, `kde/widget/tests/approvals.test.mjs`. Not
`main.qml`, `Daemon.qml`, `config/config.qml`: give exact diffs for them in
your report.

## Report

`kde/work/approvalsui.REPORT.md`, as README rule 9 says.
