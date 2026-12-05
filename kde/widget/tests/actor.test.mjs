// The Camp unit animation rules (contents/code/actor.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/actor.js", import.meta.url), "utf8").replace(".pragma library", "");
const A = new Function(`${src}; return { resolve, loops, frameMs, totalMs, origin, scale, place, speedToFit, stateFor, plan, gap, pokeStrip, SHEET_BODY, emoteNames, emotePlan, emoteMarks, emoteHead };`)();

const strip = (frameW, frameH, count, extra = {}) => ({ sheet: "x.png", frameW, frameH, count, ...extra });
const MOG = {
  idle: strip(202, 254, 32, { anchor: [110, 219], delays: Array(32).fill(6) }),
  standby: strip(285, 267, 4, { cols: 4, anchor: [120, 223], delays: [10, 10, 10, 10] }),
  magic_standby: strip(254, 226, 4, { cols: 4, anchor: [151, 165] }),
  atk: strip(545, 336, 19, { cols: 8, anchor: [442, 288] }),
  win_before: strip(374, 370, 42, { cols: 8, anchor: [226, 309], delays: Array(42).fill(10) }),
  win: strip(374, 171, 4, { cols: 4, anchor: [226, 113] }),
  dying: strip(123, 134, 1, { anchor: [65, 89] }),
  limit_atk: strip(237, 230, 40, { cols: 8, anchor: [122, 142], res: 0.5 }),
};

test("a missing strip falls back the way the game's renderer does", () => {
  assert.equal(A.resolve("idle", MOG), "idle");
  assert.equal(A.resolve("dead", MOG), "dying", "no dead: the kneel");
  assert.equal(A.resolve("magic_atk", MOG), "atk");
  assert.equal(A.resolve("jump", MOG), "idle", "neither jump nor move");
  assert.equal(A.resolve("win", { idle: MOG.idle, atk: MOG.atk }), "atk", "no win: an attack once");
  assert.equal(A.resolve("win_before", { idle: MOG.idle, win: MOG.win }), "win");
  assert.equal(A.resolve("anything", MOG), "idle");
  assert.equal(A.resolve("idle", null), "");
});

test("frames last their own delays, in sixtieths of a second", () => {
  assert.equal(A.frameMs(MOG.idle, 0), 100);
  assert.equal(Math.round(A.totalMs(MOG.idle)), 3200);
  assert.equal(A.frameMs(MOG.win, 1), 250, "no delays: the fps, else 4");
  assert.equal(Math.round(A.totalMs(MOG.win_before)), 7000);
});

test("grid sheets are read row by row", () => {
  assert.deepEqual(A.origin(MOG.idle, 5), { x: 5 * 202, y: 0 });
  assert.deepEqual(A.origin(MOG.atk, 9), { x: 1 * 545, y: 336 });
  assert.deepEqual(A.origin(MOG.atk, 19), { x: 0, y: 0 }, "wraps");
});

test("every strip of a unit has one density, and half-resolution strips are doubled", () => {
  const s = A.scale(MOG.idle, 70, 1.2);
  assert.ok(Math.abs(s - (70 * 1.2) / 240) < 1e-9);
  assert.equal(A.scale(MOG.atk, 70, 1.2), s);
  assert.equal(A.scale(MOG.limit_atk, 70, 1.2), s * 2);
  // A taller unit is taller on screen at the same density.
  assert.ok(A.scale(MOG.idle, 125, 1.2) > s);
});

test("the feet stay on one point whatever the strip", () => {
  const s = A.scale(MOG.idle, 70, 1);
  for (const name of ["idle", "standby", "atk", "win", "dying"]) {
    const p = A.place(MOG[name], A.scale(MOG[name], 70, 1), 100, 200);
    const a = MOG[name].anchor;
    assert.ok(Math.abs(p.x + a[0] * s - 100) < 1e-9 && Math.abs(p.y + a[1] * s - 200) < 1e-9, name);
  }
});

test("a long victory intro is sped up to fit, a short one is left alone", () => {
  assert.ok(Math.abs(A.speedToFit(MOG.win_before, 1100) - 7000 / 1100) < 1e-9);
  assert.equal(A.speedToFit(MOG.standby, 1100), 1);
});

test("session states map onto companion states", () => {
  assert.equal(A.stateFor("working"), "working");
  assert.equal(A.stateFor("blocked", "approval"), "waiting");
  assert.equal(A.stateFor("done", null, false), "success");
  assert.equal(A.stateFor("done", null, true), "idle");
  assert.equal(A.stateFor("error"), "error");
  assert.equal(A.stateFor("whatever"), "idle");
  assert.equal(A.plan("working").loop, "magic_standby");
  assert.equal(A.plan("waiting").badge, "!");
  assert.equal(A.plan("nonsense").loop, "idle");
  for (const s of ["idle", "working", "waiting", "success", "error", "asleep"]) assert.ok(A.loops(A.plan(s).loop), s);
});

test("flourish gaps and pokes are bounded", () => {
  assert.equal(A.gap(6000, 12000, 0), 6000);
  assert.equal(A.gap(6000, 12000, 1), 12000);
  assert.equal(A.gap(6000, 12000, 7), 12000);
  assert.deepEqual(A.pokeStrip(0.1, MOG), { strip: "atk", maxMs: 2000 });
  assert.deepEqual(A.pokeStrip(0.9, MOG), { strip: "win", maxMs: 1500 });
});

// ── Emotes ──────────────────────────────────────────────────────────────────

test("every reaction the daemon sends has an emote, and off draws none", () => {
  const moods = ["greet", "happy", "alert", "gulp", "sleep", "wake", "dizzy", "love", "annoyed"];
  assert.deepEqual(A.emoteNames().sort(), moods.slice().sort());
  for (const name of moods) {
    const plan = A.emotePlan(name, "full");
    assert.ok(plan, name);
    assert.equal(plan.name, name);
  }
  assert.equal(A.emotePlan("love", "off"), null);
  assert.equal(A.emotePlan("nope", "full"), null);
  assert.equal(A.emotePlan("love", "full").kind, "heart");
  assert.equal(A.emotePlan("dizzy", "full").kind, "star");
  assert.equal(A.emotePlan("happy", "full").kind, "spark");
});

test("calm shortens, shrinks and thins an emote, but never empties it", () => {
  const full = A.emotePlan("happy", "full");
  const calm = A.emotePlan("happy", "calm");
  assert.ok(calm.ms < full.ms);
  assert.ok(calm.ms >= 300, "a calm emote still lasts long enough to see");
  assert.ok(calm.scale < full.scale);
  assert.ok(calm.count < full.count && calm.count >= 1);
  // A one-mark emote keeps its one mark; wake has none to thin.
  assert.equal(A.emotePlan("alert", "calm").count, 1);
  assert.equal(A.emotePlan("wake", "full").count, 0);
  assert.equal(A.emotePlan("wake", "calm").count, 0);
  // The level never changes what the emote is: only how big and how long.
  for (const name of A.emoteNames()) {
    assert.equal(A.emotePlan(name, "calm").kind, A.emotePlan(name, "full").kind, name);
    assert.ok(A.emotePlan(name, "calm").ms <= A.emotePlan(name, "full").ms, name);
    assert.ok(A.emotePlan(name, "calm").count <= A.emotePlan(name, "full").count, name);
  }
  // An unrecognised level is the full one, never a silent no-op.
  assert.deepEqual(A.emotePlan("love", ""), A.emotePlan("love", "full"));
  // Sleep and dizzy still get at least one mark when thinned.
  assert.equal(A.emotePlan("sleep", "calm").count, 1);
  assert.ok(A.emotePlan("dizzy", "calm").count >= 1);
});

test("marks are deterministic, fanned and staggered", () => {
  const love = A.emotePlan("love", "full");
  const marks = A.emoteMarks(love);
  assert.equal(marks.length, love.count);
  assert.deepEqual(marks, A.emoteMarks(love), "the same emote looks the same");
  assert.deepEqual(marks.map((m) => m.dx), [-0.3, 0, 0.3]);
  assert.deepEqual(marks.map((m) => m.delay), [0, 90, 180]);
  assert.ok(marks.every((m) => Math.abs(m.dx) <= love.spread));
  assert.ok(marks.every((m) => m.size > 0 && m.size <= 1));
  assert.ok(marks.every((m) => m.rise === love.rise), "each mark rises as far as the plan says");
  assert.deepEqual(A.emoteMarks(A.emotePlan("wake", "full")), []);
  assert.deepEqual(A.emoteMarks(null), []);
});

test("no emote is still sending marks after it clears", () => {
  for (const level of ["full", "calm"]) {
    for (const name of A.emoteNames()) {
      const plan = A.emotePlan(name, level);
      const delays = A.emoteMarks(plan).map((m) => m.delay);
      if (delays.length === 0)
        continue;
      assert.ok(Math.max(...delays) < plan.ms / 2, `${name} at ${level}`);
      assert.ok(Math.max(...delays) >= 0, name);
    }
  }
});

test("dizzy's stars sit on a squashed ring and z's follow one another", () => {
  const plan = A.emotePlan("dizzy", "full");
  const stars = A.emoteMarks(plan);
  assert.equal(stars.length, 3);
  for (const star of stars) {
    const onRing = (star.dx / plan.spread) ** 2 + (star.dy / (plan.spread * 0.4)) ** 2;
    assert.ok(Math.abs(onRing - 1) < 1e-9, "on the ellipse");
  }
  assert.equal(new Set(stars.map((s) => `${s.dx.toFixed(3)}|${s.dy.toFixed(3)}`)).size, 3);

  const zeds = A.emoteMarks(A.emotePlan("sleep", "full"));
  assert.deepEqual(zeds.map((z) => z.delay), [0, 500]);
});

test("the emote layer stays inside a box with no room above the head", () => {
  // A tall item: the layer sits on the head, as it should.
  assert.equal(A.emoteHead(500, 100), 400);
  assert.equal(A.emoteHead(500, 100), 500 - 100);
  // The companion boxes: the body is the whole item, so the layer moves down
  // far enough that the tallest mark (the alert "!") is still visible.
  const tight = A.emoteHead(100, 100);
  assert.equal(tight, 38);
  assert.ok(tight - 0.34 * 100 >= 0, "the alert mark is inside the top edge");
  assert.equal(A.emoteHead(0, 0), 0.38, "a degenerate box still has a sane origin");
});
