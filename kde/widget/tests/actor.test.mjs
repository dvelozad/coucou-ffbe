// The Camp unit animation rules (contents/code/actor.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/actor.js", import.meta.url), "utf8").replace(".pragma library", "");
const A = new Function(`${src}; return { resolve, loops, frameMs, totalMs, origin, scale, place, speedToFit, stateFor, plan, gap, pokeStrip, SHEET_BODY };`)();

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
