// The recap's pure half: totals in words, the per-day bars, the breakdowns and
// the week's dates (contents/code/recap.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/recap.js", import.meta.url), "utf8").replace(".pragma library", "");
const R = new Function(`${src}; return { RANGES, workedText, hoursText, approvalCount,
    totalRows, rangeLabel, hasActivity, dayBars, maxValue, share, barHeight, dayLabel,
    weekRange, factLines, breakdown, failureText };`)();

const stats = {
    range: "week", from: "2026-11-30", to: "2026-12-04",
    totals: {
        sessions: 12, errors: 1, workedSeconds: 24840, hoursWorked: 6.9,
        approvals: { allow: 9, deny: 1, rule: 2, terminal: 0, expired: 0, gone: 0 },
        questions: 3
    },
    byHarness: [{ harness: "claude", sessions: 8, errors: 0, workedSeconds: 18000 },
                { harness: "codex", sessions: 2, errors: 1, workedSeconds: 3000 }],
    byMachine: [{ machine: "local", label: "This computer", sessions: 10, errors: 1, workedSeconds: 20000 }],
    byProject: [{ project: "coucou", sessions: 7, errors: 0, workedSeconds: 15000 }],
    byDay: [{ date: "2026-11-30", sessions: 3, errors: 0 },
            { date: "2026-12-01", sessions: 0, errors: 0 },
            { date: "2026-12-02", sessions: 5, errors: 1 }],
    busiestHour: 14,
    longestSession: { seconds: 7200, harness: "claude", machine: "local", project: "coucou" }
};

test("seconds in words, with a minute that rounds up carried", () => {
    assert.equal(R.workedText(0), "0 min");
    assert.equal(R.workedText(42 * 60), "42 min");
    assert.equal(R.workedText(3600), "1 h");
    assert.equal(R.workedText(6 * 3600 + 48 * 60), "6 h 48 min");
    assert.equal(R.workedText(3599), "1 h");
    assert.equal(R.workedText(-5), "0 min");
    assert.equal(R.workedText(null), "0 min");
    assert.equal(R.hoursText({ hoursWorked: 6.9 }), "6.9 h");
    assert.equal(R.hoursText({ hoursWorked: 6 }), "6.0 h");
    assert.equal(R.hoursText({ workedSeconds: 5400 }), "1 h 30 min");
});

test("the five totals, and decisions added over all six outcomes", () => {
    assert.equal(R.approvalCount(stats.totals.approvals), 12);
    assert.equal(R.approvalCount({ allow: 2, deny: "x" }), 2);
    assert.equal(R.approvalCount(null), 0);
    assert.deepEqual(R.totalRows(stats).map((row) => row.value),
        ["12", "6.9 h", "12", "3", "1"]);
    assert.deepEqual(R.totalRows(stats).map((row) => row.label),
        ["Sessions", "With agents", "Decisions", "Answers", "Errors"]);
    assert.deepEqual(R.totalRows(null).map((row) => row.value), ["0", "0 min", "0", "0", "0"]);
});

test("a range has activity when any kind of work is in it", () => {
    assert.equal(R.hasActivity(stats), true);
    assert.equal(R.hasActivity({ totals: { sessions: 0, errors: 0, questions: 0,
        approvals: { allow: 0 } } }), false);
    assert.equal(R.hasActivity({ totals: { sessions: 0, errors: 0, questions: 0,
        approvals: { allow: 2 } } }), true);
    assert.equal(R.hasActivity(null), false);
    assert.equal(R.rangeLabel("today"), "Today");
    assert.equal(R.rangeLabel("all"), "All time");
    assert.equal(R.rangeLabel("nonsense"), "This week");
});

test("one bar per day, with a baseline for a zero day", () => {
    const bars = R.dayBars(stats.byDay);
    assert.deepEqual(bars.map((bar) => bar.date), ["2026-11-30", "2026-12-01", "2026-12-02"]);
    assert.deepEqual(bars.map((bar) => bar.total), [3, 0, 6]);
    assert.deepEqual(R.dayBars([{ sessions: 2 }, null, { date: "2026-12-03", sessions: "4" }])
        .map((bar) => [bar.date, bar.total]), [["2026-12-03", 4]]);
    assert.equal(R.maxValue(bars, "total"), 6);
    assert.equal(R.share(3, 6), 0.5);
    assert.equal(R.share(3, 0), 0);
    assert.equal(R.share(9, 6), 1);
    assert.equal(R.barHeight(0, 6, 40), 1);
    assert.equal(R.barHeight(6, 6, 40), 40);
    assert.equal(R.barHeight(3, 6, 40), 20);
    assert.equal(R.barHeight(3, 6, 0), 0);
    assert.equal(R.dayLabel("2026-12-04"), "4 Dec");
    assert.equal(R.dayLabel("sometime"), "sometime");
    assert.equal(R.dayLabel(""), "");
});

test("a week's own dates, across month and year ends", () => {
    assert.equal(R.weekRange({ weekStart: "2026-11-23", weekEnd: "2026-11-29" }),
        "23–29 Nov 2026");
    assert.equal(R.weekRange({ weekStart: "2026-11-30", weekEnd: "2026-12-06" }),
        "30 Nov – 6 Dec 2026");
    assert.equal(R.weekRange({ weekStart: "2026-12-28", weekEnd: "2027-01-03" }),
        "28 Dec 2026 – 3 Jan 2027");
    assert.equal(R.weekRange({}), "");
    assert.equal(R.weekRange(null), "");
});

test("the week's facts are lines, empty ones dropped", () => {
    assert.deepEqual(R.factLines({ facts: ["One", " ", "Two"] }), ["One", "Two"]);
    assert.deepEqual(R.factLines({}), []);
    assert.deepEqual(R.factLines(null), []);
});

test("a breakdown names its rows and gives each its share of the busiest", () => {
    const harnesses = R.breakdown(stats, "byHarness");
    assert.deepEqual(harnesses.map((row) => row.name), ["claude", "codex"]);
    assert.deepEqual(harnesses.map((row) => row.shareOfMax), [1, 0.25]);
    assert.equal(harnesses[0].worked, "5 h");
    const machines = R.breakdown(stats, "byMachine");
    assert.equal(machines[0].name, "This computer");
    assert.equal(machines[0].key, "local");
    const projects = R.breakdown(stats, "byProject");
    assert.equal(projects[0].name, "coucou");
    assert.deepEqual(R.breakdown(stats, "nothing"), []);
    assert.deepEqual(R.breakdown(null, "byHarness"), []);
});

test("a failed recap call is said in words", () => {
    assert.match(R.failureText("org.coucou.Error.Invalid", ""), /range is not one/);
    assert.equal(R.failureText("org.coucou.Error.Invalid", "bad range"), "bad range");
    assert.match(R.failureText("org.coucou.Error.Unavailable", ""), /not available right now/);
    assert.match(R.failureText("org.freedesktop.DBus.Error.NoReply", ""), /could not be read/);
});
