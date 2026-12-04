// Mission Control's rows and labels (contents/code/lab.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/lab.js", import.meta.url), "utf8").replace(".pragma library", "");
const L = new Function(`${src}; return { DEFAULT_CAP, section, listOf, reachable, take, text,
    numberOrNull, ageText, whenLabel, mailWhen, mailRows, calendarRows, jobGroups,
    jobTone, goalRows, deadlineTone, deadlineWhen, deadlineRows };`)();

// Local shapes, so the test does not depend on the machine's time zone.
const stamp = (y, m, d, h, min) => `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`
    + `T${String(h).padStart(2, "0")}:${String(min).padStart(2, "0")}`;
const now = new Date(2026, 11, 4, 9, 0, 0).getTime();   // Friday 4 Dec 2026, 09:00 local

const snapshot = {
    reachable: true,
    asOf: "2026-12-04T08:55:00Z",
    mail: { unread: 3, items: [
        { from: "Ada <ada@example.org>", subject: "Re: run 4412", at: stamp(2026, 12, 4, 8, 15), id: "1" },
        { from: "Bo", subject: "Status?", at: "", when: "yesterday", id: "2" },
        { from: "Cy", subject: "Old", at: stamp(2026, 11, 20, 12, 0), id: "3" }
    ] },
    calendar: { items: [
        { title: "Group meeting", start: stamp(2026, 12, 4, 10, 0), end: stamp(2026, 12, 4, 11, 0), where: "Room 1", allDay: false },
        { title: "Lunch", start: stamp(2026, 12, 4, 12, 30), end: stamp(2026, 12, 4, 13, 30), where: "", allDay: false },
        { title: "Over", start: stamp(2026, 12, 4, 8, 0), end: stamp(2026, 12, 4, 8, 30), where: "", allDay: false },
        { title: "Tomorrow", start: stamp(2026, 12, 5, 9, 0), end: stamp(2026, 12, 5, 10, 0), where: "Lab", allDay: false },
        { title: "Monday", start: stamp(2026, 12, 7, 14, 0), end: stamp(2026, 12, 7, 15, 0), where: "", allDay: false },
        { title: "Far", start: stamp(2026, 12, 20, 9, 0), end: stamp(2026, 12, 20, 10, 0), where: "", allDay: false },
        { title: "TBD", start: "sometime", end: "", where: "", allDay: false }
    ] },
    jobs: {
        clusters: [
            { cluster: "otter", ok: true, running: 3, pending: 12, failed: 0 },
            { cluster: "raven", ok: false, running: null, pending: null, failed: 1 }
        ],
        items: [
            { cluster: "otter", name: "h-adress-nvt", state: "RUNNING", elapsed: "01:02:03" },
            { cluster: "otter", name: "h-adress-lj", state: "PENDING", elapsed: "00:01:00" },
            { cluster: "otter", name: "old-run", state: "failed", elapsed: "00:00:10" },
            { cluster: "raven", name: "fit", state: "running", elapsed: "00:10:00" },
            { cluster: "raven", name: "gone", state: "CANCELLED", elapsed: "00:00:01" }
        ]
    },
    goals: { items: [
        { title: "H-AdResS paper", done: 55, total: 100, current: "data collected", ideal: "submitted" },
        { title: "No percentage", done: null, total: null, current: "", ideal: "" },
        { title: "Over", done: 150, total: 100, current: "", ideal: "" }
    ] },
    deadlines: { items: [
        { title: "Report 2", due: "2026-12-10", dueLabel: "in 6 d", daysLeft: 6, project: "H-AdResS" },
        { title: "Overdue", due: "2026-12-01", dueLabel: "", daysLeft: -3, project: "" },
        { title: "Soon", due: "", dueLabel: "tomorrow", daysLeft: 1, project: "" },
        { title: "Today", due: "", dueLabel: "", daysLeft: 0, project: "" },
        { title: "Unknown days", due: "2026-12-31", dueLabel: "", daysLeft: null, project: "" }
    ] }
};

test("a section is there or absent, never an empty invention", () => {
    assert.equal(L.section(snapshot, "mail") !== null, true);
    assert.equal(L.section({}, "mail"), null);
    assert.equal(L.section({ jobs: [] }, "jobs"), null);
    assert.deepEqual(L.listOf({ mail: { items: "x" } }, "mail"), []);
    assert.equal(L.reachable(snapshot), true);
    assert.equal(L.reachable({ reachable: false }), false);
    assert.equal(L.reachable(null), false);
    assert.deepEqual(L.take([1, 2, 3, 4], 2), [1, 2]);
    assert.deepEqual(L.take(null, 2), []);
    assert.equal(L.take([1, 2, 3], 0).length, 0);
    assert.equal(L.DEFAULT_CAP > 0, true);
    assert.equal(L.numberOrNull(null), null);
    assert.equal(L.numberOrNull(0), 0);
    assert.equal(L.numberOrNull("3"), null);
});

test("ages, and the empty string for an unreadable time", () => {
    assert.equal(L.ageText(new Date(now - 30 * 1000).toISOString(), now), "just now");
    assert.equal(L.ageText(new Date(now - 12 * 60000).toISOString(), now), "12 min ago");
    assert.equal(L.ageText(new Date(now - 3 * 3600000).toISOString(), now), "3 h ago");
    assert.equal(L.ageText(new Date(now - 2 * 86400000).toISOString(), now), "2 d ago");
    assert.equal(L.ageText(null, now), "");
    assert.equal(L.ageText("not a date", now), "");
});

test("a calendar time: in 3 h, tomorrow 09:00, a weekday, a date", () => {
    assert.equal(L.whenLabel(stamp(2026, 12, 4, 12, 0), false, now), "in 3 h");
    assert.equal(L.whenLabel(stamp(2026, 12, 4, 9, 30), false, now), "in 30 min");
    assert.equal(L.whenLabel(stamp(2026, 12, 4, 8, 0), false, now), "08:00");
    assert.equal(L.whenLabel(stamp(2026, 12, 5, 9, 0), false, now), "tomorrow 09:00");
    assert.equal(L.whenLabel(stamp(2026, 12, 7, 14, 0), false, now), "Mon 14:00");
    assert.equal(L.whenLabel(stamp(2026, 12, 20, 9, 0), false, now), "2026-12-20 09:00");
    assert.equal(L.whenLabel(stamp(2026, 12, 4, 10, 0), true, now), "all day");
    assert.equal(L.whenLabel("sometime", false, now), "sometime");
    assert.equal(L.whenLabel("", false, now), "");
});

test("mail rows: sender, subject, when; the dashboard's label when there is no time", () => {
    const mail = L.mailRows(snapshot, now, 2);
    assert.equal(mail.unread, 3);
    assert.equal(mail.items.length, 2);
    assert.equal(mail.more, 1);
    assert.deepEqual(mail.items[0], { from: "Ada <ada@example.org>", subject: "Re: run 4412",
                                      when: "08:15", account: "" });
    assert.equal(mail.items[1].when, "yesterday");
    assert.equal(L.mailWhen({ at: stamp(2026, 11, 20, 12, 0) }, now), "2026-11-20");
    assert.equal(L.mailRows({}, now, 3), null);
    assert.equal(L.mailRows({ mail: { unread: null } }, now, 3).unread, null);
});

test("calendar rows: the next ones, earliest first, ended ones left out", () => {
    const calendar = L.calendarRows(snapshot, now, 4);
    assert.deepEqual(calendar.items.map(x => x.title), ["Group meeting", "Lunch", "Tomorrow", "Monday"]);
    assert.deepEqual(calendar.items.map(x => x.when), ["in 1 h", "in 4 h", "tomorrow 09:00", "Mon 14:00"]);
    assert.equal(calendar.items[0].where, "Room 1");
    assert.equal(calendar.more, 2);                       // Far and TBD
    assert.equal(L.calendarRows({}, now, 4), null);
    // An all-day event today is still ahead; one yesterday is not.
    const days = L.calendarRows({ calendar: { items: [
        { title: "Today", start: "2026-12-04", end: "", allDay: true },
        { title: "Past", start: "2026-12-03", end: "", allDay: true }
    ] } }, now, 4);
    assert.deepEqual(days.items.map(x => x.title), ["Today"]);
    assert.equal(days.items[0].when, "all day");
});

test("jobs, grouped by cluster with the dashboard's own counts", () => {
    const groups = L.jobGroups(snapshot, 2);
    assert.deepEqual(groups.map(g => g.cluster), ["otter", "raven"]);
    assert.deepEqual([groups[0].running, groups[0].pending, groups[0].failed], [3, 12, 0]);
    assert.equal(groups[0].ok, true);
    assert.deepEqual(groups[0].jobs.map(j => j.name), ["h-adress-nvt", "h-adress-lj"]);
    assert.equal(groups[0].more, 1);
    assert.deepEqual([groups[1].running, groups[1].pending, groups[1].failed], [null, null, 1]);
    assert.equal(groups[1].ok, false);
    assert.equal(groups[0].jobs[0].tone, "running");
    assert.equal(L.jobTone("FAILED"), "error");
    assert.equal(L.jobTone("pending"), "waiting");
    assert.equal(L.jobTone("cancelled"), "quiet");
    assert.equal(L.jobGroups({}, 2), null);
    // No summary at all: the rows are counted instead.
    const counted = L.jobGroups({ jobs: { items: [
        { cluster: "viper", state: "running" }, { cluster: "viper", state: "running" },
        { cluster: "viper", state: "pending" }
    ] } }, 4);
    assert.deepEqual([counted[0].running, counted[0].pending, counted[0].failed], [2, 1, 0]);
});

test("goals: the dashboard's mark out of a hundred, never a guessed one", () => {
    const goals = L.goalRows(snapshot, 3);
    assert.deepEqual(goals.items.map(g => g.pct), [55, null, 100]);
    assert.equal(goals.items[0].current, "data collected");
    assert.equal(goals.more, 0);
    assert.equal(L.goalRows({}, 3), null);
    assert.equal(L.goalRows({ goals: { items: [{ title: "x", done: 1, total: 0 }] } }, 3).items[0].pct, null);
});

test("deadlines: the brief's thresholds and a nearest-first order", () => {
    assert.equal(L.deadlineTone(-3), "urgent");
    assert.equal(L.deadlineTone(1), "urgent");
    assert.equal(L.deadlineTone(2), "soon");
    assert.equal(L.deadlineTone(6), "soon");
    assert.equal(L.deadlineTone(7), "normal");
    assert.equal(L.deadlineTone(null), "unknown");
    assert.equal(L.deadlineWhen(-3, "", ""), "3 d overdue");
    assert.equal(L.deadlineWhen(-1, "", ""), "1 d overdue");
    assert.equal(L.deadlineWhen(0, "", ""), "today");
    assert.equal(L.deadlineWhen(1, "", ""), "tomorrow");
    assert.equal(L.deadlineWhen(6, "in 6 d", ""), "in 6 d");
    assert.equal(L.deadlineWhen(null, "soon", "2027-01-01"), "soon");
    assert.equal(L.deadlineWhen(null, "", "2027-01-01"), "2027-01-01");
    const deadlines = L.deadlineRows(snapshot, 10);
    assert.deepEqual(deadlines.items.map(d => d.title),
        ["Overdue", "Today", "Soon", "Report 2", "Unknown days"]);
    assert.deepEqual(deadlines.items.map(d => d.tone),
        ["urgent", "urgent", "urgent", "soon", "unknown"]);
    assert.deepEqual(deadlines.items.map(d => d.when),
        ["3 d overdue", "today", "tomorrow", "in 6 d", "2026-12-31"]);
    assert.equal(L.deadlineRows({}, 10), null);
});

test("capping never invents rows and says how many are left", () => {
    const goals = L.goalRows(snapshot, 1);
    assert.equal(goals.items.length, 1);
    assert.equal(goals.more, 2);
    const deadlines = L.deadlineRows(snapshot, 2);
    assert.equal(deadlines.items.length, 2);
    assert.equal(deadlines.more, 3);
});
