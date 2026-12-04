// The voice page's pure half (kde/widget/org.coucou.panel/contents/code/voice.js).
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/voice.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["targetFor", "canDictate", "targetKind", "hexRunning", "stateOf",
  "dictationKey", "dictationRow", "meetingRow", "meetingLength",
  "elapsedClock", "wordCheck", "vocabularyRows", "modelRows", "shortcutOf",
  "fileLooksAudio", "transcriptionResult"];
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

test("a meeting's elapsed time reads as a clock", () => {
  assert.equal(V.elapsedClock(0), "0:00");
  assert.equal(V.elapsedClock(9), "0:09");
  assert.equal(V.elapsedClock(75), "1:15");
  assert.equal(V.elapsedClock(3600), "1:00:00");
  assert.equal(V.elapsedClock(3725), "1:02:05");
  assert.equal(V.elapsedClock(-3), "0:00");
  assert.equal(V.elapsedClock(null), "0:00");
});

test("a word the daemon would refuse is caught before the call", () => {  assert.equal(V.wordCheck("Coucou"), "");
  assert.equal(V.wordCheck("  Coucou  "), "");
  assert.equal(V.wordCheck(""), "empty");
  assert.equal(V.wordCheck("   "), "empty");
  assert.equal(V.wordCheck("-v"), "dash");
  assert.equal(V.wordCheck("two\nlines"), "control");
  assert.equal(V.wordCheck("x".repeat(201)), "long");
  assert.equal(V.wordCheck("x".repeat(200)), "");
  assert.equal(V.wordCheck(null), "empty");
});

test("vocabulary rows are trimmed and never repeat a term", () => {
  const rows = V.vocabularyRows([
    { term: " Coucou ", soundsLike: ["cuckoo", " "] },
    { term: "coucou", soundsLike: ["again"] },
    { term: "  ", soundsLike: ["nothing"] },
    { term: "Kokkos" },
    null
  ]);
  assert.deepEqual(rows, [
    { term: "Coucou", soundsLike: ["cuckoo"] },
    { term: "Kokkos", soundsLike: [] }
  ]);
  assert.deepEqual(V.vocabularyRows(null), []);
});

test("model rows say what can be chosen and what is", () => {
  const rows = V.modelRows([
    { id: "a", name: "Alpha", languages: ["en"], size: "731 MB",
      installed: true, selected: true },
    { id: "b", installed: false },
    { name: "no id" }
  ]);
  assert.deepEqual(rows, [
    { id: "a", label: "Alpha", languages: ["en"], size: "731 MB",
      installed: true, selected: true },
    { id: "b", label: "b", languages: [], size: "",
      installed: false, selected: false }
  ]);
  assert.deepEqual(V.modelRows(undefined), []);
});

test("the shortcut prefers what Hex just said, then Status", () => {
  assert.equal(V.shortcutOf("Ctrl+Alt+Space", { shortcut: "Ctrl+Alt+V" }),
               "Ctrl+Alt+Space");
  assert.equal(V.shortcutOf("", { shortcut: " Ctrl+Alt+V " }), "Ctrl+Alt+V");
  assert.equal(V.shortcutOf("", {}), "");
  assert.equal(V.shortcutOf(null, null), "");
});

test("a file is audio or video only by the extensions Hex reads", () => {
  assert.equal(V.fileLooksAudio("/tmp/meeting.WAV"), true);
  assert.equal(V.fileLooksAudio("/tmp/note.m4a"), true);
  assert.equal(V.fileLooksAudio("/tmp/clip.opus"), true);
  assert.equal(V.fileLooksAudio("/tmp/notes.txt"), false);
  assert.equal(V.fileLooksAudio("/tmp/no-extension"), false);
  assert.equal(V.fileLooksAudio(""), false);
});

test("a transcription result carries text only when it worked", () => {
  assert.deepEqual(V.transcriptionResult(
    '{"ok":true,"chars":5,"text":"hello","error":null}'),
    { ok: true, chars: 5, text: "hello", error: "" });
  assert.deepEqual(V.transcriptionResult('{"ok":false,"error":"no-speech"}'),
    { ok: false, chars: 0, text: "", error: "no-speech" });
  assert.deepEqual(V.transcriptionResult("not json"),
    { ok: false, chars: 0, text: "", error: "invalid" });
  // A successful reply without a count still counts what it carries.
  assert.equal(V.transcriptionResult('{"ok":true,"text":"abc"}').chars, 3);
});
