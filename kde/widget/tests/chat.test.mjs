// The chat's pure half (kde/widget/org.coucou.panel/contents/code/chat.js).
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/chat.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["shownModels", "shownHarnesses", "modelChoices", "since", "splitBlocks", "appendDelta", "completeTurn", "failTurn", "hasTurn",
  "streamingTurn", "lastAssistant", "groupModels", "modelRows", "currentModel",
  "modelLabel", "cleanMessage", "enterAction", "GROUP_ORDER",
  "providerOf", "providerFor", "extendedModelRows", "cleanPersona", "errorText"];
const C = new Function(`${src}; return { ${names.join(",")} };`)();

const turn = (over) => Object.assign({
  id: "t-1", role: "assistant", text: "", model: "claude-code:default", done: false
}, over);

// ── Code blocks ─────────────────────────────────────────────────────────────

test("plain text is one text block, unchanged", () => {
  const blocks = C.splitBlocks("One sentence.\nAnd a second line.");
  assert.equal(blocks.length, 1);
  assert.deepEqual(blocks[0], { kind: "text", lang: "", text: "One sentence.\nAnd a second line." });
});

test("a fenced block keeps its language and its text verbatim", () => {
  const blocks = C.splitBlocks("Look:\n```qml\nItem { id: x }\n```\nDone.");
  assert.equal(blocks.length, 3);
  assert.equal(blocks[0].kind, "text");
  assert.equal(blocks[0].text, "Look:\n");
  assert.deepEqual(blocks[1], { kind: "code", lang: "qml", text: "Item { id: x }" });
  assert.equal(blocks[2].text, "Done.");
});

test("a fence with no language is still code", () => {
  const blocks = C.splitBlocks("```\na\nb\n```");
  assert.equal(blocks.length, 1);
  assert.equal(blocks[0].kind, "code");
  assert.equal(blocks[0].lang, "");
  assert.equal(blocks[0].text, "a\nb");
});

test("an info string with extra words uses its first word as the language", () => {
  const blocks = C.splitBlocks("```js title=demo\nx\n```");
  assert.equal(blocks[0].lang, "js");
});

test("an unclosed fence is code to the end, not mangled prose", () => {
  const blocks = C.splitBlocks("Before\n```python\nprint(1)\nprint(2)");
  assert.equal(blocks.length, 2);
  assert.equal(blocks[0].kind, "text");
  assert.deepEqual(blocks[1], { kind: "code", lang: "python", text: "print(1)\nprint(2)" });
});

test("a fence with no newline and nothing after is an empty code block", () => {
  const blocks = C.splitBlocks("```python");
  assert.deepEqual(blocks, [{ kind: "code", lang: "python", text: "" }]);
});

test("whitespace-only text between two blocks is dropped", () => {
  const blocks = C.splitBlocks("```\na\n```\n\n```\nb\n```");
  assert.deepEqual(blocks.map((b) => b.kind), ["code", "code"]);
});

test("model output is never turned into HTML", () => {
  const blocks = C.splitBlocks("<b>not bold</b> & <img src=x onerror=alert(1)>");
  assert.equal(blocks.length, 1);
  assert.equal(blocks[0].kind, "text");
  assert.match(blocks[0].text, /<img/);
});

// ── Streaming ───────────────────────────────────────────────────────────────

test("a delta appends to its turn and leaves the others alone", () => {
  const turns = [turn({ id: "t-1", role: "user", text: "hi", done: true }),
                 turn({ id: "t-2", text: "Hel" })];
  const next = C.appendDelta(turns, "t-2", "lo");
  assert.equal(next[1].text, "Hello");
  assert.equal(next[0].text, "hi");
  assert.equal(turns[1].text, "Hel", "the old array is not mutated");
});

test("a delta for an unknown turn changes nothing", () => {
  const turns = [turn({ id: "t-2", text: "x" })];
  assert.deepEqual(C.appendDelta(turns, "t-9", "y"), turns);
});

test("Done replaces the text with the final one and marks it done", () => {
  const turns = [turn({ id: "t-2", text: "partial" })];
  const next = C.completeTurn(turns, "t-2", { turn: "t-2", text: "partial answer", model: "m" });
  assert.equal(next[0].text, "partial answer");
  assert.equal(next[0].done, true);
  assert.equal(next[0].model, "m");
});

test("a stopped answer is marked stopped", () => {
  const next = C.completeTurn([turn({ id: "t-2" })], "t-2", { text: "half", stopped: true });
  assert.equal(next[0].stopped, true);
  assert.equal(next[0].done, true);
});

test("Failed marks the turn with its reason", () => {
  const next = C.failTurn([turn({ id: "t-2" })], "t-2", "no network");
  assert.equal(next[0].done, true);
  assert.equal(next[0].error, "no network");
});

test("the streaming turn is the last unfinished assistant turn", () => {
  const turns = [turn({ id: "a", done: true }), turn({ id: "b", done: false }),
                 turn({ id: "u", role: "user", done: true })];
  assert.equal(C.streamingTurn(turns), "b");
  assert.equal(C.streamingTurn([turn({ id: "a", done: true })]), "");
  assert.equal(C.streamingTurn([]), "");
});

test("hasTurn finds a turn by id", () => {
  assert.equal(C.hasTurn([turn({ id: "a" })], "a"), true);
  assert.equal(C.hasTurn([turn({ id: "a" })], "b"), false);
});

test("lastAssistant skips user turns", () => {
  const turns = [turn({ id: "a", role: "assistant", text: "one" }),
                 turn({ id: "b", role: "user", text: "two" })];
  assert.equal(C.lastAssistant(turns).id, "a");
  assert.equal(C.lastAssistant([]), null);
});

// ── Models ──────────────────────────────────────────────────────────────────

const models = [
  { id: "local:ollama", label: "Local", kind: "local", available: false, why: "not running" },
  { id: "anthropic:haiku", label: "Haiku", kind: "api", available: true },
  { id: "claude-code:default", label: "Plan", kind: "harness", available: true, current: true },
  { id: "cursor:plan", label: "Cursor", kind: "subscription", available: true }
];

test("models are grouped in a fixed, useful order", () => {
  const groups = C.groupModels(models);
  assert.deepEqual(groups.map((g) => g.group), ["subscription", "harness", "api", "local"]);
  assert.equal(groups[1].models[0].id, "claude-code:default");
});

test("an unknown kind falls into 'other' at the end", () => {
  const groups = C.groupModels([{ id: "x", kind: "weird" }, models[1]]);
  assert.deepEqual(groups.map((g) => g.group), ["api", "other"]);
});

test("the picker's rows have a header per group and keep unavailable models", () => {
  const rows = C.modelRows(models);
  assert.equal(rows[0].kind, "header");
  assert.equal(rows[0].group, "subscription");
  const local = rows.find((r) => r.kind === "model" && r.id === "local:ollama");
  assert.equal(local.available, false);
  assert.equal(local.why, "not running");
  assert.equal(rows.filter((r) => r.kind === "header").length, 4);
});

test("the current model wins, else the first available one", () => {
  assert.equal(C.currentModel(models), "claude-code:default");
  assert.equal(C.currentModel([{ id: "a", available: false }, { id: "b", available: true }]), "b");
  assert.equal(C.currentModel([]), "");
});

test("a model id reads as its label", () => {
  assert.equal(C.modelLabel(models, "anthropic:haiku"), "Haiku");
  assert.equal(C.modelLabel(models, "gone"), "gone");
});

// ── The input box ───────────────────────────────────────────────────────────

test("a message keeps newlines and tabs, loses control characters, is trimmed", () => {
  assert.equal(C.cleanMessage("  a\u0000b\tc\nd  "), "a b\tc\nd");
  assert.equal(C.cleanMessage("   "), "");
  assert.equal(C.cleanMessage(null), "");
});

test("a message is capped at 8000 characters", () => {
  assert.equal(C.cleanMessage("x".repeat(9000)).length, 8000);
});

test("Enter sends, Shift+Enter is a new line, other keys do nothing", () => {
  assert.equal(C.enterAction("return", false), "send");
  assert.equal(C.enterAction("enter", false), "send");
  assert.equal(C.enterAction("return", true), "newline");
  assert.equal(C.enterAction("a", false), "");
});

test("hidden harnesses are not offered; Antigravity is named alone", () => {
    const models = C.shownModels([{ id: "claude-code:default", provider: "claude-code" }, { id: "claude-omni:default", provider: "claude-omni" },
        { id: "google:subscription", provider: "google", label: "Antigravity or Gemini CLI (your plan)" }]);
    assert.deepEqual(models.map(m => m.id), ["claude-code:default", "google:subscription"]);
    assert.equal(models[1].label, "Antigravity (your plan)");
    assert.deepEqual(C.shownHarnesses([{ id: "claude" }, { id: "gemini" }, { id: "claude-omni" }, { id: "agy" }]).map(h => h.id), ["claude", "agy"]);
    assert.deepEqual(C.modelChoices("claude"), ["", "opus", "sonnet", "haiku"]);
    assert.deepEqual(C.modelChoices("codex"), [""]);
    assert.equal(C.since(1000, 1000 * 1000 + 30000), "just now");
    assert.equal(C.since(0, 7200 * 1000), "2 h ago");
});

// ── Models inside a provider, and the persona (1.8) ─────────────────────────

test("a model id names its provider, and the model's provider field wins", () => {
  assert.equal(C.providerOf("claude-code:opus"), "claude-code");
  assert.equal(C.providerOf("ollama:qwen2.5:7b"), "ollama");
  assert.equal(C.providerOf("nonsense"), "nonsense");
  assert.equal(C.providerOf(""), "");
  assert.equal(C.providerFor([{ id: "local:ollama", provider: "ollama" }], "local:ollama"), "ollama");
  assert.equal(C.providerFor([{ id: "claude-code:default" }], "claude-code:default"), "claude-code");
  assert.equal(C.providerFor([], "x:y"), "x");
});

test("the picker unfolds one provider's models under its row", () => {
  const rows = C.extendedModelRows(models, "claude-code:default", {
    "claude-code": { items: [
      { id: "claude-code:default", label: "Default", current: true },
      { id: "claude-code:opus", label: "Opus", current: false }
    ], error: "" }
  }, { "claude-code:opus": "Opus (learned)" });
  assert.deepEqual(rows.map((r) => r.kind), [
    "header", "model", "header", "model", "submodel", "submodel",
    "header", "model", "header", "model", "persona"
  ]);
  const provider = rows.find((r) => r.kind === "model" && r.id === "claude-code:default");
  assert.equal(provider.expanded, true);
  assert.equal(provider.current, true);
  const subs = rows.filter((r) => r.kind === "submodel");
  assert.deepEqual(subs.map((r) => r.id), ["claude-code:default", "claude-code:opus"]);
  assert.equal(subs[0].current, true);
  assert.equal(subs[1].label, "Opus");
  assert.equal(rows[rows.length - 1].kind, "persona");
});

test("a provider's models keep its availability; no list says so in place", () => {
  const blocked = [{ id: "local:ollama", provider: "ollama", label: "Local", kind: "local",
                     available: false, why: "not running" }];
  const loading = C.extendedModelRows(blocked, "local:ollama", {});
  assert.equal(loading.find((r) => r.kind === "sub-loading") !== undefined, true);
  const failed = C.extendedModelRows(blocked, "local:ollama",
    { ollama: { items: [], error: "no model list" } });
  assert.equal(failed.find((r) => r.kind === "sub-error") !== undefined, true);
  const empty = C.extendedModelRows(blocked, "local:ollama",
    { ollama: { items: [], error: "" } });
  assert.equal(empty.find((r) => r.kind === "sub-empty") !== undefined, true);
  const subs = C.extendedModelRows(
    [{ id: "local:ollama", provider: "ollama", label: "Local", kind: "local", available: false }],
    "local:ollama", { ollama: { items: [{ id: "local:llama", label: "Llama" }], error: "" } });
  assert.equal(subs.find((r) => r.kind === "submodel").provider, "ollama");
  assert.equal(subs.find((r) => r.kind === "submodel").available, false);
  // Nothing is unfolded when no row is open.
  const closed = C.extendedModelRows(models, "", {});
  assert.equal(closed.filter((r) => r.kind === "submodel").length, 0);
  assert.equal(closed.filter((r) => r.kind === "sub-loading").length, 0);
});

test("a learned label replaces an id-labelled catalogue row", () => {
  const rows = C.extendedModelRows(
    [{ id: "claude-code:opus", label: "claude-code:opus", kind: "harness", available: true }],
    "", {}, { "claude-code:opus": "Opus" });
  assert.equal(rows.find((r) => r.kind === "model").label, "Opus");
});

test("the persona keeps a line and a tab, drops other controls, is trimmed and bounded", () => {
  assert.equal(C.cleanPersona("  a\u0000b\tc\nd\r\ne  "), "ab\tc\nd\ne");
  assert.equal(C.cleanPersona("   "), "");
  assert.equal(C.cleanPersona(null), "");
  assert.equal(C.cleanPersona("x".repeat(2100)).length, 2000);
  assert.equal(Array.from(C.cleanPersona("é".repeat(2100))).length, 2000);
});

test("a chat failure is said in words, the daemon's sentence first", () => {
  assert.match(C.errorText("org.coucou.Error.Unavailable", ""), /still being written/);
  assert.equal(C.errorText("org.coucou.Error.Invalid", "no question to redo"),
    "no question to redo");
  assert.match(C.errorText("org.coucou.Error.NotFound", ""), /does not know that provider/);
  assert.match(C.errorText("org.freedesktop.DBus.Error.NoReply", ""), /could not do that/);
});
