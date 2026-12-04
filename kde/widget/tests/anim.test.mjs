// The companion's pure half (contents/code/anim.js): sheet choice per state and
// mood, anchor-preserving placement, sheet delays, poke counting, the walk
// planner and the settings names.
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

function load(rel, names) {
  const src = readFileSync(new URL(rel, import.meta.url), "utf8").replace(".pragma library", "");
  return new Function(`${src}; return { ${names.join(",")} };`)();
}

const A = load("../org.coucou.panel/contents/code/anim.js", [
  "MOOGLES", "resolveCompanion", "leaderDir", "partyChoices", "STATE_SHEETS",
  "MOOD_SHEETS", "sheetFor", "sessionPlayback", "animMs", "frameMs", "frameOrigin",
  "place", "iconPlace", "anchorPoint", "POKE_WINDOW_MS", "poke", "levelName",
  "animates", "breathe", "breathAt", "walkSpeed", "panelSide", "fleeX",
  "walkStep", "turnAtEdge", "nextWanderTarget", "MOOD_SOUNDS", "localUnit"
]);
const L = load("../org.coucou.panel/contents/code/logic.js", ["framePlace", "iconPlace"]);

// Mog's idle frame is 202 × 254 with its feet at (110, 219); its win frame is
// 374 × 171 with its feet at (226, 113). Synthetic values of the same shape.
const idle = { sheet: "idle.png", frameW: 202, frameH: 254, count: 32, fps: 6,
               cols: 32, charH: 233, anchor: [110, 219],
               delays: new Array(32).fill(6) };
const win = { sheet: "win.png", frameW: 374, frameH: 171, count: 4, fps: 5,
              cols: 4, charH: 128, anchor: [226, 113] };
const jump = { sheet: "jump.png", frameW: 254, frameH: 233, count: 1, fps: 15,
               cols: 1, anchor: [151, 158] };
const dead = { sheet: "dead.png", frameW: 141, frameH: 106, count: 1, fps: 15,
               cols: 1, anchor: [65, 51] };
const animations = { idle, win, jump, dead };

test("a state plays the first sheet it has, in the original's order", () => {
  assert.equal(A.sheetFor("idle", "", animations), "idle");
  assert.equal(A.sheetFor("working", "", animations), "idle", "no magic_standby here");
  assert.equal(A.sheetFor("working", "", { magic_atk: win, idle }), "magic_atk");
  assert.equal(A.sheetFor("blocked", "", animations), "idle");
  assert.equal(A.sheetFor("blocked", "", { standby: jump, idle }), "standby");
  assert.equal(A.sheetFor("done", "", animations), "win");
  assert.equal(A.sheetFor("error", "", animations), "dead");
  assert.equal(A.sheetFor("error", "", { dying: win, idle }), "dying");
  assert.equal(A.sheetFor("anything-else", "", animations), "idle");
});

test("a reaction's sheet plays over the state's, then falls back", () => {
  assert.equal(A.sheetFor("idle", "alert", animations), "jump");
  assert.equal(A.sheetFor("idle", "happy", animations), "win");
  assert.equal(A.sheetFor("idle", "love", animations), "win");
  assert.equal(A.sheetFor("idle", "dizzy", animations), "dead");
  assert.equal(A.sheetFor("idle", "nonsense", animations), "idle");
  // A reaction the unit has no sheet for does not blank the companion.
  assert.equal(A.sheetFor("idle", "dizzy", { idle }), "idle");
  // Asleep wins over the state, but not over a reaction sheet.
  assert.equal(A.sheetFor("working", "", animations, true), "dead");
  assert.equal(A.sheetFor("working", "happy", animations, true), "win");
  // No art at all: nothing to draw.
  assert.equal(A.sheetFor("idle", "", null), "");
  assert.equal(A.sheetFor("idle", "", {}), "");
});

test("only a working or blocked row animates; a finish plays once", () => {
  assert.equal(A.sessionPlayback("working"), "loop");
  assert.equal(A.sessionPlayback("blocked"), "loop");
  assert.equal(A.sessionPlayback("done"), "win");
  assert.equal(A.sessionPlayback("idle"), "still");
  assert.equal(A.sessionPlayback("error"), "still");
  assert.equal(A.sessionPlayback("gone"), "still");
});

test("a sheet's length comes from its 60 Hz delays, else its fps", () => {
  assert.equal(A.animMs(idle), 3200, "32 frames × 6 ticks = 192 ticks = 3.2 s");
  assert.equal(A.animMs(win), 800, "4 frames at 5 fps");
  assert.equal(A.animMs(jump), Math.round(1000 / 15));
  assert.equal(A.animMs(null), 0);
  const odd = { count: 3, fps: 0, delays: [10, 20, 30] };
  assert.equal(A.animMs(odd), 1000, "3 ticks at 60 Hz would be 1 s");
  assert.equal(A.frameMs(idle, 0), 100, "6 ticks = 100 ms");
  assert.equal(A.frameMs(odd, 1), 333, "20 ticks = 333 ms");
  assert.equal(A.frameMs({ count: 2, fps: 4 }, 0), 250);
  assert.equal(A.frameMs(null, 0), 250);
});

test("grid sheets pick the frame by columns; a ring wraps", () => {
  const grid = { frameW: 10, frameH: 20, cols: 4, count: 6 };
  assert.deepEqual(A.frameOrigin(grid, 0), { x: 0, y: 0 });
  assert.deepEqual(A.frameOrigin(grid, 3), { x: 30, y: 0 });
  assert.deepEqual(A.frameOrigin(grid, 4), { x: 0, y: 20 });
  assert.deepEqual(A.frameOrigin(grid, 6), { x: 0, y: 0 }, "frame 6 wraps to 0");
  assert.deepEqual(A.frameOrigin({ frameW: 10, frameH: 20, count: 3 }, 2), { x: 20, y: 0 });
});

test("the idle anchor stays fixed when the sheet's cell size changes", () => {
  const box = { w: 40, h: 40 };
  const pIdle = A.place(idle, idle, box.w, box.h);
  const pWin = A.place(win, idle, box.w, box.h);
  const aIdle = A.anchorPoint(idle, idle, box.w, box.h, false);
  const aWin = A.anchorPoint(win, idle, box.w, box.h, false);
  assert.equal(Math.round(aWin.x), Math.round(aIdle.x));
  assert.equal(Math.round(aWin.y), Math.round(aIdle.y));
  assert.equal(pIdle.zoom, pWin.zoom, "one scale for every sheet");
  // The wide win frame spills past the box instead of shrinking the character.
  assert.ok(pWin.x < 0 || pWin.x + win.frameW * pWin.zoom > box.w,
            "the win effect is allowed to overhang");
  // And it is the same maths as the widget's original placement.
  assert.deepEqual(A.place(win, idle, box.w, box.h), L.framePlace(win, idle, box.w, box.h));
  assert.deepEqual(A.place(idle, idle, 96, 64), L.framePlace(idle, idle, 96, 64));
  // Without anchors, the sheet is centred and bottom-aligned.
  const plain = { frameW: 10, frameH: 10, count: 1 };
  const idlePlain = { frameW: 10, frameH: 20, count: 1 };
  assert.deepEqual(A.place(plain, idlePlain, 100, 100),
                   { x: 25, y: 50, zoom: 5 });
});

test("a tiny icon box sizes the character, not the whole frame", () => {
  const p = A.iconPlace(win, idle, 30, 30);
  assert.ok(p.zoom > 0);
  // The win frame's feet land on the idle frame's feet here too.
  const aIdle = A.anchorPoint(idle, idle, 30, 30, true);
  const aWin = A.anchorPoint(win, idle, 30, 30, true);
  assert.equal(Math.round(aWin.x), Math.round(aIdle.x));
  assert.equal(Math.round(aWin.y), Math.round(aIdle.y));
  assert.deepEqual(A.iconPlace(win, { frameW: 4, frameH: 4, count: 1 }, 30, 30),
                   A.place(win, { frameW: 4, frameH: 4, count: 1 }, 30, 30),
                   "no charH: the normal placement");
});

test("three pokes inside 1.7 s make it dizzy; slower ones do not", () => {
  let r = A.poke([], 1000);
  assert.equal(r.count, 1);
  assert.equal(r.dizzy, false);
  r = A.poke(r.times, 1500);
  assert.equal(r.count, 2);
  r = A.poke(r.times, 2600);
  assert.equal(r.dizzy, true, "three inside 1700 ms");
  assert.deepEqual(r.times, [], "the count starts again after dizzy");
  // 2600 - 1000 = 1600 < 1700, so the third one still counts.
  // A poke older than the window is dropped first.
  r = A.poke([0, 2000], 3600);
  assert.equal(r.count, 2, "the 0 ms poke expired; 2000 and 3600 remain");
  assert.equal(r.dizzy, false);
  r = A.poke([0, 2000], 3700);
  assert.equal(r.count, 1);
});

test("levels: full by default, calm and off explicit", () => {
  assert.equal(A.levelName("calm"), "calm");
  assert.equal(A.levelName("off"), "off");
  assert.equal(A.levelName("full"), "full");
  assert.equal(A.levelName(""), "full");
  assert.equal(A.levelName(undefined), "full");
  assert.equal(A.animates("full"), true);
  assert.equal(A.animates("calm"), true);
  assert.equal(A.animates("off"), false);
  assert.deepEqual(A.breathe("off"), { amp: 0, periodMs: 0 });
  assert.ok(A.breathe("calm").amp < A.breathe("full").amp);
  // Breathing stays inside its amplitude, and a still level does not move.
  assert.equal(A.breathAt(1234, "off", false), 1);
  for (let t = 0; t < 4000; t += 100) {
    const b = A.breathAt(t, "full", false);
    assert.ok(b >= 0.97 && b <= 1.03, `breath ${b} at ${t}`);
  }
  assert.equal(A.breathAt(0, "full", false), 1);
});

test("walking: a direction, a calm speed, a stop at the target", () => {
  const o = { mode: "walk", targetX: 200, minX: 0, maxX: 500, speed: 40, dt: 0.5 };
  let s = A.walkStep({ x: 100, dir: 1 }, o);
  assert.equal(s.x, 120);
  assert.equal(s.dir, 1);
  assert.equal(s.arrived, false);
  s = A.walkStep({ x: 190, dir: 1 }, o);
  assert.equal(s.x, 200);
  assert.equal(s.arrived, true, "the last step lands exactly on the target");
  // Walking left.
  s = A.walkStep({ x: 100, dir: 1 }, { ...o, targetX: 0 });
  assert.equal(s.dir, -1);
  assert.equal(s.x, 80);
  // An idle mode does not move.
  s = A.walkStep({ x: 100, dir: 1 }, { ...o, mode: "idle" });
  assert.equal(s.x, 100);
  assert.equal(s.arrived, true);
  // The target is clamped inside the screen and the position never leaves it.
  s = A.walkStep({ x: 480, dir: 1 }, { ...o, targetX: 9999 });
  assert.equal(s.x, 500);
  // The pace follows the level.
  assert.equal(A.walkSpeed("full"), 40);
  assert.equal(A.walkSpeed("calm"), 22);
  assert.equal(A.walkSpeed("off"), 0);
});

test("the walk turns around at an edge instead of running off", () => {
  assert.equal(A.turnAtEdge(0, -1, 0, 500), 1);
  assert.equal(A.turnAtEdge(500, 1, 0, 500), -1);
  assert.equal(A.turnAtEdge(250, -1, 0, 500), -1);
  assert.equal(A.turnAtEdge(250, 1, 0, 500), 1);
  const atRight = A.nextWanderTarget(490, 1, 0, 500);
  assert.ok(atRight.x < 490, "it turns back from the right edge");
  assert.equal(atRight.dir, -1);
  const atLeft = A.nextWanderTarget(10, -1, 0, 500);
  assert.ok(atLeft.x > 10, "it turns back from the left edge");
  assert.equal(atLeft.dir, 1);
  const middle = A.nextWanderTarget(250, 1, 0, 500);
  assert.equal(middle.dir, 1);
  assert.ok(middle.x > 250);
  assert.ok(middle.x <= 500);
});

test("the panel's side decides where the character runs", () => {
  assert.equal(A.panelSide(3), "top");
  assert.equal(A.panelSide(4), "left");
  assert.equal(A.panelSide(5), "bottom");
  assert.equal(A.panelSide(6), "right");
  assert.equal(A.panelSide(0), "bottom");
  assert.equal(A.fleeX("left", 300, 0, 800), 0);
  assert.equal(A.fleeX("right", 300, 0, 800), 800);
  assert.equal(A.fleeX("bottom", 300, 0, 800), 300, "already on the panel's edge");
  assert.equal(A.fleeX("top", 9999, 0, 800), 800, "clamped");
});

test("the companion setting resolves to a unit directory", () => {
  assert.equal(A.resolveCompanion("mog"), A.MOOGLES.mog);
  assert.equal(A.resolveCompanion(""), A.MOOGLES.mog);
  assert.equal(A.resolveCompanion(undefined), A.MOOGLES.mog);
  assert.equal(A.resolveCompanion("moogle"), A.MOOGLES.moogle);
  assert.equal(A.resolveCompanion("u100046107"), "u100046107");
  assert.equal(A.resolveCompanion("bad dir!"), A.MOOGLES.mog, "not a directory: the default");
  assert.equal(A.resolveCompanion("leader", null, "u100046107"), "u100046107");
  assert.equal(A.resolveCompanion("leader", null, ""), A.MOOGLES.mog);
  const party = {
    active: "u2",
    party: ["u1", "u2"],
    members: [
      { id: "u1", name: "Rain", character: "u1" },
      { id: "u2", name: "Lasswell", character: "u2" }
    ]
  };
  assert.equal(A.leaderDir(party), "u2", "the active member leads");
  assert.equal(A.resolveCompanion("leader", party), "u2");
  // The party's leader directory wins over the daemon's name for it: the party
  // is where Mission Control keeps the real unit directory.
  assert.equal(A.resolveCompanion("leader", party, "leader-name"), "u2");
  party.active = "";
  assert.equal(A.leaderDir(party), "u1", "else the first of the party");
  const choices = A.partyChoices(party);
  assert.deepEqual(choices.map((c) => c.dir), ["u1", "u2"]);
  assert.equal(choices[0].leader, true);
  assert.equal(choices[0].label, "Rain");
  // Duplicates (a member listed twice) collapse; a member without a character
  // falls back to its id as the directory, as the original does.
  const collapsed = A.partyChoices({ members: [
    { id: "a", name: "A", character: "u1" },
    { id: "a", name: "A again", character: "u1" },
    { id: "nodir", name: "Nothing" }
  ] });
  assert.deepEqual(collapsed.map((c) => c.dir), ["u1", "nodir"]);
  assert.deepEqual(A.partyChoices(null), []);
});

test("a session without a unit gets the same local one every time", () => {
  const first = A.localUnit("local/claude/abc");
  assert.equal(A.localUnit("local/claude/abc"), first);
  assert.ok([A.MOOGLES.mog, A.MOOGLES.moogle].includes(first));
  const seen = new Set();
  for (let i = 0; i < 40; i++) seen.add(A.localUnit("local/claude/" + i));
  assert.equal(seen.size, 2, "both Moogles are used across sessions");
  assert.equal(A.localUnit("x", ["u1", "u2"]), A.localUnit("x", ["u1", "u2"]));
  assert.ok(["u1", "u2"].includes(A.localUnit("x", ["u1", "u2"])));
  assert.ok([A.MOOGLES.mog, A.MOOGLES.moogle].includes(A.localUnit(null, [])));
});

test("every reaction has the original's sound", () => {
  assert.equal(A.MOOD_SOUNDS.poke, "slap");
  assert.equal(A.MOOD_SOUNDS.dizzy, "dizzy");
  assert.equal(A.MOOD_SOUNDS.love, "love");
  assert.equal(A.MOOD_SOUNDS.happy, "finish");
  assert.equal(A.MOOD_SOUNDS.alert, "approval");
});
