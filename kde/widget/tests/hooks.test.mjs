// The harness page's reading of a HookPlan and its states
// (contents/code/hooks.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/hooks.js", import.meta.url), "utf8").replace(".pragma library", "");
const H = new Function(`${src}; return { STATES, stateLabel, stateTone, actions, approvalsLabel,
    commandLabel, otherText, errorText, splitDiff, escapeHtml, diffHtml };`)();

test("the four hook states, in words and in tone", () => {
    assert.deepEqual(H.STATES, ["installed", "missing", "outdated", "unsupported"]);
    assert.deepEqual(H.STATES.map(H.stateLabel),
        ["Installed", "Not installed", "Out of date", "Cannot be managed"]);
    assert.deepEqual(H.STATES.map(H.stateTone), ["ok", "quiet", "warning", "error"]);
    // A daemon that grows a state is shown plainly, never guessed at.
    assert.equal(H.stateLabel("future"), "Unknown");
    assert.equal(H.stateTone("future"), "unknown");
    assert.equal(H.stateTone(undefined), "unknown");
});

test("which buttons a state offers", () => {
    assert.deepEqual(H.actions("missing"), { install: true, reinstall: false, remove: false });
    assert.deepEqual(H.actions("installed"), { install: false, reinstall: true, remove: true });
    // An out-of-date install is brought up to date first; that is what writes.
    assert.deepEqual(H.actions("outdated"), { install: false, reinstall: true, remove: false });
    const none = { install: false, reinstall: false, remove: false };
    assert.deepEqual(H.actions("unsupported"), none);
    assert.deepEqual(H.actions(""), none);
});

test("what a harness's approval hook can show", () => {
    assert.equal(H.approvalsLabel("full"), "Allow and deny");
    assert.equal(H.approvalsLabel("shell-only"), "Shell commands only");
    assert.equal(H.approvalsLabel("status-only"), "Status only, no cards");
    assert.equal(H.approvalsLabel("later"), "Unknown");
    assert.equal(H.commandLabel(true), "Command found");
    assert.equal(H.commandLabel(false), "Command not found");
    // Only a real true counts: a missing field is not "found".
    assert.equal(H.commandLabel(undefined), "Command not found");
});

test("other tools in the same slots, one line, without repeats", () => {
    assert.equal(H.otherText(["Orca (status only)"]), "Orca (status only)");
    assert.equal(H.otherText(["b", "a", "b", " "]), "b, a");
    assert.equal(H.otherText([]), "");
    assert.equal(H.otherText(null), "");
    assert.equal(H.otherText(undefined), "");
});

test("a failure in words, and the daemon's own sentence first", () => {
    assert.match(H.errorText("org.coucou.Error.Stale", ""), /changed since this preview/);
    assert.match(H.errorText("org.coucou.Error.Stale", "ignored"), /changed since this preview/);
    assert.equal(H.errorText("org.coucou.Error.NotFound", "no harness \"x\" in the registry"),
        "no harness \"x\" in the registry");
    assert.match(H.errorText("org.coucou.Error.NotFound", ""), /not in the registry/);
    assert.match(H.errorText("org.coucou.Error.Refused", ""), /refused the write/);
    assert.equal(H.errorText("org.coucou.Error.Invalid", "the file is not JSON"),
        "the file is not JSON");
    assert.match(H.errorText("org.freedesktop.DBus.Error.NoReply", ""), /did not answer/);
    assert.match(H.errorText("", ""), /did not answer \(no error name\)/);
});

// The daemon's own diff (kde/core's config_file: "+ ", "- ", "  ", "  …").
const daemonDiff = [
    "  {",
    "    \"hooks\": {",
    "+     \"Stop\": [",
    "+       { \"command\": \"…/coucou-hook Stop\" }",
    "+     ],",
    "  …",
    "    }",
    "  }",
    "",
].join("\n");

test("the daemon's diff: one row per line, markers apart from the text", () => {
    const rows = H.splitDiff(daemonDiff);
    assert.deepEqual(rows.map(r => r.sign), [" ", " ", "+", "+", "+", " ", " ", " "]);
    assert.equal(rows[0].text, "{");
    assert.equal(rows[1].text, "  \"hooks\": {");
    assert.equal(rows[2].text, "    \"Stop\": [");
    assert.equal(rows[3].text, "      { \"command\": \"…/coucou-hook Stop\" }");
    assert.equal(rows[5].text, "…");                  // the elided context
    assert.equal(rows[rows.length - 1].text, "}");
});

test("a standard unified diff: headers and hunks are neutral, changes coloured", () => {
    const rows = H.splitDiff([
        "--- a/settings.json",
        "+++ b/settings.json",
        "@@ -1,3 +1,4 @@",
        " {",
        "-  \"a\": 1",
        "+  \"a\": 2",
        "+  \"b\": 3",
        " }",
        "",
    ].join("\n"));
    assert.deepEqual(rows.map(r => r.sign), ["", "", "@", " ", "-", "+", "+", " "]);
    assert.equal(rows[0].text, "--- a/settings.json");
    assert.equal(rows[1].text, "+++ b/settings.json");
    assert.equal(rows[2].text, "@@ -1,3 +1,4 @@");
    assert.equal(rows[4].text, " \"a\": 1");
    assert.equal(rows[6].text, " \"b\": 3");
});

test("sentences the daemon puts in a diff stay neutral", () => {
    assert.deepEqual(H.splitDiff("No change."), [{ sign: "", text: "No change." }]);
    const removed = H.splitDiff("The file is removed.\n- {\n- }\n");
    assert.deepEqual(removed.map(r => r.sign), ["", "-", "-"]);
    assert.equal(removed[0].text, "The file is removed.");
});

test("a removed line that itself begins with dashes is still a removed line", () => {
    const rows = H.splitDiff("- -- a value\n- --- a heading\n");
    assert.deepEqual(rows.map(r => r.sign), ["-", "-"]);
    assert.deepEqual(rows.map(r => r.text), ["-- a value", "--- a heading"]);
});

test("a diff as rich text: escaped, coloured by its sign, indentation kept", () => {
    const palette = { add: "#00aa00", remove: "#cc0000", hunk: "#888888",
                      context: "#111111", header: "#999999" };
    const html = H.diffHtml(H.splitDiff([
        "--- a/x", "+++ b/x", "@@ -1 +1 @@", "  {",
        "+  \"a\": \"<b>&\"", "-  \"old\": 1",
    ].join("\n")), palette);
    assert.match(html, /color:#999999/);             // the file headers
    assert.match(html, /color:#888888">@@&nbsp;-1&nbsp;\+1&nbsp;@@/);
    assert.match(html, /color:#111111"> &nbsp;\{/);  // context
    assert.match(html, /color:#00aa00">\+&nbsp;&nbsp;"a"/);
    assert.match(html, /color:#cc0000">-&nbsp;&nbsp;"old"/);
    // A file's own text is shown, never interpreted.
    assert.ok(html.includes("&lt;b&gt;&amp;"));
    assert.ok(!html.includes("<b>"));
    // Indentation survives rich text.
    assert.ok(html.includes("&nbsp;"));
    assert.ok(html.includes("<br/>"));
    assert.equal(H.escapeHtml("<&>"), "&lt;&amp;&gt;");
    assert.equal(H.diffHtml([], palette), "");
});

test("empty and trailing newlines", () => {
    assert.deepEqual(H.splitDiff(""), []);
    assert.deepEqual(H.splitDiff(null), []);
    assert.deepEqual(H.splitDiff("\n"), [{ sign: "", text: "" }]);
    assert.equal(H.splitDiff("+a\n+b\n").length, 2);
    // A blank line before the final newline is a row, not padding.
    assert.equal(H.splitDiff("+a\n\n").length, 2);
});
