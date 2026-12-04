// The voice page's pure half (kde/widget/org.coucou.panel/contents/code/voice.js).
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/voice.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["targetFor", "canDictate", "targetKind", "hexRunning", "stateOf",
  "dictationKey", "dictationRow", "meetingRow", "meetingLength"];
const V = new Function(`${src}; return { ${names.join(",")} };`)();

test("a dictation goes into the chat when that page is open", () => {
  assert.equal(V.targetFor("chat", ""), "chat");
  assert.equal(V.targetFor("chat", "local/claude/a"), "chat");
});

test("a dictation goes into the open session from its detail page", () => {
  assert.equal(V.targetFor("detail", "local/claude/a"), "session:local/claude/a");
});

test("the mic has no target on the other pages", () => {
  assert.equal(V.targetFor("home", "local/claude/a"), "");
  assert.equal(V.targetFor("detail", ""), "");
  assert.equal(V.targetFor("drop", ""), "");
  assert.equal(V.canDictate("home", "x"), false);
  assert.equal(V.canDictate("chat", ""), true);
  assert.equal(V.canDictate("detail", "x"), true);
});

test("a target reads as where it goes", () => {
  assert.equal(V.targetKind("chat"), "chat");
  assert.equal(V.targetKind("session:local/claude/a"), "session");
  assert.equal(V.targetKind(""), "focus");
});

test("Hex is only running when it says so", () => {
  assert.equal(V.hexRunning({ hex: "running" }), true);
  assert.equal(V.hexRunning({ hex: "stopped" }), false);
  assert.equal(V.hexRunning({ hex: "missing" }), false);
  assert.equal(V.hexRunning(null), false);
});

test("Hex's state defaults to idle and only knows three words", () => {
  assert.equal(V.stateOf({ state: "recording" }), "recording");
  assert.equal(V.stateOf({ state: "transcribing" }), "transcribing");
  assert.equal(V.stateOf({ state: "idle" }), "idle");
  assert.equal(V.stateOf({ state: "weird" }), "idle");
  assert.equal(V.stateOf(null), "idle");
});

test("a dictation row carries no text", () => {
  const row = V.dictationRow({ at: "2026-12-04T08:12:00Z", app: "Editor",
                               chars: 96, words: 16, text: "secret words" });
  assert.deepEqual(row, { key: "2026-12-04T08:12:00Z|Editor|96",
                          at: "2026-12-04T08:12:00Z", app: "Editor",
                          chars: 96, words: 16 });
  assert.equal("text" in row, false);
});

test("a meeting's length reads in minutes and hours", () => {
  assert.equal(V.meetingLength({ minutes: 27 }), "27 min");
  assert.equal(V.meetingLength({ minutes: 60 }), "1 h");
  assert.equal(V.meetingLength({ minutes: 95 }), "1 h 35 min");
  assert.equal(V.meetingLength({ minutes: 0 }), "");
  assert.equal(V.meetingLength(null), "");
});

test("a meeting row is complete even when fields are missing", () => {
  assert.deepEqual(V.meetingRow({ id: "m-1", title: "Review" }),
    { id: "m-1", title: "Review", startedAt: "", minutes: 0 });
  assert.deepEqual(V.meetingRow(null), { id: "", title: "", startedAt: "", minutes: 0 });
});
