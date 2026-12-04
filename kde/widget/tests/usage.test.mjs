// The usage gauge's pure half: thresholds, bar fractions and the sentences
// around a plan (contents/code/usage.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/usage.js", import.meta.url), "utf8").replace(".pragma library", "");
const U = new Function(`${src}; return { tone, fraction, percentText, resetText, agoText, planView, views };`)();

const at = (iso) => Date.parse(iso);
const NOW = at("2026-12-04T16:00:00Z");

test("amber from 75 %, red from 90 %", () => {
    assert.equal(U.tone(0), "plain");
    assert.equal(U.tone(74.9), "plain");
    assert.equal(U.tone(75), "warn");
    assert.equal(U.tone(89.9), "warn");
    assert.equal(U.tone(90), "bad");
    assert.equal(U.tone(100), "bad");
});

test("a bar is filled by the percentage and never past its end", () => {
    assert.equal(U.fraction(0), 0);
    assert.equal(U.fraction(41.5), 0.415);
    assert.equal(U.fraction(150), 1);
    assert.equal(U.fraction(-3), 0);
    assert.equal(U.fraction("x"), 0);
    assert.equal(U.percentText(41.4), "41%");
    assert.equal(U.percentText(12.5), "13%");
    assert.equal(U.percentText(150), "100%");
    assert.equal(U.percentText(NaN), "");
});

test("a reset time becomes the shortest true sentence", () => {
    assert.equal(U.resetText("2026-12-04T19:00:00Z", NOW), "resets in 3 h");
    assert.equal(U.resetText("2026-12-04T16:45:00Z", NOW), "resets in 45 min");
    // Rounded, so 90 minutes reads as two hours, not "1 h".
    assert.equal(U.resetText("2026-12-04T17:30:00Z", NOW), "resets in 2 h");
    assert.equal(U.resetText("2026-12-06T04:00:00Z", NOW), "resets in 36 h");
    assert.equal(U.resetText("2026-12-09T16:00:00Z", NOW), "resets in 5 d");
    // A window the daemon should have dropped, and a source with no reset time.
    assert.equal(U.resetText("2026-12-04T15:59:00Z", NOW), "");
    assert.equal(U.resetText(undefined, NOW), "");
    assert.equal(U.resetText("soon", NOW), "");
});

test("a stale plan says how old its numbers are", () => {
    assert.equal(U.agoText("2026-12-04T15:30:00Z", NOW), "as of 30 min ago");
    assert.equal(U.agoText("2026-12-04T13:00:00Z", NOW), "as of 3 h ago");
    assert.equal(U.agoText("2026-12-02T16:00:00Z", NOW), "as of 2 d ago");
    assert.equal(U.agoText("2026-12-04T15:59:40Z", NOW), "just now");
    assert.equal(U.agoText("", NOW), "");
    assert.equal(U.agoText(undefined, NOW), "");
});

test("a plan becomes its label, one bar per window and its age", () => {
    const plan = {
        id: "claude", label: "Claude", source: "screen",
        asOf: "2026-12-04T15:45:00Z", stale: true,
        windows: [
            { label: "5h", usedPct: 41, resetsAt: "2026-12-04T19:00:00Z" },
            { label: "7d", usedPct: 44 }
        ]
    };
    const view = U.planView(plan, NOW);
    assert.equal(view.id, "claude");
    assert.equal(view.label, "Claude");
    assert.equal(view.stale, true);
    assert.equal(view.asOfText, "as of 15 min ago");
    assert.deepEqual(view.windows.map(w => w.label), ["5h", "7d"]);
    assert.deepEqual(view.windows.map(w => w.percent), ["41%", "44%"]);
    assert.deepEqual(view.windows.map(w => w.reset), ["resets in 3 h", ""]);
    assert.equal(view.windows[0].tone, "plain");
    assert.equal(view.windows[0].fraction, 0.41);
});

test("a plan without a window to show is dropped, and so is a broken one", () => {
    assert.deepEqual(U.views([], NOW), []);
    assert.deepEqual(U.views(undefined, NOW), []);
    assert.deepEqual(U.views([null, "x", 7], NOW), []);
    assert.deepEqual(U.views([{ id: "claude", windows: [] }], NOW), []);
    assert.deepEqual(U.views([{ id: "claude", windows: [{ usedPct: "x" }] }], NOW), []);
    // A missing label falls back to the id; a missing id is still drawable.
    const one = U.views([{ id: "codex", windows: [{ label: "5h", usedPct: 12.5 }] }], NOW);
    assert.equal(one.length, 1);
    assert.equal(one[0].label, "codex");
});

test("two plans keep the daemon's order and their own thresholds", () => {
    const views = U.views([
        { id: "claude", label: "Claude", asOf: "2026-12-04T15:59:00Z", stale: false,
          windows: [{ label: "7d", usedPct: 76 }] },
        { id: "codex", label: "Codex", asOf: "2026-12-04T15:59:00Z", stale: false,
          windows: [{ label: "5h", usedPct: 95, resetsAt: "2026-12-04T21:00:00Z" }] }
    ], NOW);
    assert.deepEqual(views.map(v => v.id), ["claude", "codex"]);
    assert.equal(views[0].windows[0].tone, "warn");
    assert.equal(views[1].windows[0].tone, "bad");
    assert.equal(views[1].windows[0].reset, "resets in 5 h");
    assert.equal(views[0].stale, false);
});
