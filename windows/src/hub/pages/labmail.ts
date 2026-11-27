// The lab mailbox: the mail the Mission Control dashboard already collects
// (mail-hub), read over HTTP instead of through Outlook. This is the Linux and
// macOS path; the Windows build keeps the Outlook pages.
//
// Read-only on purpose: the dashboard exposes a browse endpoint, not the
// actions (flag, junk, reply) the Outlook card has. Each row shows what the
// endpoint gives — account, sender, subject, time, snippet — and nothing it
// does not.

import { h, clear } from "../../views/dom";
import { t } from "../../i18n/i18n";
import type { HubContext } from "../shell";

export interface LabMailItem {
  id: number | string;
  account: string;
  folder: string;
  role: string;
  subject: string;
  from: string;
  date: string;
  is_read: boolean;
  has_attach: boolean;
  snippet: string;
}

const BASE_KEY = "coucou.lab.mailBase";

/**
 * Where the mailbox lives. A dashboard beside the app first (fast, local),
 * then the one on BigMSI over the tailnet, which is where the mail actually
 * is when this machine has none. The first that answers is remembered.
 */
const CANDIDATES = ["http://127.0.0.1:8811", "https://bigmsi.tail500ddf.ts.net:8811"];

let base: string | null = null;

function stored(): string | null {
  try {
    return localStorage.getItem(BASE_KEY);
  } catch {
    return null;
  }
}

function remember(url: string) {
  base = url;
  try {
    localStorage.setItem(BASE_KEY, url);
  } catch {
    /* a blocked localStorage only costs the hint */
  }
}

async function fetchFrom(url: string, limit: number): Promise<LabMailItem[]> {
  const r = await fetch(`${url}/api/mail?limit=${limit}`, { cache: "no-store" });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  const data = (await r.json()) as { items?: LabMailItem[] };
  if (!Array.isArray(data.items)) throw new Error(`${url}: unexpected payload`);
  return data.items;
}

/** The mailbox, from whichever dashboard answers first. */
export async function loadLabMail(limit = 60): Promise<{ items: LabMailItem[]; base: string }> {
  const order: string[] = [];
  const hint = stored();
  if (hint) order.push(hint);
  if (base && !order.includes(base)) order.push(base);
  for (const c of CANDIDATES) if (!order.includes(c)) order.push(c);

  let last: unknown = null;
  for (const url of order) {
    try {
      const items = await fetchFrom(url, limit);
      remember(url);
      return { items, base: url };
    } catch (err) {
      last = err;
    }
  }
  throw last instanceof Error ? last : new Error("no dashboard answered");
}

/** "2026-11-27T14:13:27+00:00" → "14:13" today, "26 Nov" otherwise. */
export function mailWhen(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const sameDay = d.toDateString() === now.toDateString();
  if (sameDay) return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return d.toLocaleDateString([], { day: "numeric", month: "short" });
}

/** "Grace Hopper <hopper@example.org>" → "Grace Hopper". */
export function senderOf(from: string): string {
  const n = from.indexOf("<");
  const name = (n > 0 ? from.slice(0, n) : from).trim().replace(/^"|"$/g, "");
  return name || from;
}

export async function labMailPage(page: HTMLElement, ctx: HubContext) {
  const list = h("div", { class: "hub-note" });
  let items: LabMailItem[] = [];
  let where = "";
  let error = "";
  let unreadOnly = false;
  let loading = false;

  const refresh = h("button", { class: "hub-btn", text: t("Refresh") });
  const unread = h("button", { class: "hub-btn", text: t("Unread") });
  page.append(ctx.hero("labMail", t("Mail"), null, [unread, refresh]));

  const paint = () => {
    clear(list);
    if (loading) {
      list.append(h("div", { class: "hub-note", text: "…" }));
      return;
    }
    if (error) {
      list.append(h("div", { class: "hub-note", text: error }));
      return;
    }
    const shown = unreadOnly ? items.filter((m) => !m.is_read) : items;
    if (!shown.length) {
      list.append(h("div", { class: "hub-note", text: t("Mail") }));
      return;
    }
    for (const m of shown) {
      const row = h(
        "div",
        { class: "lab-mail-row", title: m.snippet },
        h("span", { class: "lab-mail-dot", "data-unread": m.is_read ? "0" : "1" }),
        h("span", { class: "lab-mail-from", text: senderOf(m.from) }),
        h("span", { class: "lab-mail-subject", text: m.subject || "(" + m.folder + ")" }),
        h("span", { class: "lab-mail-acct", text: m.account }),
        h("span", { class: "lab-mail-when", text: mailWhen(m.date) }),
      );
      row.dataset.unread = m.is_read ? "0" : "1";
      list.append(row);
    }
    list.append(h("div", { class: "hub-note", style: "opacity:.6", text: where }));
  };

  const load = async () => {
    loading = true;
    error = "";
    paint();
    try {
      const res = await loadLabMail();
      items = res.items;
      where = res.base;
    } catch {
      error = "The lab dashboard is not reachable.";
    } finally {
      loading = false;
      paint();
    }
  };

  refresh.addEventListener("click", () => void load());
  unread.addEventListener("click", () => {
    unreadOnly = !unreadOnly;
    unread.classList.toggle("on", unreadOnly);
    paint();
  });

  page.append(list);
  await load();
}
