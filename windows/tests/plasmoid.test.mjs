// The Plasma widget's pure half (linux/plasma/org.coucou.lab/contents/code/lab.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";

const src = readFileSync(new URL("../../linux/plasma/org.coucou.lab/contents/code/lab.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["quote", "herdrCommand", "validPane", "actionCommand", "screenTail", "listOf", "idFor",
  "projectNote", "leaderDir", "animFor", "frameOrigin", "overallState", "senderOf",
  "framePlace", "iconPlace", "agentEvents", "slap", "moodSheet", "MOODS",
  "senderLabel", "isBulk", "highlightTone", "mailSections", "mailAccounts", "accountLabel", "whenLabel",
  "appCommand",
  "partyChoices", "agendaDays", "MOOGLES", "frameMs", "mailGlance", "sortDeadlines", "dueLabel", "githubUrl", "GITHUB_COMMAND", "MOOD_SOUNDS"];
const Lab = new Function(`${src}; return { ${names.join(",")} };`)();

test("a quoted word reaches the program unchanged, whatever is in it", () => {
  for (const evil of ["a b", "it's", "$(id)", "`id`", "; rm -rf x", "\"$HOME\"", "-rf", "a'\\''b"]) {
    assert.equal(execFileSync("sh", ["-c", `printf %s ${Lab.quote(evil)}`]).toString(), evil, evil);
  }
});

test("actions build only for a well-formed pane and known keys", () => {
  assert.equal(Lab.actionCommand("focus", "w2:p4; id", ""), "");
  assert.equal(Lab.actionCommand("key", "w2:p4", "ctrl+c"), "", "only the answer keys");
  assert.match(Lab.actionCommand("key", "w2:p4", "esc"), /'pane' 'send-keys' 'w2:p4' 'esc'$/);
  assert.match(Lab.actionCommand("focus", "w2:pA", ""), /'agent' 'focus' 'w2:pA'$/);
  assert.equal(Lab.actionCommand("reply", "w2:p4", "  \n "), "", "an empty reply sends nothing");
  assert.match(Lab.actionCommand("reply", "w2:p4", "one\ntwo"), /'one two'$/, "one click, one line");
  assert.equal(Lab.actionCommand("nope", "w2:p4", ""), "");
});

test("a grid sheet is walked row by row, a strip along its one row", () => {
  const grid = { frameW: 10, frameH: 20, count: 32, cols: 8 };
  assert.deepEqual(Lab.frameOrigin(grid, 7), { x: 70, y: 0 });
  assert.deepEqual(Lab.frameOrigin(grid, 8), { x: 0, y: 20 });
  assert.deepEqual(Lab.frameOrigin(grid, 31), { x: 70, y: 60 });
  assert.deepEqual(Lab.frameOrigin({ frameW: 10, frameH: 20, count: 8 }, 7), { x: 70, y: 0 });
});

test("the leader, its animation and the lab's state", () => {
  assert.equal(Lab.leaderDir({ active: "b", party: ["a"], members: [{ id: "a" }, { id: "b", character: "bee" }] }, "leader"), "bee");
  assert.equal(Lab.leaderDir({ party: [] }, "leader"), "");
  assert.equal(Lab.animFor("working", { idle: {}, atk: {}, magic_standby: {}, magic_atk: {} }), "magic_standby", "casting stays in place");
  assert.equal(Lab.animFor("blocked", { idle: {}, standby: {} }), "standby");
  assert.equal(Lab.animFor("working", { idle: {}, atk: {} }), "idle", "never the dash across the screen");
  assert.equal(Lab.animFor("done", { idle: {} }), "idle");
  assert.equal(Lab.overallState([{ agent_status: "working" }, { agent_status: "blocked" }]), "blocked");
  assert.equal(Lab.overallState([]), "idle");
});

test("screen tail, project notes and senders", () => {
  assert.equal(Lab.screenTail("a\n\nb\n  \nc\n\n\n", 2), "b\nc");
  const reg = JSON.stringify({ projects: [{ id: "phd", label: "PhD", note: "thesis" }] });
  assert.equal(Lab.projectNote(reg, "PhD"), "thesis");
  assert.equal(Lab.projectNote("", "PhD"), "");
  assert.equal(Lab.senderOf("Ann B <a@b.c>"), "Ann B");
  assert.deepEqual(Lab.listOf('{"result":{"panes":[1]}}', "panes"), [1]);
  assert.deepEqual(Lab.listOf("junk", "panes"), []);
});

test("the companion reacts to changes, not to what it first sees", () => {
  const a = (pane_id, agent_status) => ({ pane_id, agent_status });
  assert.deepEqual(Lab.agentEvents([], [a("1", "blocked")]), { finished: 0, blocked: 0, started: 0 });
  assert.deepEqual(
    Lab.agentEvents([a("1", "working"), a("2", "idle"), a("3", "working")],
                    [a("1", "done"), a("2", "working"), a("3", "blocked")]),
    { finished: 1, blocked: 1, started: 1 });
  assert.deepEqual(Lab.agentEvents([a("1", "done")], [a("1", "idle")]), { finished: 0, blocked: 0, started: 0 });
});

test("three quick slaps make it dizzy; slow ones do not", () => {
  let r = Lab.slap([], 0); r = Lab.slap(r.times, 500); r = Lab.slap(r.times, 900);
  assert.equal(r.dizzy, true);
  assert.deepEqual(r.times, []);
  r = Lab.slap([], 0); r = Lab.slap(r.times, 2000); r = Lab.slap(r.times, 4000);
  assert.equal(r.dizzy, false);
});

test("every reaction finds a sheet the unit has", () => {
  const unit = { idle: 1, win: 1, jump: 1, standby: 1, dead: 1, dying: 1, magic_standby: 1 };
  for (const mood of Object.keys(Lab.MOODS)) assert.ok(Lab.moodSheet(mood, unit) in unit, mood);
  assert.equal(Lab.moodSheet("happy", { idle: 1 }), "", "falls back to the state's own animation");
});

test("a bigger animation frame keeps the character's size and feet", () => {
  const idle = { frameW: 200, frameH: 200, anchor: [100, 180] };
  const wide = { frameW: 1500, frameH: 400, anchor: [900, 360] };
  const a = Lab.framePlace(idle, idle, 100, 100), b = Lab.framePlace(wide, idle, 100, 100);
  assert.equal(a.zoom, b.zoom);
  assert.equal(a.x + 100 * a.zoom, b.x + 900 * b.zoom);
  assert.equal(a.y + 180 * a.zoom, b.y + 360 * b.zoom);
});

test("senders read like names", () => {
  assert.equal(Lab.senderLabel("ada.lovelace@example.org"), "Ada Lovelace");
  assert.equal(Lab.senderLabel("news@news.idealo.com"), "Idealo");
  assert.equal(Lab.senderLabel("Ann B <a@b.c>"), "Ann B");
});

test("mail sorts into who matters, everyone else, and bulk", () => {
  const hl = [{ match: "example.org", tone: "violet" }];
  const m = (from, extra) => ({ from, account: "mpip", is_read: false, role: "inbox", ...extra });
  const items = [
    m("a@lab.example.org"), m("friend@gmail.com", { account: "gmail" }),
    m("newsletter@setcor.org"), m("service-web-umfragen@svc.example.org"),
    m("me@uni.example.org", { role: "sent" }), m("b@example.org", { is_read: true }),
  ];
  const all = Lab.mailSections(items, hl, { account: "", unreadOnly: false });
  assert.deepEqual(all.map((s) => [s.key, s.items.length, s.unread]),
    [["priority", 2, 1], ["others", 1, 1], ["bulk", 2, 2]]);
  assert.deepEqual(Lab.mailSections(items, hl, { account: "gmail", unreadOnly: false }).map((s) => s.key), ["others"]);
  assert.equal(Lab.mailSections(items, hl, { account: "", unreadOnly: true })[0].items.length, 1);
  assert.deepEqual(Lab.mailAccounts(items).map((a) => a.id), ["gmail", "mpip"]);
  assert.equal(Lab.accountLabel("gmail-dv3lozad"), "Gmail");
  assert.equal(Lab.accountLabel("jgu"), "JGU");
});

test("when a message came, said briefly", () => {
  const now = new Date(2026, 10, 27, 20, 0);
  assert.equal(Lab.whenLabel(new Date(2026, 10, 27, 9, 5).toISOString(), now), "09:05");
  assert.equal(Lab.whenLabel(new Date(2026, 10, 26, 23, 0).toISOString(), now), "Yesterday");
  assert.equal(Lab.whenLabel(new Date(2026, 10, 2).toISOString(), now), "2 Nov");
});

test("an app page is asked for by name only", () => {
  assert.match(Lab.appCommand("page", "general"), /coucou --open 'general'/);
  assert.equal(Lab.appCommand("page", "x; id"), "");
});

test("the agenda starts today, deadlines lead with the overdue", () => {
  const agenda = [{ key: "2026-11-26", label: "Thu", events: [{}] }, { key: "2026-11-27", label: "Fri", events: [{}, {}] },
                  { key: "2026-11-30", label: "Mon", events: [{}, {}] }];
  const days = Lab.agendaDays(agenda, new Date(2026, 10, 27, 9), 3);
  assert.deepEqual(days.map((d) => [d.label, d.events.length]), [["Today", 2], ["Mon", 1]]);
  assert.deepEqual(Lab.sortDeadlines([{ days_left: 4 }, { days_left: -2 }]).map((d) => d.days_left), [-2, 4]);
  assert.equal(Lab.dueLabel(-7), "7 d overdue");
});

test("a notification opens its own page, and nowhere but GitHub", () => {
  assert.equal(Lab.githubUrl({ repo: "a/b", url: "https://api.github.com/repos/a/b/pulls/3" }), "https://github.com/a/b/pull/3");
  assert.equal(Lab.githubUrl({ repo: "a/b", url: "https://evil.example/x" }), "https://github.com/a/b");
  assert.equal(Lab.githubUrl({}), "https://github.com/notifications");
});

test("every reaction's sound is one of the original's", () => {
  for (const [event, name] of Object.entries(Lab.MOOD_SOUNDS))
    assert.ok(readFileSync(new URL(`../../NotchBuddy/Resources/sounds/${name}.wav`, import.meta.url)).length > 44, event);
});

test("a picked companion holds only while it is in the party", () => {
  const api = { active: "a", party: ["a", "b"], members: [{ id: "a", name: "A" }, { id: "b", name: "B" }] };
  assert.equal(Lab.leaderDir(api, "b"), "b");
  assert.equal(Lab.leaderDir(api, "gone"), "a");
  assert.equal(Lab.leaderDir(api, "leader"), "a");
  assert.equal(Lab.leaderDir(api, ""), Lab.MOOGLES[0].id, "a Moogle unless another is picked");
  assert.equal(Lab.leaderDir(null, Lab.MOOGLES[1].id), Lab.MOOGLES[1].id);
  assert.equal(Lab.frameMs({ count: 2, delays: [30, 6] }, 1), 100);
  assert.equal(Lab.frameMs({ count: 4, fps: 4 }, 0), 250);
  assert.deepEqual(Lab.partyChoices(api), [{ id: "a", name: "A" }, { id: "b", name: "B" }]);
});

test("the panel icon is sized by the character, with its feet on the floor", () => {
  const idle = { frameW: 300, frameH: 260, charH: 100, anchor: [200, 220] };
  const at = Lab.iconPlace(idle, idle, 30, 30);
  assert.equal(at.zoom, 30 * 1.15 / 100);
  assert.equal(at.x + 200 * at.zoom, 15);
  assert.ok(Math.abs(at.y + 220 * at.zoom - 28.8) < 1e-9);
});

test("the Home tab shows priority mail first and never newsletters", () => {
  const messages = [
    { id: 1, from: "News <newsletter@example.org>", subject: "n", is_read: false, date: "2026-11-30T10:00:00Z" },
    { id: 2, from: "Ada Lovelace <ada@example.org>", subject: "a", is_read: true, date: "2026-11-30T09:00:00Z" },
    { id: 3, from: "Grace Hopper <grace@example.org>", subject: "g", is_read: false, date: "2026-11-30T08:00:00Z" },
  ];
  const got = Lab.mailGlance(messages, [{ match: "grace@example.org", tone: "red" }], 5);
  assert.deepEqual(got.map((m) => m.id), [3, 2]);
  assert.equal(Lab.mailGlance(messages, [], 1).length, 1);
});
