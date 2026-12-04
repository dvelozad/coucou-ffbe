# Work package: approvals2 (always allow, free-text answers, plan approval)

Rules: `kde/work/README.md` (read it first; it binds you). Your worktree is
given in the prompt; work only there. English only.

## Goal

Three additions to the approvals feed (`kde/daemon/src/approvals/`), all
additive to the contract (`kde/dbus/CONTRACT.md`, now 1.5; yours is 1.6):

1. **Always allow.** A user may answer a permission request with "always
   allow this" for the same tool and the same command prefix in the same
   project folder. Design it as explicit, visible rules:
   - `Approvals1.Decide` keeps its signature. Add
     `Approvals1.DecideAlways(token s, request s, evidence s) -> b`: allows
     this request and records a rule.
   - A rule is `{ id, harness, tool, match, cwd, createdAt }`. `match` is the
     exact command for anything but Bash; for Bash it is the command's first
     two words (never a bare interpreter such as `bash`, `sh`, `python`,
     `sudo`: for those, the whole command). Rules live in
     `~/.config/coucou/allow-rules.json` (0600, written atomically).
   - A later request that matches a rule is allowed at once **without a
     presenter**, and a `Resolved(id, "rule", ruleId)` signal says so. This is
     the one exception to "nothing approves without a click": the click was the
     rule's. Never create a rule for a request whose command contains `rm `,
     `sudo`, `curl`, `wget`, `ssh`, `git push`, `mkfs`, `dd `, a pipe to a
     shell, or a redirection outside the project folder; `DecideAlways` then
     behaves as plain allow and returns false for "rule made" in a JSON reply
     `{ "allowed": true, "rule": null, "why": "…" }` (so make the reply `s`).
   - `Approvals1.Rules() -> s` (JSON list) and `Approvals1.RemoveRule(id s) -> b`
     (caller-checked).
2. **Free-text answer.** `Approvals1.Answer` today takes chosen options. Add
   `Approvals1.AnswerText(token s, request s, text s, evidence s) -> b` for a
   question's "Other…": the text is what the user typed (max 2000 chars,
   control characters removed). Look at how `Answer` builds the reply the
   relay hands back (`kde/daemon/src/approvals/`, `windows/hook/src/reply.rs`)
   and follow the same shape Claude Code expects for a free answer.
3. **Plan approval.** When Claude Code asks to leave plan mode (the
   `ExitPlanMode` tool in a `PermissionRequest` hook), the Request gains
   `"kind": "plan"` and `"plan": "<markdown>"` (max 12000 chars) so a UI can
   show the plan with Approve / Keep planning. Decide allow/deny as today.

## You own

`kde/daemon/src/approvals/**`, `kde/dbus/org.coucou.Approvals1.xml`, a new
section "Added in 1.6" appended to `kde/dbus/CONTRACT.md` (append only), and
`kde/mock/coucoud-mock.py` + `kde/mock/test_mock.py` for the three new methods
(simple fixtures). Nothing else; requests for other files go in your report as
exact diffs (for example bumping `CONTRACT` in `main.rs`).

## Tests

Unit tests for: rule matching (positive and negative, the refused commands),
rule file round trip and permissions, a matching request resolved by rule
without a presenter, AnswerText's reply shape and limits, the plan request
shape. Run the whole suite as README rule 4 says; state the counts.

## Report

`kde/work/approvals2.REPORT.md`, as README rule 9 says.
