// The drop sheet's pure half (kde/widget/org.coucou.panel/contents/code/drop.js).
// Run with: node --test kde/widget/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/drop.js", import.meta.url), "utf8")
  .replace(".pragma library", "");
const names = ["iconFor", "basename", "pathFromUrl", "pathsFromUrls", "fileChips", "transferOptions",
  "optionsWithFlag", "refusal", "progressPercent", "uploadTarget", "looksShared",
  "destinations", "sessionChoices", "providerToken", "providerNote", "sizeText",
  "projectForWorkspace", "projectById", "recentFiles"];
const D = new Function(`${src}; return { ${names.join(",")} };`)();

// ── Paths ───────────────────────────────────────────────────────────────────

test("a path's name survives trailing slashes and no slashes", () => {
  assert.equal(D.basename("/home/a/fig.png"), "fig.png");
  assert.equal(D.basename("/home/a/dir/"), "dir");
  assert.equal(D.basename("bare.txt"), "bare.txt");
  assert.equal(D.basename(""), "");
});

test("a file:// URL becomes a path, escapes included", () => {
  assert.equal(D.pathFromUrl("file:///tmp/a%20b.png"), "/tmp/a b.png");
  assert.equal(D.pathFromUrl("/tmp/plain.png"), "/tmp/plain.png");
  assert.equal(D.pathFromUrl("https://x/y"), "https://x/y");
});

test("dragged URLs become unique paths", () => {
  assert.deepEqual(
    D.pathsFromUrls(["file:///tmp/a.png", "/tmp/a.png", "file:///tmp/b.png", ""]),
    ["/tmp/a.png", "/tmp/b.png"]);
});

test("chips carry the file's name for display", () => {
  assert.deepEqual(D.fileChips(["/tmp/a.png", "/x/y"]),
    [{ path: "/tmp/a.png", name: "a.png" }, { path: "/x/y", name: "y" }]);
});

// ── Transfer options and refusals ───────────────────────────────────────────

test("every confirmation starts off", () => {
  assert.deepEqual(JSON.parse(D.transferOptions()), {
    confirmLarge: false, confirmRaw: false, overwrite: false
  });
  assert.deepEqual(JSON.parse(D.transferOptions({ confirmRaw: true, overwrite: 1 })), {
    confirmLarge: false, confirmRaw: true, overwrite: false
  });
});

test("'Send anyway' turns on exactly the one confirmation asked for", () => {
  const raw = D.optionsWithFlag(D.transferOptions(), "confirmRaw");
  assert.deepEqual(JSON.parse(raw), { confirmLarge: false, confirmRaw: true, overwrite: false });
  const large = D.optionsWithFlag(raw, "confirmLarge");
  assert.deepEqual(JSON.parse(large), { confirmLarge: true, confirmRaw: true, overwrite: false });
});

test("a malformed options string still yields safe defaults", () => {
  assert.deepEqual(JSON.parse(D.optionsWithFlag("not json", "confirmLarge")),
    { confirmLarge: true, confirmRaw: false, overwrite: false });
});

test("a large file's refusal asks for confirmLarge", () => {
  const r = D.refusal("org.coucou.Error.Refused", "big-run.npy is larger than 500 MB; confirmLarge is required");
  assert.equal(r.flag, "confirmLarge");
  assert.match(r.message, /500 MB/);
});

test("a raw-output refusal asks for confirmRaw", () => {
  const r = D.refusal("org.coucou.Error.Refused", "traj.xtc is raw simulation output; confirmRaw is required");
  assert.equal(r.flag, "confirmRaw");
});

test("a case-only clash is explained but has no confirmation", () => {
  const r = D.refusal("org.coucou.Error.Refused", "Fig.png differs from fig.png only by case");
  assert.equal(r.flag, "");
  assert.match(r.message, /only by case/);
});

test("only a Refused error becomes a refusal", () => {
  assert.equal(D.refusal("org.coucou.Error.NotFound", "no project"), null);
  assert.equal(D.refusal("", ""), null);
});

test("progress is a percentage and never divides by zero", () => {
  assert.equal(D.progressPercent({ bytes: 50, totalBytes: 200 }), 25);
  assert.equal(D.progressPercent({ bytes: 0, totalBytes: 0 }), 0);
  assert.equal(D.progressPercent(null), 0);
  assert.equal(D.progressPercent({ bytes: 300, totalBytes: 200 }), 100);
});

test("an upload target is a provider path", () => {
  assert.equal(D.uploadTarget({ remote: "gdrive:" }, "Shared/results"), "gdrive:Shared/results");
  assert.equal(D.uploadTarget({ remote: "gdrive" }, "/x"), "gdrive:x");
  assert.equal(D.uploadTarget({ remote: "gdrive:" }, ""), "gdrive:");
  assert.equal(D.uploadTarget({}, "x"), "");
});

test("only a file already in Dropbox can be shared without copying", () => {
  assert.equal(D.looksShared("/home/me/Dropbox/Research/a.png"), true);
  assert.equal(D.looksShared("~/Dropbox/a.png"), true);
  assert.equal(D.looksShared("/home/me/Bilder/a.png"), false);
  assert.equal(D.looksShared(""), false);
});

// ── The sheet's choices ─────────────────────────────────────────────────────

test("destinations follow what the daemon can actually serve", () => {
  const all = D.destinations({ sessions: 3, chat: true, storage: true, projects: 2, providers: 2 });
  assert.deepEqual(all.map((d) => d.id), ["session", "chat", "project", "drive"]);
  const bare = D.destinations({ sessions: 0 });
  assert.deepEqual(bare.map((d) => d.id), ["session"]);
  assert.equal(bare[0].enabled, false);
  const noChat = D.destinations({ sessions: 1, storage: true, projects: 0, providers: 0 });
  assert.deepEqual(noChat.map((d) => d.id), ["session", "project", "drive"]);
  assert.equal(noChat[1].enabled, false);
});

test("the session picker puts the ones that need a person first", () => {
  const rows = D.sessionChoices([
    { id: "a", title: "idle one", state: "idle" },
    { id: "b", title: "blocked one", state: "blocked", harnessLabel: "Claude Code" },
    { id: "c", title: "done one", state: "done" },
    { id: "", title: "no id" }
  ]);
  assert.deepEqual(rows.map((r) => r.id), ["b", "c", "a"]);
  assert.equal(rows[0].label, "blocked one — Claude Code");
});

// ── The storage card ────────────────────────────────────────────────────────

test("a provider's state has one dot colour", () => {
  assert.equal(D.providerToken("uptodate"), "positive");
  assert.equal(D.providerToken("mounted"), "positive");
  assert.equal(D.providerToken("syncing"), "neutral");
  assert.equal(D.providerToken("unmounted"), "disabled");
  assert.equal(D.providerToken("error"), "negative");
  assert.equal(D.providerToken("missing"), "negative");
  assert.equal(D.providerToken("nonsense"), "neutral");
});

test("a provider reads as itself, or as why it is not there", () => {
  assert.equal(D.providerNote({ state: "uptodate", detail: "Up to date" }), "Up to date");
  assert.equal(D.providerNote({ state: "unmounted" }), "not mounted");
  assert.equal(D.providerNote({ state: "missing" }), "not found");
  assert.equal(D.providerNote({ state: "syncing" }), "syncing");
});

test("file sizes read in the unit a person expects", () => {
  assert.equal(D.sizeText(512), "512 B");
  assert.equal(D.sizeText(2048), "2 KB");
  assert.equal(D.sizeText(812345), "793 KB");
  assert.equal(D.sizeText(700 * 1024 * 1024), "700.0 MB");
  assert.equal(D.sizeText(0), "");
});

test("a workspace maps to a project by label, then by folder name", () => {
  const projects = [
    { id: "coucou", label: "Coucou", workspaceLabels: ["COUCOU"], folders: ["/home/me/coucou-ffbe"] },
    { id: "thesis", label: "Thesis", workspaceLabels: [], folders: ["/home/me/thesis"] }
  ];
  assert.equal(D.projectForWorkspace(projects, "COUCOU").id, "coucou");
  assert.equal(D.projectForWorkspace(projects, "thesis").id, "thesis");
  assert.equal(D.projectForWorkspace(projects, "other"), null);
  assert.equal(D.projectForWorkspace(projects, ""), null);
  assert.equal(D.projectById(projects, "thesis").label, "Thesis");
  assert.equal(D.projectById(projects, "gone"), null);
});

test("the card shows only the newest few files", () => {
  const items = [{ path: "/a" }, { path: "/b" }, { path: "/c" }, { path: "" }];
  assert.deepEqual(D.recentFiles(items, 2).map((i) => i.path), ["/a", "/b"]);
  assert.equal(D.recentFiles(items, 0).length, 3);
});

test("a file's icon follows what it is", () => {
    assert.equal(D.iconFor("fig_rdf.PNG"), "image-x-generic");
    assert.equal(D.iconFor("paper.pdf"), "application-pdf");
    assert.equal(D.iconFor("in.lmp"), "text-x-script");
    assert.equal(D.iconFor("run.tar"), "application-x-archive");
    assert.equal(D.iconFor("density.dat"), "x-office-spreadsheet");
    assert.equal(D.iconFor("README"), "mail-attachment");
});
