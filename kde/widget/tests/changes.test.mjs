// The change list's pure half (contents/code/changes.js): statuses, counts,
// and the rows the ListView is built from.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/changes.js", import.meta.url), "utf8")
    .replace(".pragma library", "");
const C = new Function(`${src}; return { STATUS_LETTER, STATUS_TONE, status, statusLetter,
    statusTone, files, isRepo, truncated, branch, root, fileCount, summary, addedText,
    removedText, isOpen, toggle, lineTone, rows };`)();

const diff = {
    root: "/home/me/project",
    branch: "kde",
    truncated: false,
    files: [
        { path: "src/a.rs", status: "modified", added: 3, removed: 1, binary: false,
          hunks: [{ header: "@@ -1,2 +1,4 @@",
                    lines: [{ sign: " ", text: "one" }, { sign: "-", text: "two" },
                            { sign: "+", text: "three" }, { sign: "+", text: "four" }] }] },
        { path: "img/pic.png", status: "added", added: 0, removed: 0, binary: true, hunks: [] },
        { path: "old.txt", status: "renamed", added: 0, removed: 0, binary: false, hunks: [] },
        { path: "notes.md", status: "untracked", added: 2, removed: 0, binary: false,
          hunks: [{ header: "@@ -0,0 +1,2 @@", lines: [{ sign: "+", text: "a" }, { sign: "+", text: "b" }] }] }
    ]
};

test("a status gets one letter and one tone, and an unknown one reads as modified", () => {
    assert.equal(C.status("modified"), "modified");
    assert.equal(C.status("ADDED"), "added");
    assert.equal(C.statusLetter("added"), "A");
    assert.equal(C.statusLetter("deleted"), "D");
    assert.equal(C.statusLetter("renamed"), "R");
    assert.equal(C.statusLetter("untracked"), "?");
    assert.equal(C.statusTone("deleted"), "bad");
    assert.equal(C.statusTone("modified"), "warn");
    assert.equal(C.statusTone("renamed"), "link");
    assert.equal(C.statusLetter("something-new"), "M");
    assert.equal(C.statusTone("something-new"), "warn");
});

test("counts are numbers, never NaN, and a summary adds every file", () => {
    const summary = C.summary(diff);
    assert.deepEqual(summary, { files: 4, added: 5, removed: 1 });
    assert.equal(C.addedText({ added: "12" }), "+12");
    assert.equal(C.removedText({ removed: 3 }), "−3");
    assert.equal(C.addedText({ added: "nope" }), "+0");
    assert.equal(C.addedText({}), "+0");
    assert.deepEqual(C.summary(null), { files: 0, added: 0, removed: 0 });
    assert.equal(C.fileCount(diff), 4);
    assert.equal(C.fileCount({ files: "x" }), 0);
});

test("a repository answer is told apart from not-a-repository and from nothing yet", () => {
    assert.equal(C.isRepo(diff), true);
    assert.equal(C.root(diff), "/home/me/project");
    assert.equal(C.branch(diff), "kde");
    assert.equal(C.branch({ branch: null }), "");
    assert.equal(C.isRepo({ root: null, files: [] }), false);
    assert.equal(C.root({ root: null }), "");
    assert.equal(C.isRepo({}), false);
    assert.equal(C.isRepo(null), false);
    assert.equal(C.truncated({ truncated: true }), true);
    assert.equal(C.truncated({}), false);
});

test("a folded file is one row; an open one brings its hunks and lines", () => {
    const closed = C.rows(diff, {});
    assert.equal(closed.length, 4);
    assert.deepEqual(closed.map(row => row.kind), ["file", "file", "file", "file"]);
    assert.equal(closed[0].path, "src/a.rs");
    assert.equal(closed[0].letter, "M");
    assert.equal(closed[0].open, false);
    assert.equal(closed[0].added, 3);
    assert.equal(closed[0].removed, 1);

    const open = C.rows(diff, { "src/a.rs": true });
    assert.deepEqual(open.map(row => row.kind), ["file", "hunk", "line", "line", "line", "line",
                                                "file", "file", "file"]);
    assert.equal(open[0].open, true);
    assert.equal(open[1].header, "@@ -1,2 +1,4 @@");
    assert.deepEqual(open.slice(2, 6).map(row => [row.sign, row.tone]),
        [[" ", "plain"], ["-", "bad"], ["+", "ok"], ["+", "ok"]]);
    assert.equal(open[2].text, "one");

    const untracked = C.rows(diff, { "notes.md": true });
    assert.equal(untracked[untracked.length - 1].text, "b");
    assert.equal(untracked[untracked.length - 1].kind, "line");
});

test("binary files say so instead of showing bytes", () => {
    const rows = C.rows(diff, { "img/pic.png": true });
    const binary = rows.find(row => row.kind === "note" && row.text === "binary");
    assert.ok(binary, "a binary note");
    assert.equal(rows.filter(row => row.kind === "line").length, 0);
    assert.equal(rows.find(row => row.kind === "file" && row.path === "img/pic.png").binary, true);
});

test("no changes, no repository and a cut diff each get one note", () => {
    const none = C.rows({ root: "/r", branch: "main", files: [], truncated: false }, {});
    assert.deepEqual(none, [{ kind: "note", key: "noChanges", text: "noChanges" }]);

    const notRepo = C.rows({ root: null, branch: null, files: [], truncated: false }, {});
    assert.deepEqual(notRepo, [{ kind: "note", key: "notARepo", text: "notARepo" }]);

    assert.deepEqual(C.rows(null, {}), []);
    assert.deepEqual(C.rows({}, {}), []);
    assert.deepEqual(C.rows({ files: [] }, {}), []);

    const cut = C.rows({ root: "/r", branch: "main", truncated: true,
                         files: [{ path: "a", status: "modified", added: 2, removed: 0,
                                   binary: false, hunks: [], truncated: true }] }, { a: true });
    assert.equal(cut[0].kind, "file");
    assert.equal(cut[1].text, "noLines");
    assert.equal(cut[2].text, "fileCut");
    assert.equal(cut[3].text, "diffCut");
});

test("folding is per path and never mutates the map it was given", () => {
    const before = { "a.rs": true };
    assert.equal(C.isOpen(before, "a.rs"), true);
    assert.equal(C.isOpen(before, "b.rs"), false);
    assert.equal(C.isOpen(null, "a.rs"), false);

    const closed = C.toggle(before, "a.rs");
    assert.equal(C.isOpen(closed, "a.rs"), false);
    assert.equal(C.isOpen(before, "a.rs"), true, "the old map is untouched");

    const opened = C.toggle(before, "b.rs");
    assert.equal(C.isOpen(opened, "a.rs"), true);
    assert.equal(C.isOpen(opened, "b.rs"), true);
});

test("a diff line's colour role", () => {
    assert.equal(C.lineTone("+"), "ok");
    assert.equal(C.lineTone("-"), "bad");
    assert.equal(C.lineTone(" "), "plain");
    assert.equal(C.lineTone("?"), "plain");
});

test("row keys are unique, so a ListView can keep its position", () => {
    const keys = C.rows(diff, { "src/a.rs": true, "img/pic.png": true, "notes.md": true })
        .map(row => row.key);
    assert.equal(new Set(keys).size, keys.length);
});
