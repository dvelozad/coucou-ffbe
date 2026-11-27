// The lab: the projects this machine is working on, each with the sessions
// herdr has in it, and the two things herdr cannot know — where the project
// lives on disk and what it is for. herdr's workspaces are the source of the
// live half; the register (src-tauri/src/lab.rs) keeps the rest.

import { h, clear } from "../../views/dom";
import { t } from "../../i18n/i18n";
import { Bridge } from "../../core/bridge";
import { Lab, liveFrom, mergeProjects, toRegistry, type LabProject } from "../../core/lab";
import type { HubContext } from "../shell";

/** What herdr reports, reduced to what the panel needs. */
async function liveProjects() {
  const [ws, panes] = await Promise.all([Bridge.herdrWorkspaces(), Bridge.herdrPanes()]);
  const listings = (ws as any)?.result?.workspaces ?? (ws as any)?.workspaces ?? [];
  const paneList = (panes as any)?.result?.panes ?? (panes as any)?.panes ?? [];
  const live = liveFrom(Array.isArray(listings) ? listings : [], Array.isArray(paneList) ? paneList : []);
  return { workspaces: live.workspaces, byWorkspace: live.sessions };
}

export async function labPage(page: HTMLElement, ctx: HubContext) {
  const list = h("div", { class: "lab-projects" });
  let projects: LabProject[] = [];
  let error = "";

  const save = h("button", { class: "hub-btn", text: t("Save") });
  const mail = h("button", { class: "hub-btn", text: t("Mail") });
  page.append(ctx.hero("lab", t("Projects"), null, [mail, save]));

  const reload = async () => {
    error = "";
    clear(list);
    try {
      const { workspaces, byWorkspace } = await liveProjects();
      const registry = (await Lab.load()) ?? { projects: [] };
      projects = mergeProjects(workspaces, registry, byWorkspace);
    } catch {
      error = "herdr is not reachable.";
      projects = [];
    }
    paint();
  };

  const paint = () => {
    clear(list);
    if (error) list.append(h("div", { class: "hub-note", text: error }));
    for (const p of projects) {
      const row = h("div", { class: "lab-project", "data-blocked": p.blocked ? "1" : "0" });
      row.append(
        h("span", { class: "lab-project-state", title: `${p.sessions}` }),
        h("span", { class: "lab-project-name", text: p.label }),
        h("span", { class: "lab-project-count", text: p.sessions ? String(p.sessions) : "" }),
      );
      const folder = h("input", {
        class: "lab-input",
        placeholder: p.liveFolders[0] || "/home/deo/…",
        value: p.folder,
      }) as HTMLInputElement;
      const note = h("input", { class: "lab-input lab-note-input", placeholder: t("Name"), value: p.note }) as HTMLInputElement;
      folder.addEventListener("change", () => { p.folder = folder.value; });
      note.addEventListener("change", () => { p.note = note.value; });
      row.append(folder, note);
      list.append(row);
    }
    if (!projects.length && !error) {
      list.append(h("div", { class: "hub-note", text: t("Projects") }));
    }
  };

  save.addEventListener("click", async () => {
    await Lab.save(toRegistry(projects));
    save.textContent = t("Save");
  });
  mail.addEventListener("click", () => ctx.navigate("labMail"));

  page.append(list);
  await reload();
}
