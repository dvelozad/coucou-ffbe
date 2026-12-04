import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/talk.js", import.meta.url), "utf8").replace(".pragma library", "");
const Talk = new Function(`${src}; return { dot, moreText, lineRole, opens, diffLine, chips, taskRows, taskProgress, diffNote };`)();

test("a tool's dot follows its result", () => {
    assert.equal(Talk.dot({ result: "error" }), "error");
    assert.equal(Talk.dot({ result: "running" }), "running");
    assert.equal(Talk.dot({ result: "ok" }), "ok");
    assert.equal(Talk.moreText({ more: 1 }), "… +1 line");
    assert.equal(Talk.moreText({ more: 0 }), "");
});

test("result lines get a role", () => {
    assert.equal(Talk.lineRole("+added"), "added");
    assert.equal(Talk.lineRole("-removed"), "removed");
    assert.equal(Talk.lineRole("+++ b/file"), "plain");
    assert.equal(Talk.lineRole("error: nope"), "bad");
    assert.equal(Talk.lineRole("test result: ok"), "good");
});

test("turns open with room, diffs sum", () => {
    const items = [{ kind: "user" }, { kind: "assistant" }, { kind: "tool" }, { kind: "tool" }, { kind: "assistant" }];
    assert.deepEqual(items.map((_, i) => Talk.opens(items, i)), [false, true, false, false, true]);
    assert.equal(Talk.diffLine([{ added: 2, removed: 1 }, { added: 3 }]), "2 files  +5 −1");
    assert.equal(Talk.diffLine([]), "");
});

test("status lines become chips", () => {
    const c = Talk.chips({ provider: "FCC", model: "m", contextOf: "1M", cost: "$3", mode: "bypass permissions", agents: 1 }, 90);
    assert.deepEqual(c.map(x => x.label), ["FCC", "context", "session", "mode", "agents"]);
    assert.equal(c[1].value, "90% of 1M");
    assert.equal(c[1].tone, "bad");
    assert.equal(c[3].tone, "warn");
    assert.deepEqual(Talk.chips({}, -1), []);
});

test("a task list: doing, to do, a few done, the rest counted", () => {
    const tasks = { total: 28, done: 26, more: 23, items: [
        { text: "c", status: "done" }, { text: "a", status: "active" }, { text: "d", status: "done" },
        { text: "b", status: "pending" }, { text: "e", status: "done" }] };
    const got = Talk.taskRows(tasks, 2);
    assert.deepEqual(got.rows.map(r => r.text), ["a", "b", "c", "d"]);
    assert.equal(got.hidden, 24);
    assert.ok(Math.abs(Talk.taskProgress(tasks) - 26 / 28) < 1e-9);
    assert.equal(Talk.taskProgress(null), 0);
    assert.equal(Talk.diffNote({ added: 2, removed: 1 }), "+2 −1");
    assert.equal(Talk.diffNote({ added: 40, created: true }), "new file · 40 lines");
});
