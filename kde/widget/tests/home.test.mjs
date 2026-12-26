// Home's outline: herdr's spaces and tabs (contents/code/home.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/home.js", import.meta.url), "utf8").replace(".pragma library", "");
const H = new Function(`${src}; return { outline, tabName, battles, spaces, mood, startsFolded, columnCount, statusToken, folderName, taskLine, requestsBySession, strayRequests };`)();

const s = (id, state, tab) => ({ id, state, seen: true, pane: tab ? { tab } : null });
const group = { workspaces: [
    { workspace: { id: "w1", label: "EMAIL", focused: true, tabs: [{ id: "w1:t1", label: "DASHBOARD" }, { id: "w1:t2", label: "2" }] },
      sessions: [s("a", "idle", "w1:t2"), s("b", "blocked", "w1:t1"), s("c", "working", "w1:t1"), s("d", "idle", "w1:t1")] },
    { workspace: { id: "w2", label: "PHD", tabs: [{ id: "w2:t1", label: "main" }] }, sessions: [s("e", "idle", "w2:t1")] },
    { workspace: { id: "", label: "Other", tabs: [] }, sessions: [s("f", "done", null)] },
] };

test("spaces, then their tabs in herdr's order, then sessions by urgency", () => {
    const rows = H.outline(group, {});
    assert.deepEqual(rows.map(r => r.kind + ":" + (r.label || r.key)),
        ["space:EMAIL", "tab:DASHBOARD", "session:b", "session:c", "session:d", "tab:Tab 2", "session:a",
         "space:PHD", "session:e", "space:Other", "session:f"]);
    assert.deepEqual([rows[0].total, rows[0].working, rows[0].waiting, rows[0].focused], [4, 1, 1, true]);
    assert.equal(rows[7].tab, "main");          // a single tab is named on the space's line
    assert.equal(rows[9].tab, "");
    assert.equal(new Set(rows.map(r => r.key)).size, rows.length);
});

test("a folded space keeps its line and its counts", () => {
    const rows = H.outline(group, { "space:w1": true }, "open", "");
    assert.deepEqual(rows.map(r => r.kind), ["space", "space", "session", "space", "session"]);
    assert.equal(rows[0].folded, true);
    assert.equal(rows[0].waiting, 1);
});

test("tab names", () => {
    assert.equal(H.tabName("DASHBOARD", "w1:t1"), "DASHBOARD");
    assert.equal(H.tabName("3", "w1:t3"), "Tab 3");
    assert.equal(H.tabName("", "w1:t4"), "Tab 4");
    assert.equal(H.tabName("", ""), "");
});

test("how spaces start, and what the reader chose wins", () => {
    const kinds = (rows) => rows.filter(r => r.kind === "space").map(r => r.folded);
    assert.deepEqual(kinds(H.outline(group, {}, "folded", "")), [true, true, true]);
    assert.deepEqual(kinds(H.outline(group, {}, "active", "")), [false, true, true]);
    assert.deepEqual(kinds(H.outline(group, { "space:w1": true, "space:w2": false }, "active", "")), [true, false, true]);
});

test("one space alone: no header, its tabs named, always open", () => {
    const rows = H.outline(group, { "space:w2": true }, "folded", "space:w2");
    assert.deepEqual(rows.map(r => r.kind + ":" + (r.label || r.key)), ["tab:main", "session:e"]);
});

test("markers: waiting over working over finished over focus", () => {
    const list = H.spaces(group);
    assert.deepEqual(list.map(x => x.label), ["EMAIL", "PHD", "Other"]);
    assert.equal(H.mood(list[0]), "waiting");
    assert.equal(H.mood({ working: 2 }), "working");
    assert.equal(H.mood({ unseen: 1, focused: true }), "unseen");
    assert.equal(H.mood({ focused: true }), "focused");
    assert.equal(H.mood(list[1]), "quiet");
    const tab = H.outline(group, {}, "open", "").find(r => r.kind === "tab");
    assert.deepEqual([tab.working, tab.waiting], [1, 1]);
});

test("tabs side by side: one row per space with several tabs", () => {
    const rows = H.outline(group, {}, "open", "", true);
    assert.deepEqual(rows.map(r => r.kind), ["space", "tabs", "space", "session", "space", "session"]);
    const tabs = rows[1].tabs;
    assert.deepEqual(tabs.map(t => t.label), ["DASHBOARD", "Tab 2"]);
    assert.deepEqual(tabs[0].sessions.map(x => x.id), ["b", "c", "d"]);
    assert.deepEqual([tabs[0].working, tabs[0].waiting, tabs[1].total], [1, 1, 1]);
    assert.equal(H.columnCount(700, 300, 5, 3), 2);
    assert.equal(H.columnCount(200, 300, 5, 3), 1);
    assert.equal(H.columnCount(2000, 300, 2, 3), 2);
});

test("a row's status word", () => {
    assert.equal(H.statusToken({ state: "blocked" }), "needs");
    assert.equal(H.statusToken({ state: "error" }), "error");
    assert.equal(H.statusToken({ state: "working" }), "working");
    assert.equal(H.statusToken({ state: "done", seen: false }), "done");
    assert.equal(H.statusToken({ state: "done", seen: true }), "idle");
    assert.equal(H.statusToken({ state: "gone" }), "gone");
    assert.equal(H.statusToken({}), "idle");
    assert.equal(H.statusToken(null), "idle");
});

test("the line under a session's name", () => {
    assert.equal(H.folderName("/srv/work/thing/"), "thing");
    assert.equal(H.folderName("thing"), "thing");
    assert.equal(H.folderName(""), "");
    assert.equal(H.taskLine({ state: "working", cwd: "/srv/a" }, "Edit main.rs"), "Edit main.rs");
    assert.equal(H.taskLine({ state: "working", cwd: "/srv/a" }, ""), "a");
    assert.equal(H.taskLine({ state: "idle", cwd: "/srv/a" }, "Edit main.rs"), "a");
});

test("requests go to their session's row, or above the list when it has none", () => {
    const requests = [{ id: "r1", session: "b" }, { id: "r2", session: "zzz" }, { id: "r3", session: "b" }, { id: "r4", session: "a" }];
    const by = H.requestsBySession(requests);
    assert.deepEqual(by.b.map(r => r.id), ["r1", "r3"]);
    // Space w1 folded: its sessions have no row, so their requests are strays.
    const folded = H.outline(group, { "space:w1": true }, "open", "", false);
    assert.deepEqual(H.strayRequests(requests, folded).map(r => r.id), ["r1", "r2", "r3", "r4"]);
    const open = H.outline(group, {}, "open", "", false);
    assert.deepEqual(H.strayRequests(requests, open).map(r => r.id), ["r2"]);
    assert.deepEqual(H.strayRequests([], open), []);
});
