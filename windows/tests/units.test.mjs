// A Camp unit per herdr session (src/mochi/units.ts), and the Plasma widget's
// copy of the same rule, which must pick the same units.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assignUnits, unitHash, unitTiers } from "../src/mochi/units.ts";

const src = readFileSync(new URL("../../linux/plasma/org.coucou.lab/contents/code/lab.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const Lab = new Function(`${src}; return { unitTiers, assignUnits, unitHash };`)();

const API = { active: "u1", party: ["u1", "u2", "u3"], members: [
  { id: "u1", character: "u1" }, { id: "u2", character: "u2" }, { id: "u3", character: "ravus" }] };
const CURATED = { characters: [{ id: "ravus", dir: "ravus" }, { id: "clive", dir: "u9" }, { id: "regis", dir: "u8" }] };
const TIERS = { party: ["u2", "ravus"], others: ["u9", "u8"] };

test("the party comes first, without the companion and without repeats", () => {
  assert.deepEqual(unitTiers(API, CURATED, "u1"), TIERS);
  assert.deepEqual(unitTiers(API, CURATED, "leader"), TIERS);
  assert.deepEqual(unitTiers(API, CURATED).party, ["u1", "u2", "ravus"], "with the Moogle as companion, the whole party serves");
  assert.deepEqual(Lab.unitTiers(API, CURATED, "u1"), TIERS);
  assert.deepEqual(unitTiers(null, null), { party: [], others: [] });
});

test("sessions take party units first, all different while there are enough", () => {
  const out = assignUnits({}, ["w2:p4", "w2:p5"], TIERS);
  assert.deepEqual(Object.values(out).sort(), ["ravus", "u2"]);
  const four = assignUnits({}, ["w2:p4", "w2:p5", "w3:p1", "w4:p1"], TIERS);
  assert.equal(new Set(Object.values(four)).size, 4);
  const six = assignUnits({}, ["a:1", "a:2", "a:3", "a:4", "a:5", "a:6"], TIERS);
  assert.equal(Object.keys(six).length, 6, "more sessions than units: units repeat");
});

test("a session keeps its unit when others come and go", () => {
  const first = assignUnits({}, ["w4:p1"], TIERS);
  const more = assignUnits(first, ["w1:p1", "w2:p4", "w4:p1"], TIERS);
  assert.equal(more["w4:p1"], first["w4:p1"]);
  assert.equal(assignUnits(more, ["w4:p1"], TIERS)["w4:p1"], first["w4:p1"]);
  assert.deepEqual(assignUnits(first, ["w4:p1"], { party: [], others: [] }), {}, "no units: no markers");
});

test("the widget and the island pick the same units", () => {
  assert.equal(Lab.unitHash("w2:p4-and-a-long-pane-id-that-overflows"), unitHash("w2:p4-and-a-long-pane-id-that-overflows"));
  let a = {}, b = {};
  for (const panes of [["w4:p1"], ["w2:p4", "w2:p5", "w3:p1", "w4:p1"], ["w2:p5", "w9:p9"], ["a", "b", "c", "d", "e", "f"]]) {
    a = assignUnits(a, panes, TIERS);
    b = Lab.assignUnits(b, panes, TIERS);
    assert.deepEqual(b, a);
  }
});
