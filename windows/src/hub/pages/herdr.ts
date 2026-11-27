// herdr, as a panel rather than a badge: every workspace it knows, every pane
// in it, the agent running there and what it is doing, with the four things one
// actually wants from this window — jump to a pane, read its screen, type into
// it, or start an agent in an empty one.
//
// Read-only by default: nothing here acts without a click, and every action
// shows its exact command first (the same rule the island card follows).

import { h, clear } from "../../views/dom";
import { t } from "../../i18n/i18n";
import { Bridge } from "../../core/bridge";
import type { HubContext } from "../shell";

interface Pane {
  id: string;
  label: string;
  agent: string;
  state: string;
  cwd: string;
}

interface Workspace {
  id: string;
  label: string;
  number: number | string;
  focused: boolean;
  panes: Pane[];
}

const REFRESH_MS = 5000;

/** herdr prints either `{result:{…}}` (CLI) or the bare object. */
function payload(v: unknown): any {
  const any = v as any;
  return any?.result ?? any ?? {};
}

/**
 * Panes and workspaces as one tree. A pane with no agent is a shell: it is
 * listed (it is where a new agent would start) but it is not a session.
 */
export function herdrTree(panesRaw: unknown, agentsRaw: unknown, workspacesRaw: unknown): Workspace[] {
  const panes: any[] = payload(panesRaw).panes ?? [];
  const agents: any[] = payload(agentsRaw).agents ?? [];
  const workspaces: any[] = payload(workspacesRaw).workspaces ?? [];
  const byPane = new Map<string, any>();
  for (const a of agents) if (a?.pane_id) byPane.set(String(a.pane_id), a);

  const list: Workspace[] = workspaces.map((w) => ({
    id: String(w.workspace_id ?? w.id ?? ""),
    label: String(w.label ?? w.workspace_id ?? ""),
    number: w.number ?? "",
    focused: Boolean(w.focused),
    panes: [],
  }));

  for (const p of panes) {
    const id = String(p.pane_id ?? "");
    if (!id) continue;
    const wsId = String(p.workspace_id ?? id.split(":")[0]);
    let ws = list.find((w) => w.id === wsId);
    if (!ws) {
      ws = { id: wsId, label: wsId, number: "", focused: false, panes: [] };
      list.push(ws);
    }
    const a = byPane.get(id);
    ws.panes.push({
      id,
      label: String(p.label ?? a?.name ?? p.terminal_title_stripped ?? id),
      agent: String(p.agent ?? a?.agent ?? ""),
      state: String(a?.agent_status ?? p.agent_status ?? "unknown"),
      cwd: String(p.cwd ?? ""),
    });
  }

  // A working project before an idle one, and a waiting agent before all.
  const rank = (s: string) => (s === "blocked" ? 0 : s === "working" ? 1 : s === "idle" ? 2 : 3);
  for (const w of list) w.panes.sort((a, b) => rank(a.state) - rank(b.state) || a.id.localeCompare(b.id));
  return list.sort((a, b) => Number(b.focused) - Number(a.focused) || String(a.number).localeCompare(String(b.number)));
}

/** The number of agent sessions, and how many are waiting on the user. */
export function herdrCounts(tree: Workspace[]) {
  let sessions = 0;
  let blocked = 0;
  for (const w of tree) for (const p of w.panes) {
    if (!p.agent) continue;
    sessions++;
    if (p.state === "blocked") blocked++;
  }
  return { sessions, blocked };
}

export async function herdrPage(page: HTMLElement, ctx: HubContext) {
  const body = h("div", { class: "herdr-tree" });
  let tree: Workspace[] = [];
  let error = "";
  let timer: number | null = null;
  const open = new Set<string>();

  const refresh = h("button", { class: "hub-btn", text: t("Refresh") });
  page.append(ctx.hero("herdr", "herdr", null, [refresh]));

  const summary = h("div", { class: "herdr-summary" });
  page.append(summary, body);

  const run = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      noteBox.textContent = "";
    } catch (err) {
      noteBox.textContent = err instanceof Error ? err.message : String(err);
    }
  };
  const noteBox = h("div", { class: "herdr-note" });
  page.append(noteBox);

  const row = (p: Pane): HTMLElement => {
    const el = h("div", { class: "herdr-row", "data-state": p.state });
    el.append(
      h("span", { class: "herdr-dot" }),
      h("span", { class: "herdr-pane", text: p.id }),
      h("span", { class: "herdr-label", text: p.label }),
      h("span", { class: "herdr-agent", text: p.agent || "shell" }),
      h("span", { class: "herdr-cwd", text: p.cwd.replace(/^\/home\/[^/]+/, "~") }),
    );

    const acts = h("span", { class: "herdr-acts" });
    if (p.agent) {
      const focus = h("button", { class: "hub-btn small", text: t("Open") });
      focus.addEventListener("click", () => void run(() => Bridge.herdrFocus(p.id)));
      acts.append(focus);
    }
    const read = h("button", { class: "hub-btn small", title: p.id, text: "▾" });
    const send = h("button", { class: "hub-btn small", text: "↑" });
    acts.append(read, send);
    el.append(acts);

    const detail = h("div", { class: "herdr-detail", style: "display:none" });
    const pre = h("pre", { class: "herdr-screen" });
    const input = h("input", { class: "lab-input", placeholder: t("Reply") }) as HTMLInputElement;
    const go = h("button", { class: "hub-btn small", text: "↵" });
    go.addEventListener("click", () => {
      const text = input.value.trim();
      if (!text) return;
      void run(() => Bridge.herdrSend(p.id, text));
      input.value = "";
    });
    detail.append(pre, h("div", { class: "herdr-send" }, input, go));

    read.addEventListener("click", async () => {
      const showing = detail.style.display !== "none";
      detail.style.display = showing ? "none" : "";
      if (!showing) {
        pre.textContent = "…";
        try {
          const res = await Bridge.herdrScreen(p.id, 40);
          pre.textContent = res?.text ?? "";
        } catch (err) {
          pre.textContent = err instanceof Error ? err.message : String(err);
        }
      }
    });
    if (open.has(p.id)) {
      detail.style.display = "";
      void Bridge.herdrScreen(p.id, 40).then((r) => { pre.textContent = r?.text ?? ""; }).catch(() => {});
    }

    return h("div", { class: "herdr-pane-block" }, el, detail);
  };

  const paint = () => {
    clear(body);
    clear(summary);
    if (error) {
      body.append(h("div", { class: "hub-note", text: error }));
      return;
    }
    const { sessions, blocked } = herdrCounts(tree);
    summary.append(
      h("span", { class: "herdr-stat", text: `${tree.length} workspaces` }),
      h("span", { class: "herdr-stat", text: `${sessions} sessions` }),
      h("span", { class: "herdr-stat", "data-blocked": blocked ? "1" : "0", text: `${blocked} waiting` }),
    );
    for (const ws of tree) {
      const section = h("section", { class: "herdr-ws" });
      section.append(h("header", { class: "herdr-ws-head" },
        h("span", { class: "herdr-ws-num", text: String(ws.number || "") }),
        h("span", { class: "herdr-ws-label", text: ws.label }),
        ws.focused ? h("span", { class: "herdr-focus", text: "focused" }) : null,
        h("span", { class: "herdr-ws-count", text: `${ws.panes.filter((p) => p.agent).length}` }),
      ));
      const list = h("div", { class: "herdr-rows" });
      for (const p of ws.panes) list.append(row(p));
      if (!ws.panes.length) list.append(h("div", { class: "hub-note", text: "—" }));
      section.append(list);
      body.append(section);
    }
  };

  const load = async () => {
    try {
      const [panes, agents, workspaces] = await Promise.all([
        Bridge.herdrPanes(), Bridge.herdrAgents(), Bridge.herdrWorkspaces(),
      ]);
      if (panes == null) {
        error = "herdr is not running.";
      } else {
        error = "";
        tree = herdrTree(panes, agents, workspaces);
      }
    } catch {
      error = "herdr is not reachable.";
    }
    paint();
  };

  refresh.addEventListener("click", () => void load());
  page.append(h("div", { style: "height:8px" }));
  await load();
  timer = window.setInterval(() => { if (document.visibilityState === "visible") void load(); }, REFRESH_MS);
  window.addEventListener("pagehide", () => { if (timer != null) window.clearInterval(timer); });
}
