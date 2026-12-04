// The approval card's pure half: request kinds, the rule an "always allow"
// click would make, typed answers, and the sentence a DecideAlways reply
// becomes (contents/code/approvals.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/approvals.js", import.meta.url), "utf8").replace(".pragma library", "");
const A = new Function(`${src}; return { MAX_ANSWER, kindOf, isPermission, isQuestion, isPlan,
    singleQuestion, planText, rulePattern, ruleFolder, ruleDraft, tokens,
    basename, isAssignment, cleanAnswer, alwaysText, failureText, ruleWhen };`)();

const request = (fields) => Object.assign({ id: "r-1", kind: "permission", tool: "Bash",
    command: "cargo test --workspace" }, fields);

test("the three request kinds, and which card each gets", () => {
    assert.equal(A.kindOf(request({ kind: "permission" })), "permission");
    assert.equal(A.isPermission(request({})), true);
    assert.equal(A.isQuestion(request({ kind: "question" })), true);
    assert.equal(A.isPlan(request({ kind: "plan" })), true);
    for (const other of ["question", "plan", "rule", ""]) {
        assert.equal(A.isPermission(request({ kind: other })), false, other);
    }
    assert.equal(A.isPermission(null), false);
    assert.equal(A.kindOf(null), "");
    // Never a rule for a plan or a question, whatever else it carries.
    assert.equal(A.ruleDraft(request({ kind: "plan", plan: "# P" }), "claude", "/p"), null);
    assert.equal(A.ruleDraft(request({ kind: "question", questions: [] }), "claude", "/p"), null);
});

test("Other… is offered for exactly one question, never for several", () => {
    const one = request({ kind: "question", questions: [{ question: "Which?", options: [] }] });
    const two = request({ kind: "question", questions: [{ question: "A" }, { question: "B" }] });
    assert.equal(A.singleQuestion(one), true);
    assert.equal(A.singleQuestion(two), false);
    assert.equal(A.singleQuestion(request({ kind: "question" })), false);
    assert.equal(A.singleQuestion(request({ kind: "permission" })), false);
    assert.equal(A.planText(request({ kind: "plan", plan: "## P\n\n1. x" })), "## P\n\n1. x");
    assert.equal(A.planText(request({ kind: "permission" })), "");
    assert.equal(A.planText(null), "");
});

test("the rule's match: Bash takes two words, interpreters take the whole command", () => {
    assert.equal(A.rulePattern("Bash", "cargo test --workspace"), "cargo test");
    assert.equal(A.rulePattern("Bash", "  cargo   test  "), "cargo test");
    assert.equal(A.rulePattern("Bash", "/usr/bin/git status --short"), "git status");
    assert.equal(A.rulePattern("Bash", "CARGO_BIN=/opt/cargo cargo test"), "CARGO_BIN=/opt/cargo cargo test");
    assert.equal(A.rulePattern("Bash", "python train.py --fast"), "python train.py --fast");
    assert.equal(A.rulePattern("Bash", "bash -c 'make check'"), "bash -c 'make check'");
    assert.equal(A.rulePattern("Bash", "sudo apt install x"), "sudo apt install x");
    assert.equal(A.rulePattern("Bash", "cargo"), "cargo");
    assert.equal(A.rulePattern("Bash", ""), "");
    // Operators are not words; a pipe does not change the pattern (the rule
    // itself is refused by the daemon, which re-checks the full command).
    assert.equal(A.rulePattern("Bash", "cargo test | tee out.txt"), "cargo test");
    assert.equal(A.rulePattern("Bash", "cargo test 2>&1"), "cargo test");
    // Any other tool: the exact command, whatever it looks like.
    assert.equal(A.rulePattern("Edit", "src/main.rs"), "src/main.rs");
    assert.equal(A.rulePattern("Edit", "  two  spaces  "), "two  spaces");
    assert.equal(A.rulePattern("", "cargo test"), "cargo test");
});

test("quoted programs are read by their file name, like the daemon", () => {
    assert.equal(A.rulePattern("Bash", "'/opt/my tool/bin/run' --slow"), "run --slow");
    assert.equal(A.rulePattern("Bash", "\"/opt/x/run\" --slow"), "run --slow");
    assert.deepEqual(A.tokens("echo 'a b' > out"), ["echo", "a b", ">", "out"]);
    assert.deepEqual(A.tokens("a&&b||c;d"), ["a", "&&", "b", "||", "c", ";", "d"]);
    assert.equal(A.basename("/a/b"), "b");
    assert.equal(A.basename("cargo"), "cargo");
    assert.equal(A.isAssignment("FOO=1"), true);
    assert.equal(A.isAssignment("1FOO=1"), false);
    assert.equal(A.isAssignment("FOO"), false);
});

test("the folder a rule is bound to: trailing slashes gone, / kept", () => {
    assert.equal(A.ruleFolder("/home/u/project/"), "/home/u/project");
    assert.equal(A.ruleFolder("/home/u/project///"), "/home/u/project");
    assert.equal(A.ruleFolder("  /home/u/project/  "), "/home/u/project");
    assert.equal(A.ruleFolder("/"), "/");
    assert.equal(A.ruleFolder(""), "");
    assert.equal(A.ruleFolder(null), "");
});

test("the rule draft shown before the click", () => {
    assert.deepEqual(A.ruleDraft(request({}), "claude", "/home/u/project/"),
        { harness: "claude", tool: "Bash", match: "cargo test", cwd: "/home/u/project" });
    assert.deepEqual(A.ruleDraft(request({ tool: "Edit", command: "src/a.rs" }), "fcc-claude", "/p"),
        { harness: "fcc-claude", tool: "Edit", match: "src/a.rs", cwd: "/p" });
    // Nothing the daemon could bind a rule to.
    assert.equal(A.ruleDraft(request({ command: "" }), "claude", "/p"), null);
    assert.equal(A.ruleDraft(request({ command: "   " }), "claude", "/p"), null);
    assert.equal(A.ruleDraft(request({}), "claude", ""), null);
    assert.equal(A.ruleDraft(request({}), null, "/p").harness, "");
});

test("the typed answer is cleaned as the daemon cleans it", () => {
    assert.equal(A.MAX_ANSWER, 2000);
    assert.equal(A.cleanAnswer("  kde\nworktree  "), "kde worktree");
    assert.equal(A.cleanAnswer("a\t\tb"), "a b");
    assert.equal(A.cleanAnswer("a\u0000b"), "a b");
    assert.equal(A.cleanAnswer("line\u2028next"), "line next");
    assert.equal(A.cleanAnswer("  \n\t  "), "");
    assert.equal(A.cleanAnswer(""), "");
    assert.equal(A.cleanAnswer(null), "");
    assert.equal(A.cleanAnswer("x".repeat(2050)).length, 2000);
    // Wide characters count as one character each, as in Rust.
    assert.equal(Array.from(A.cleanAnswer("é".repeat(2050))).length, 2000);
    // Leading control characters do not become a leading space.
    assert.equal(A.cleanAnswer("\n\nhello"), "hello");
});

test("what the notice after Always allow says", () => {
    assert.equal(A.alwaysText({ allowed: true, why: "rule made",
        rule: { id: "rule-1", match: "cargo test", cwd: "/home/u/project" } }),
        "Remembered: cargo test in /home/u/project.");
    assert.equal(A.alwaysText({ allowed: true, rule: null, why: "a command that removes files" }),
        "Allowed once. No rule was made: a command that removes files.");
    assert.equal(A.alwaysText({ allowed: true, rule: null, why: "" }),
        "Allowed once. No rule was made.");
    assert.equal(A.alwaysText({ allowed: false, rule: null, why: "clicked too soon" }),
        "Not allowed: clicked too soon.");
    assert.equal(A.alwaysText({ allowed: false, rule: null, why: "" }), "Not allowed.");
    assert.equal(A.alwaysText(null), "Coucou did not answer; the request was not decided.");
    // A rule without readable fields is still a rule: say the click worked.
    assert.equal(A.alwaysText({ allowed: true, rule: {}, why: "rule made" }),
        "Remembered:  in .");
});

test("failures of the rules page, in words", () => {
    assert.match(A.failureText("org.coucou.Error.Refused", ""), /refused the change/);
    assert.equal(A.failureText("org.coucou.Error.NotFound", "no rule rule-1"),
        "no rule rule-1");
    assert.match(A.failureText("org.coucou.Error.NotFound", ""), /no longer there/);
    assert.equal(A.failureText("org.coucou.Error.Invalid", "the rules file cannot be written"),
        "the rules file cannot be written");
    assert.match(A.failureText("org.freedesktop.DBus.Error.NoReply", ""), /did not answer/);
});

test("when a rule was made: relative, then the exact minute", () => {
    const now = Date.now();
    const twoMinutes = A.ruleWhen(new Date(now - 120000).toISOString(), now);
    assert.match(twoMinutes, /^2 min ago · \d{4}-\d{2}-\d{2} \d{2}:\d{2}$/);
    assert.match(A.ruleWhen(new Date(now - 3000).toISOString(), now), /^just now · /);
    assert.match(A.ruleWhen(new Date(now - 3 * 3600000).toISOString(), now), /^3 h ago · /);
    assert.match(A.ruleWhen(new Date(now - 3 * 86400000).toISOString(), now), /^3 d ago · /);
    // Never a guessed date.
    assert.equal(A.ruleWhen("not a date", now), "not a date");
    assert.equal(A.ruleWhen("", now), "");
    assert.equal(A.ruleWhen(null, now), "");
});
