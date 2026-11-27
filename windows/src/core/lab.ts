// The lab's projects: what herdr calls a workspace, plus the two things herdr
// cannot know — the folder on disk and the one line that says what the project
// is for. Stored by Rust in ~/.config/coucou/lab-projects.json (src-tauri/src/lab.rs).

import { Bridge } from "./bridge";

export interface Project {
  id: string;
  label: string;
  folder: string;
  note: string;
}

export interface Registry {
  projects: Project[];
}

/** A project as the panel shows it, with the sessions herdr has in it. */
export interface LabProject extends Project {
  /** herdr workspace id ("w2") when the project is also a live workspace. */
  workspaceId: string | null;
  /** How many agent sessions herdr reports in it. */
  sessions: number;
  /** Anything in it waiting on the user. */
  blocked: boolean;
  /** Folders the panes actually run in, which is the best guess at the folder. */
  liveFolders: string[];
}

/** herdr's workspace shape, as the bridge returns it. */
export interface WorkspaceLike {
  id: string;
  label: string;
}

/** One pane as `herdr pane list` reports it (the fields this module reads). */
export interface PaneLike {
  pane_id?: string;
  workspace_id?: string;
  agent?: string | null;
  agent_status?: string | null;
  cwd?: string | null;
}

/**
 * herdr's two payloads, reduced to what the panel needs: the workspaces, and
 * for each one its live agent sessions (a pane with no agent is a bare shell —
 * it is not a session).
 *
 * herdr names the workspace field `workspace_id`, not `id`; both are accepted so
 * a normalised payload keeps working.
 */
export function liveFrom(
  workspaces: readonly Record<string, unknown>[],
  panes: readonly PaneLike[],
): { workspaces: WorkspaceLike[]; sessions: (label: string) => { count: number; blocked: boolean; folders: string[] } } {
  const list: WorkspaceLike[] = [];
  for (const w of workspaces) {
    const id = typeof w?.workspace_id === "string" ? w.workspace_id : typeof w?.id === "string" ? w.id : null;
    if (!id) continue;
    list.push({ id, label: String(w.label ?? id) });
  }
  const sessions = (label: string) => {
    const id = list.find((w) => w.label === label)?.id;
    const mine = panes.filter((p) => p && p.workspace_id === id && p.agent);
    return {
      count: mine.length,
      blocked: mine.some((p) => p.agent_status === "blocked"),
      folders: [...new Set(mine.map((p) => String(p.cwd ?? "")).filter(Boolean))],
    };
  };
  return { workspaces: list, sessions };
}

/** The same slug rule as Rust's `id_for`, so ids match across the two halves. */
export function idFor(label: string): string {
  const out = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return out || "project";
}

/**
 * herdr workspaces and the register merged into one list: every workspace
 * appears (so a new one is never invisible), every saved project appears even
 * when herdr has closed it. A workspace matching a saved project takes that
 * project's folder and note.
 *
 * `sessionsFor(workspaceLabel)` gives the live sessions of a workspace, so the
 * panel can show how busy each project is without knowing how tasks are keyed.
 */
export function mergeProjects(
  workspaces: readonly WorkspaceLike[],
  registry: Registry,
  sessionsFor: (workspaceLabel: string) => { count: number; blocked: boolean; folders: string[] },
): LabProject[] {
  const out: LabProject[] = [];
  const claimed = new Set<string>();

  for (const w of workspaces) {
    const id = idFor(w.label);
    const saved = registry.projects.find((p) => p.id === id || p.label === w.label);
    if (saved) claimed.add(saved.id);
    const live = sessionsFor(w.label);
    out.push({
      id: saved?.id ?? id,
      label: saved?.label || w.label,
      folder: saved?.folder || live.folders[0] || "",
      note: saved?.note || "",
      workspaceId: w.id,
      sessions: live.count,
      blocked: live.blocked,
      liveFolders: live.folders,
    });
  }

  for (const p of registry.projects) {
    if (claimed.has(p.id)) continue;
    out.push({ ...p, workspaceId: null, sessions: 0, blocked: false, liveFolders: [] });
  }

  // Busy projects first, then a project waiting on the user, then by name.
  return out.sort((a, b) =>
    Number(b.blocked) - Number(a.blocked) ||
    b.sessions - a.sessions ||
    a.label.localeCompare(b.label));
}

/** The register to save: only the fields the file owns. */
export function toRegistry(projects: readonly LabProject[]): Registry {
  return {
    projects: projects.map(({ id, label, folder, note }) => ({ id, label, folder, note })),
  };
}

export const Lab = {
  load: () => Bridge.labProjects(),
  save: (registry: Registry) => Bridge.labProjectsSet(registry),
};
