// The lab mailbox page's pure parts (src/hub/pages/labmail.ts): how a sender
// line becomes a name, and how a date becomes a short stamp. The page itself
// is DOM work; these are the two pieces that can be wrong silently.

import { test } from "node:test";
import assert from "node:assert/strict";
import { mailWhen, senderOf } from "../src/hub/pages/labmail.ts";

test("a sender line becomes the name people know", () => {
  assert.equal(senderOf("Grace Hopper <hopper@example.org>"), "Grace Hopper");
  assert.equal(senderOf('"HPC Team" <hpc@example.org>'), "HPC Team");
  assert.equal(senderOf("noreply@github.com"), "noreply@github.com");
  assert.equal(senderOf("  Someone  <a@b.c>  "), "Someone");
  assert.equal(senderOf(""), "");
});

test("today shows a time, another day shows the date", () => {
  const now = new Date("2026-11-27T18:00:00");
  const today = mailWhen("2026-11-27T14:13:27", now);
  assert.match(today, /\d{1,2}:\d{2}/);
  const older = mailWhen("2026-11-26T09:00:00", now);
  assert.doesNotMatch(older, /:/, "an older message is not a time");
  assert.ok(older.length > 0);
});

test("a broken date is empty rather than NaN", () => {
  assert.equal(mailWhen("not a date"), "");
  assert.equal(mailWhen(""), "");
});

test("the mailbox falls through to a dashboard that answers", async () => {
  const { loadLabMail } = await import("../src/hub/pages/labmail.ts");
  const asked = [];
  const real = globalThis.fetch;
  globalThis.fetch = async (url) => {
    const u = String(url);
    asked.push(u);
    if (u.startsWith("http://127.0.0.1:8811")) return { ok: false, status: 500, json: async () => ({}) };
    return {
      ok: true, status: 200,
      json: async () => ({ items: [{ id: 1, account: "mpip", subject: "s", from: "a <a@b.c>", date: "2026-11-27T10:00:00", is_read: false, snippet: "", folder: "INBOX", role: "inbox", has_attach: false }] }),
    };
  };
  try {
    const { items, base } = await loadLabMail(5);
    assert.ok(asked.some((u) => u.startsWith("http://127.0.0.1:8811")), "local tried first");
    assert.match(base, /bigmsi/);
    assert.equal(items.length, 1);
  } finally {
    globalThis.fetch = real;
  }
});

test("no dashboard answering is an error, not an empty mailbox", async () => {
  const { loadLabMail } = await import("../src/hub/pages/labmail.ts");
  const real = globalThis.fetch;
  globalThis.fetch = async () => { throw new Error("ECONNREFUSED"); };
  try {
    await assert.rejects(() => loadLabMail(5));
  } finally {
    globalThis.fetch = real;
  }
});
