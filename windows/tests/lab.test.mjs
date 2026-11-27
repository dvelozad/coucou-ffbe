// The lab project register's pure half (src/core/lab.ts): turning herdr
// workspaces plus the saved register into one ordered list. The Rust half
// (src-tauri/src/lab.rs) owns the file itself and is tested there.

import { test } from "node:test";
import assert from "node:assert/strict";
import { idFor, liveFrom, mergeProjects, toRegistry } from "../src/core/lab.ts";

const live = (map = {}) => (label) => map[label] ?? { count: 0, blocked: false, folders: [] };

test("ids are the same slug Rust would produce", () => {
  assert.equal(idFor("FFBE-COUCOU"), "ffbe-coucou");
  assert.equal(idFor("PhD"), "phd");
  assert.equal(idFor("Lab / Notes"), "lab-notes");
  assert.equal(idFor("   "), "project");
  assert.equal(idFor("--x--"), "x");
});

test("every live workspace appears, even with nothing saved", () => {
  const out = mergeProjects(
    [{ id: "w2", label: "FFBE-COUCOU" }, { id: "w3", label: "PhD" }],
    { projects: [] },
    live({ "FFBE-COUCOU": { count: 2, blocked: false, folders: ["/home/deo/coucou-ffbe"] } }),
  );
  assert.deepEqual(out.map((p) => p.label), ["FFBE-COUCOU", "PhD"]);
  const ffbe = out.find((p) => p.label === "FFBE-COUCOU");
  assert.equal(ffbe.sessions, 2);
  assert.equal(ffbe.folder, "/home/deo/coucou-ffbe", "the folder is guessed from where panes run");
  assert.equal(ffbe.workspaceId, "w2");
});

test("a saved project keeps its own folder and note over the guess", () => {
  const out = mergeProjects(
    [{ id: "w3", label: "PhD" }],
    { projects: [{ id: "phd", label: "PhD", folder: "/home/deo/Documents/PhD", note: "thesis" }] },
    live({ PhD: { count: 1, blocked: false, folders: ["/home/deo"] } }),
  );
  assert.equal(out[0].folder, "/home/deo/Documents/PhD");
  assert.equal(out[0].note, "thesis");
});

test("a saved project with no workspace still appears, with no sessions", () => {
  const out = mergeProjects(
    [],
    { projects: [{ id: "old", label: "Old thing", folder: "/x", note: "" }] },
    live(),
  );
  assert.equal(out.length, 1);
  assert.equal(out[0].workspaceId, null);
  assert.equal(out[0].sessions, 0);
});

test("a project waiting on the user sorts first, then the busier ones", () => {
  const out = mergeProjects(
    [{ id: "w1", label: "Quiet" }, { id: "w2", label: "Busy" }, { id: "w3", label: "Waiting" }],
    { projects: [] },
    live({
      Quiet: { count: 1, blocked: false, folders: [] },
      Busy: { count: 4, blocked: false, folders: [] },
      Waiting: { count: 1, blocked: true, folders: [] },
    }),
  );
  assert.deepEqual(out.map((p) => p.label), ["Waiting", "Busy", "Quiet"]);
});

test("saving keeps only the fields the file owns", () => {
  const reg = toRegistry([
    { id: "a", label: "A", folder: "/a", note: "n", workspaceId: "w1", sessions: 3, blocked: true, liveFolders: ["/a"] },
  ]);
  assert.deepEqual(reg, { projects: [{ id: "a", label: "A", folder: "/a", note: "n" }] });
});

// The exact shapes herdr prints (captured from `herdr workspace list` and
// `herdr pane list` on 2026-11-27): the workspace field is `workspace_id`.
const HERDR_WORKSPACES = [
  { workspace_id: "w2", label: "FFBE-COUCOU", pane_count: 3, tab_count: 2 },
  { workspace_id: "w3", label: "PhD", pane_count: 1, tab_count: 1 },
];
const HERDR_PANES = [
  { pane_id: "w2:p1", workspace_id: "w2", cwd: "/home/deo", agent: null },
  { pane_id: "w2:p4", workspace_id: "w2", cwd: "/home/deo", agent: "claude", agent_status: "idle" },
  { pane_id: "w2:p5", workspace_id: "w2", cwd: "/home/deo/sprite-forge", agent: "codex", agent_status: "working" },
  { pane_id: "w3:p1", workspace_id: "w3", cwd: "/home/deo", agent: "claude", agent_status: "blocked" },
];

test("live sessions come from the panes that have an agent, not the shells", () => {
  const { workspaces, sessions } = liveFrom(HERDR_WORKSPACES, HERDR_PANES);
  assert.deepEqual(workspaces.map((w) => w.label), ["FFBE-COUCOU", "PhD"]);
  const ffbe = sessions("FFBE-COUCOU");
  assert.equal(ffbe.count, 2, "the bare shell on w2:p1 is not a session");
  assert.equal(ffbe.blocked, false);
  assert.deepEqual(ffbe.folders.sort(), ["/home/deo", "/home/deo/sprite-forge"]);
  const phd = sessions("PhD");
  assert.equal(phd.count, 1);
  assert.equal(phd.blocked, true, "a blocked agent marks the project");
});

test("a normalised payload with `id` instead of `workspace_id` still works", () => {
  const { workspaces, sessions } = liveFrom(
    [{ id: "w9", label: "Normalised" }],
    [{ workspace_id: "w9", agent: "claude", agent_status: "idle", cwd: "/x" }],
  );
  assert.equal(workspaces[0].id, "w9");
  assert.equal(sessions("Normalised").count, 1);
});

test("the real payloads make a project list with the right counts", () => {
  const { workspaces, sessions } = liveFrom(HERDR_WORKSPACES, HERDR_PANES);
  const out = mergeProjects(workspaces, { projects: [] }, sessions);
  // PhD has a blocked agent, so it leads the panel; then the busier project.
  assert.deepEqual(out.map((p) => [p.label, p.sessions]), [["PhD", 1], ["FFBE-COUCOU", 2]]);
  assert.equal(out.find((p) => p.label === "PhD").blocked, true);
});
