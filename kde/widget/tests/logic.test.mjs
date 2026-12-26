// The widget's pure half (kde/widget/org.coucou.panel/contents/code/logic.js).
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/logic.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["acceptsContract", "interfaceMissing", "visibleSessions", "sessionById", "flattenTree", "groupMachines",
  "machineOrder", "groupWorkspaces", "sortSessions", "stateOrder", "summary", "panelMode", "panelCount",
  "overallState", "moodFor", "dotFor", "isAsleep", "lastStep", "agoText", "sortRequests", "requestById",
  "queueIndex", "clickAllowed", "clickEvidence", "pointerName", "optionsOf", "answersJson", "launchRequest",
  "replyText", "ANSWER_KEYS", "keyAllowed", "animFor", "frameOrigin", "frameMs", "MOODS", "moodSheet",
  "framePlace", "iconPlace", "slap", "SOUNDS", "IDLE_SLEEP_MS", "CLICK_GUARD_MS", "drawerSide"];
const L = new Function(`${src}; return { ${names.join(",")} };`)();

const session = (over) => Object.assign({
  id: "local/claude/a", machine: "local", harness: "claude", harnessLabel: "Claude Code",
  title: "A session", state: "idle", seen: true, pane: { id: "w1:p1", workspace: "w1" },
  steps: [], diffs: [], unit: null
}, over);

const snapshot = {
  contract: "1.0",
  machines: [
    { id: "local", label: "This computer", reachable: true, remote: false, lastSeen: "2026-12-03T19:30:00Z",
      workspaces: [{ id: "w1", label: "COUCOU", focused: true, tabs: [] },
                   { id: "w2", label: "KDE", focused: false, tabs: [] }] },
    { id: "atelier", label: "Atelier", reachable: true, remote: true, lastSeen: "2026-12-03T19:00:00Z",
      workspaces: [{ id: "w1", label: "BUILD", focused: false, tabs: [] }] },
    { id: "vieux-portable", label: "Old laptop", reachable: false, remote: true, lastSeen: "2026-12-03T16:02:09Z",
      workspaces: [{ id: "w1", label: "HOME", focused: false, tabs: [] }] }
  ],
  projects: [],
  sessions: [
    session({ id: "local/claude/a", state: "idle", title: "B idle" }),
    session({ id: "local/codex/b", harness: "codex", state: "working", title: "A working" }),
    session({ id: "local/claude/c", state: "blocked", title: "C blocked", pane: { id: "w2:p1", workspace: "w2" } }),
    session({ id: "local/claude/g", state: "gone", title: "gone away" }),
    session({ id: "local/claude/o", state: "done", seen: false, title: "D done",
              pane: { id: "w9:p1", workspace: "w9" } }),
    session({ id: "local/claude/n", state: "idle", title: "pane-less", pane: null }),
    session({ id: "atelier/claude/r", machine: "atelier", state: "working", title: "remote one",
              pane: { id: "w1:p1", workspace: "w1" } }),
    session({ id: "vieux-portable/claude/z", machine: "vieux-portable", state: "idle", title: "old one",
              pane: { id: "w1:p1", workspace: "w1" } }),
    session({ id: "ghost/claude/x", machine: "ghost", state: "error", title: "unknown machine",
              pane: null })
  ],
  pending: []
};

test("a missing 1.1 interface is recognised by either error spelling", () => {
  assert.equal(L.interfaceMissing("org.freedesktop.DBus.Error.UnknownInterface", ""), true);
  assert.equal(L.interfaceMissing(
    "org.freedesktop.DBus.Error.UnknownMethod",
    "No such interface \u201corg.coucou.Chat1\u201d on object at path /org/coucou/Daemon"), true);
  assert.equal(L.interfaceMissing("org.freedesktop.DBus.Error.UnknownMethod", "No such method"), false);
  assert.equal(L.interfaceMissing("org.coucou.Error.Refused", "no"), false);
  assert.equal(L.interfaceMissing("", ""), false);
});

test("the contract major version is what the widget checks", () => {
  assert.equal(L.acceptsContract("1.0"), true);
  assert.equal(L.acceptsContract("1"), true);
  assert.equal(L.acceptsContract("2.0"), false);
  assert.equal(L.acceptsContract(""), false);
  assert.equal(L.acceptsContract(undefined), false);
  assert.equal(L.acceptsContract("1beta"), true, "parseInt reads the leading integer");
});

test("gone sessions are hidden and lookups only see live ones", () => {
  assert.equal(L.visibleSessions(snapshot.sessions).length, 8);
  assert.equal(L.sessionById(snapshot.sessions, "local/claude/g"), null);
  assert.equal(L.sessionById(snapshot.sessions, "local/codex/b").state, "working");
  assert.equal(L.sessionById(null, "x"), null);
});

test("machines: local, then reachable remotes, then unreachable; empty ones dropped", () => {
  const g = L.groupMachines(snapshot);
  assert.deepEqual(g.map((m) => m.id), ["local", "atelier", "ghost", "vieux-portable"]);
  assert.equal(g[3].reachable, false, "the unreachable machine comes last");
  assert.equal(g[2].label, "ghost", "an unknown machine is labelled by its id");
  assert.equal(g[1].workspaces[0].label, "BUILD");
  const empty = L.groupMachines({ machines: [{ id: "local", workspaces: [] }], sessions: [] });
  assert.deepEqual(empty, []);
});

test("workspaces keep herdr's order, unknown ids and the pane-less bucket follow", () => {
  const local = L.groupMachines(snapshot)[0];
  assert.deepEqual(local.workspaces.map((w) => w.id), ["w1", "w2", "w9", ""]);
  assert.equal(local.workspaces[0].label, "COUCOU");
  assert.equal(local.workspaces[0].focused, true);
  assert.equal(local.workspaces[3].label, "Other");
});

test("inside a workspace the sessions that need a person come first", () => {
  const local = L.groupMachines(snapshot)[0];
  const w1 = local.workspaces[0];
  assert.deepEqual(w1.sessions.map((s) => s.state), ["working", "idle"]);
  const sorted = L.sortSessions([
    session({ id: "d", state: "done", title: "d" }),
    session({ id: "i", state: "idle", title: "a" }),
    session({ id: "e", state: "error", title: "e" }),
    session({ id: "b", state: "blocked", title: "b" }),
    session({ id: "w", state: "working", title: "w" })
  ]);
  assert.deepEqual(sorted.map((s) => s.id), ["b", "e", "w", "d", "i"]);
  assert.equal(L.stateOrder("nonsense"), 4);
});

test("the flat tree is machine, workspace, session, in that order", () => {
  const rows = L.flattenTree(snapshot);
  assert.deepEqual(rows.slice(0, 4).map((r) => r.kind), ["machine", "workspace", "session", "session"]);
  assert.equal(rows[1].workspace.id, "w1");
  assert.equal(rows[2].session.id, "local/codex/b");
  assert.equal(rows.filter((r) => r.kind === "session").length, 8);
  assert.equal(new Set(rows.map((r) => r.key)).size, rows.length, "keys are unique");
});

test("the panel counts what needs a person, else the sessions", () => {
  const s = L.summary(snapshot.sessions, []);
  assert.equal(s.total, 8);
  assert.equal(s.waiting, 2, "blocked and error both wait on a person");
  assert.equal(s.working, 2);
  assert.equal(s.unseen, 1);
  assert.equal(L.panelMode(s), "waiting");
  assert.equal(L.panelCount(s), 2);
  const none = L.summary([], []);
  assert.equal(L.panelMode(none), "none");
  assert.equal(L.panelCount(none), 0);
  const quiet = L.summary([session({ state: "idle" }), session({ id: "x", state: "done" })], []);
  assert.equal(L.panelMode(quiet), "sessions");
  assert.equal(L.panelCount(quiet), 2);
  const pending = L.summary([session({ state: "idle" })], [{ id: "r1" }]);
  assert.equal(pending.waiting, 1);
  assert.equal(L.panelCount(pending), 1);
});

test("the overall state ranks a pending request above everything", () => {
  assert.equal(L.overallState(snapshot.sessions, 0), "blocked");
  assert.equal(L.overallState([session({ state: "error" })], 0), "error");
  assert.equal(L.overallState([session({ state: "working" })], 0), "working");
  assert.equal(L.overallState([session({ state: "done", seen: false })], 0), "done");
  assert.equal(L.overallState([session({ state: "done", seen: true })], 0), "idle");
  assert.equal(L.overallState([], 1), "blocked");
  assert.equal(L.overallState([], 0), "idle");
});

test("moods and dots follow the state, sleeping wins", () => {
  assert.equal(L.moodFor("blocked", false), "alert");
  assert.equal(L.moodFor("working", false), "");
  assert.equal(L.moodFor("done", false), "happy");
  assert.equal(L.moodFor("error", false), "annoyed");
  assert.equal(L.moodFor("blocked", true), "sleep");
  assert.equal(L.dotFor("blocked", false), "negative");
  assert.equal(L.dotFor("error", false), "negative");
  assert.equal(L.dotFor("working", false), "positive");
  assert.equal(L.dotFor("idle", false), "neutral");
  assert.equal(L.dotFor("idle", true), "disabled");
  assert.equal(L.isAsleep(0, 1e12), false, "no known activity is not sleep");
  assert.equal(L.isAsleep(1000, 1000 + L.IDLE_SLEEP_MS - 1), false);
  assert.equal(L.isAsleep(1000, 1000 + L.IDLE_SLEEP_MS), true);
});

test("a row's last step and a machine's last seen", () => {
  assert.equal(L.lastStep({ steps: [{ text: "" }, { text: "Edit a" }, { text: "Run b" }] }), "Run b");
  assert.equal(L.lastStep({ steps: [] }), "");
  assert.equal(L.lastStep(null), "");
  const now = Date.parse("2026-12-03T19:40:00Z");
  assert.equal(L.agoText("2026-12-03T19:39:40Z", now), "just now");
  assert.equal(L.agoText("2026-12-03T19:28:00Z", now), "12 min ago");
  assert.equal(L.agoText("2026-12-03T16:40:00Z", now), "3 h ago");
  assert.equal(L.agoText("2026-12-01T19:40:00Z", now), "2 d ago");
  assert.equal(L.agoText("not a date", now), "");
});

test("the card queue is oldest first, whatever order it arrives in", () => {
  const q = L.sortRequests([
    { id: "r-3", createdAt: "2026-12-03T19:00:03Z" },
    { id: "r-1", createdAt: "2026-12-03T19:00:01Z" },
    { id: "r-2", createdAt: "2026-12-03T19:00:02Z" }
  ]);
  assert.deepEqual(q.map((r) => r.id), ["r-1", "r-2", "r-3"]);
  assert.equal(L.queueIndex(q, "r-2"), 1);
  assert.equal(L.queueIndex(q, "r-9"), -1);
  assert.equal(L.requestById(q, "r-3").id, "r-3");
  assert.equal(L.requestById(q, "nope"), null);
  assert.deepEqual(L.sortRequests(null), []);
  assert.deepEqual(L.sortRequests([{ id: 7 }, null]), [], "an entry without a string id is dropped");
});

test("the click guard is 600 ms and never one millisecond less", () => {
  assert.equal(L.CLICK_GUARD_MS, 600);
  assert.equal(L.clickAllowed(1000 + 599, 1000), false);
  assert.equal(L.clickAllowed(1000 + 600, 1000), true);
  assert.equal(L.clickAllowed(1000, 1000), false);
  assert.equal(L.clickAllowed(1000, 0), false, "no shown time, no decision");
  assert.equal(L.clickAllowed(1000, undefined), false);
});

test("click evidence has the contract's five fields and no more", () => {
  const ev = JSON.parse(L.clickEvidence(1840, 1000, 412.7, 88.2, "mouse"));
  assert.deepEqual(Object.keys(ev).sort(), ["msSinceShown", "pointer", "surface", "x", "y"]);
  assert.equal(ev.surface, "widget");
  assert.equal(ev.pointer, "mouse");
  assert.equal(ev.msSinceShown, 840);
  assert.equal(ev.x, 413);
  assert.equal(ev.y, 88);
  assert.equal(JSON.parse(L.clickEvidence(900, 1000, 0, 0, "keyboard")).msSinceShown, 0,
    "a clock that went backwards never reports a negative delay");
  assert.equal(JSON.parse(L.clickEvidence(900, 1000, 0, 0, "keyboard")).pointer, "keyboard");
  assert.equal(JSON.parse(L.clickEvidence(1, 0, 0, 0, "evil")).pointer, "mouse");
  assert.equal(L.pointerName(1), "mouse");
  assert.equal(L.pointerName(2), "touch");
  assert.equal(L.pointerName(4), "pen");
});

test("questions: options, single and multi-select answers", () => {
  const q = { question: "Which branch?", multiSelect: false,
              options: [{ label: "kde", description: "" }, { label: "main", description: "" }] };
  assert.deepEqual(L.optionsOf(q).map((o) => o.label), ["kde", "main"]);
  assert.deepEqual(L.optionsOf({ options: [{ label: "" }] }), []);
  assert.deepEqual(L.optionsOf(null), []);
  const questions = [q, { question: "Which checks?", multiSelect: true, options: [] }];
  assert.equal(L.answersJson(questions, {}), "", "incomplete answers send nothing");
  assert.equal(L.answersJson(questions, { "Which branch?": "kde" }), "",
    "one unanswered question blocks the answer");
  const both = JSON.parse(L.answersJson(questions,
    { "Which branch?": "kde", "Which checks?": ["unit tests", "QML smoke test"] }));
  assert.deepEqual(both, { "Which branch?": "kde", "Which checks?": "unit tests, QML smoke test" });
  assert.equal(L.answersJson([], {}), "");
  assert.equal(L.answersJson([{ question: "" }], { "": "x" }), "");
});

test("a launch request is only built from a complete, absolute form", () => {
  const good = { harness: "fcc-claude", machine: "local", project: "coucou",
                 cwd: "/home/dev/src/coucou-kde", workspace: "w1", prompt: "  Run the tests  " };
  const req = JSON.parse(L.launchRequest(good));
  assert.deepEqual(req, {
    harness: "fcc-claude", machine: "local", project: "coucou",
    cwd: "/home/dev/src/coucou-kde", workspace: "w1", worktree: null, model: null,
    prompt: "Run the tests", name: null
  });
  assert.equal(L.launchRequest({ ...good, harness: "" }), "");
  assert.equal(L.launchRequest({ ...good, machine: "" }), "");
  assert.equal(L.launchRequest({ ...good, cwd: "relative/path" }), "");
  assert.equal(L.launchRequest({ ...good, cwd: "" }), "");
  assert.equal(L.launchRequest({ ...good, prompt: "   " }), "");
  assert.equal(L.launchRequest({}), "");
  assert.equal(L.launchRequest({ ...good, prompt: "x".repeat(9000) }).length > 8000, true,
    "a long prompt is capped, not refused");
  const minimal = JSON.parse(L.launchRequest({ harness: "claude", machine: "local", cwd: "/tmp", prompt: "hi" }));
  assert.equal(minimal.project, null);
  assert.equal(minimal.workspace, null);
});

test("the reply box sends one clean line, or nothing", () => {
  assert.equal(L.replyText("  hello\u0000 world  "), "hello  world");
  assert.equal(L.replyText("\n\n\t "), "");
  assert.equal(L.replyText(undefined), "");
  assert.equal(L.replyText(null), "");
  assert.equal(L.replyText("a".repeat(3000)).length, 2000);
});

test("only the contract's named keys can be sent", () => {
  for (const key of ["up", "down", "left", "right", "enter", "esc", "tab", "y", "n", "1", "9"])
    assert.equal(L.keyAllowed(key), true, key);
  for (const key of ["ctrl+c", "", "Y", "Enter", "10", "space"])
    assert.equal(L.keyAllowed(key), false, key);
});

test("a grid sheet is walked row by row, a strip along its one row", () => {
  const grid = { frameW: 10, frameH: 20, count: 32, cols: 8 };
  assert.deepEqual(L.frameOrigin(grid, 7), { x: 70, y: 0 });
  assert.deepEqual(L.frameOrigin(grid, 8), { x: 0, y: 20 });
  assert.deepEqual(L.frameOrigin(grid, 31), { x: 70, y: 60 });
  assert.deepEqual(L.frameOrigin({ frameW: 10, frameH: 20, count: 8 }, 7), { x: 70, y: 0 });
  assert.deepEqual(L.frameOrigin({ frameW: 10, frameH: 20, count: 8 }, -1), { x: 70, y: 0 });
});

test("frame timing follows the sheet's ticks, and the state picks a sheet", () => {
  assert.equal(L.frameMs({ delays: [12, 6], count: 2 }), 200);
  assert.equal(L.frameMs({ delays: [12, 6], count: 2 }, 1), 100);
  assert.equal(L.frameMs({ fps: 4, count: 4 }), 250);
  assert.equal(L.frameMs(null), 250);
  assert.equal(L.frameMs({ delays: [0], count: 1 }), 16, "never faster than a frame");
  assert.equal(L.animFor("working", { idle: {}, atk: {}, magic_standby: {}, magic_atk: {} }), "magic_standby");
  assert.equal(L.animFor("blocked", { idle: {}, standby: {} }), "standby");
  assert.equal(L.animFor("working", { idle: {}, atk: {} }), "idle", "never the dash across the screen");
  assert.equal(L.animFor("done", { idle: {} }), "idle");
  assert.equal(L.moodSheet("happy", { win: {} }), "win");
  assert.equal(L.moodSheet("alert", { jump: {} }), "jump");
  assert.equal(L.moodSheet("nope", { win: {} }), "");
  assert.equal(L.moodSheet("happy", null), "");
});

test("sprite placement keeps the character's size and feet", () => {
  const idle = { frameW: 202, frameH: 254, charH: 233, anchor: [110, 219] };
  const win = { frameW: 374, frameH: 171, anchor: [226, 113] };
  const big = L.framePlace(win, idle, 200, 200);
  assert.ok(big.zoom <= 200 / 202 + 1e-9);
  const icon = L.iconPlace(win, idle, 40, 24);
  assert.ok(icon.zoom > 0);
  assert.ok(icon.x < 40 && icon.x > -100);
  assert.deepEqual(L.iconPlace({ frameW: 10, frameH: 10, count: 1 }, { frameW: 10, frameH: 10, count: 1 }, 10, 10).zoom, 1);
});

test("three slaps in under two seconds make it dizzy", () => {
  let r = L.slap([], 1000);
  assert.deepEqual(r, { times: [1000], dizzy: false });
  r = L.slap([1000], 1500);
  assert.deepEqual(r, { times: [1000, 1500], dizzy: false });
  r = L.slap([1000, 1500], 1900);
  assert.deepEqual(r, { times: [], dizzy: true });
  r = L.slap([1000, 1500], 4000);
  assert.deepEqual(r, { times: [4000], dizzy: false }, "old slaps do not count");
});

test("the sound map names files that exist in coucou-lab", () => {
  assert.deepEqual(L.SOUNDS, { request: "approval", done: "finish", error: "error", send: "send" });
});

test("the drawer's side follows a left or right edge, and stays for the others", () => {
  assert.equal(L.drawerSide("left"), "left");
  assert.equal(L.drawerSide("bottom-left"), "left");
  assert.equal(L.drawerSide("top-right"), "right");
  assert.equal(L.drawerSide("right"), "right");
  assert.equal(L.drawerSide("top"), "");
  assert.equal(L.drawerSide("bottom"), "");
  assert.equal(L.drawerSide(""), "");
  assert.equal(L.drawerSide(undefined), "");
  assert.equal(L.drawerSide("sideways"), "");
});
