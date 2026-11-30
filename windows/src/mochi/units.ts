// A Camp unit for every herdr session: the party first (minus whoever is the
// companion), then the other Camp characters that have art. A
// session keeps its unit for as long as it lives. The Plasma widget picks the
// same way (linux/plasma/org.coucou.lab/contents/code/lab.js).

import type { AgentTask } from "../core/state";
import {
  DEFAULT_BASE_URL, animForState, companionDir, drawSprite, frameIndex, leaderCharId, loadSprite, spriteAnimates, type SpriteSet,
} from "./sprite";

export interface UnitTiers {
  /** Party members other than the leader, as sprite directory names. */
  party: string[];
  /** The other Camp characters with art here. */
  others: string[];
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

export function unitTiers(partyApi: unknown, curated: unknown, companion: string = companionDir()): UnitTiers {
  const api = isObj(partyApi) ? partyApi : {};
  const members = (Array.isArray(api.members) ? api.members : []).filter(isObj);
  // The companion is not also a session's unit; "leader" names the party's own.
  const leader = companion === "leader" ? leaderCharId(partyApi) : companion;
  const dirOf = (id: unknown) => {
    const character = members.find((m) => m.id === id)?.character;
    return typeof character === "string" && character ? character : String(id);
  };
  const party = [...new Set((Array.isArray(api.party) ? api.party : []).map(dirOf))].filter((d) => d !== leader);
  const list = isObj(curated) && Array.isArray(curated.characters) ? curated.characters.filter(isObj) : [];
  const others = [...new Set(list.map((c) => String(c.dir || c.id || "")))]
    .filter((d) => d && d !== leader && !party.includes(d));
  return { party, others };
}

export function unitHash(text: string): number {
  let h = 0;
  for (let i = 0; i < text.length; i++) h = (h * 31 + text.charCodeAt(i)) >>> 0;
  return h;
}

/**
 * Pane id → unit directory. Panes already assigned keep their unit; a new one
 * takes a free party member, then a free other, starting at a place that
 * depends only on its id. With more sessions than units, units repeat.
 */
export function assignUnits(
  before: Readonly<Record<string, string>>, panes: readonly string[], tiers: UnitTiers,
): Record<string, string> {
  const all = [...tiers.party, ...tiers.others];
  const out: Record<string, string> = {};
  const taken = new Set<string>();
  for (const pane of panes) {
    const kept = before[pane];
    if (kept && all.includes(kept)) {
      out[pane] = kept;
      taken.add(kept);
    }
  }
  for (const pane of [...panes].sort()) {
    if (out[pane] || all.length === 0) continue;
    let pick: string | undefined;
    for (const tier of [tiers.party, tiers.others]) {
      for (let i = 0; i < tier.length && !pick; i++) {
        const candidate = tier[(unitHash(pane) + i) % tier.length];
        if (!taken.has(candidate)) pick = candidate;
      }
      if (pick) break;
    }
    out[pane] = pick ?? all[unitHash(pane) % all.length];
    taken.add(out[pane]);
  }
  return out;
}

// ── On screen ─────────────────────────────────────────────────────────────────

const REFRESH_MS = 60_000;
const FRAME_MS = 125;

let tiers: UnitTiers = { party: [], others: [] };
let tiersAt = 0;
/** The Camp's own names for its units; a sheet's name may be the Japanese one. */
let names: Record<string, string> = {};
let assigned: Record<string, string> = {};
const sets = new Map<string, SpriteSet | null | Promise<void>>();
const live = new Map<HTMLCanvasElement, { pane: string; state: AgentTask["state"] }>();
let timer: number | undefined;
let changed: () => void = () => {};

async function json(url: string): Promise<unknown> {
  const r = await fetch(url, { cache: "no-store", signal: AbortSignal.timeout(4000) });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return r.json();
}

async function refreshTiers() {
  tiersAt = Date.now();
  try {
    const api = await json(`${DEFAULT_BASE_URL}/api/party`);
    const curated = await json(`${DEFAULT_BASE_URL}/static/companion/party.json`).catch(() => null);
    const members = (api as { members?: { id?: string; character?: string; name?: string }[] }).members ?? [];
    names = Object.fromEntries(members.filter((m) => m.name).map((m) => [m.character || m.id, m.name!]));
    const next = unitTiers(api, curated);
    if (JSON.stringify(next) !== JSON.stringify(tiers)) {
      tiers = next;
      version++;
      changed();
    }
  } catch {
    /* Mission Control is not there: the sessions stay as chips. */
  }
}

/**
 * A sheet frame drawn for a marker: sized by the character's own height rather
 * than the frame's, which is mostly room for effects, with its feet at the
 * bottom centre. Null when the sheet does not say where those are.
 */
export function markerRect(set: SpriteSet, anim: SpriteSet["anims"]["idle"], size: number) {
  const idle = set.anims.idle;
  if (!idle.charH || !idle.anchor || !anim.anchor) return null;
  // charH includes raised weapons, so a little over the box still fits well.
  const k = (size * 1.15) / idle.charH;
  return { x: size / 2 - anim.anchor[0] * k, y: size * 0.94 - anim.anchor[1] * k, w: anim.frameW * k, h: anim.frameH * k };
}

function paint(canvas: HTMLCanvasElement, pane: string, state: AgentTask["state"]) {
  const set = sets.get(assigned[pane] ?? "");
  const ctx = canvas.getContext("2d");
  if (!ctx || !set || set instanceof Promise) return;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  // A resting unit stands still: only work and waiting move.
  const t = state === "idle" ? 0 : performance.now();
  const anim = set.anims[animForState(state, set.anims)] ?? set.anims.idle;
  const at = markerRect(set, anim, canvas.width);
  if (!at || !anim.image) {
    drawSprite(ctx, canvas.width, canvas.height, set, state, t);
    return;
  }
  const frame = frameIndex(anim, t);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(anim.image, (frame % anim.cols) * anim.frameW, Math.floor(frame / anim.cols) * anim.frameH,
    anim.frameW, anim.frameH, at.x, at.y, at.w, at.h);
}

function tick() {
  for (const [canvas, unit] of live) {
    if (!canvas.isConnected) {
      live.delete(canvas);
      continue;
    }
    const set = sets.get(assigned[unit.pane] ?? "");
    if (set && !(set instanceof Promise) && unit.state !== "idle" && spriteAnimates(set, unit.state)) {
      if (!document.hidden) paint(canvas, unit.pane, unit.state);
    }
  }
  if (live.size === 0 && timer !== undefined) {
    window.clearInterval(timer);
    timer = undefined;
  }
}

let version = 0;

/** Goes up when unit art arrives or the party changes: part of the views' cache keys. */
export function unitsVersion(): number {
  return version;
}

/** Called when a unit's art arrives, so the views draw their markers again. */
export function onUnitsChanged(listener: () => void) {
  changed = listener;
}

/**
 * The unit standing for a herdr session, `size` CSS pixels, or null until its
 * art is there (or when Mission Control is not): the caller shows a chip then.
 */
export function createUnitMarker(task: AgentTask, size: number, panes: readonly string[]): HTMLElement | null {
  if (task.source !== "herdr" || typeof document === "undefined") return null;
  if (Date.now() - tiersAt > REFRESH_MS) void refreshTiers();
  assigned = assignUnits(assigned, panes.includes(task.id) ? panes : [...panes, task.id], tiers);
  const dir = assigned[task.id];
  if (!dir) return null;
  const set = sets.get(dir);
  if (set === undefined) {
    sets.set(dir, loadSprite(dir).then((loaded) => {
      sets.set(dir, loaded);
      if (loaded) {
        version++;
        changed();
      }
    }));
  }
  if (!set || set instanceof Promise) return null;
  const canvas = document.createElement("canvas");
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = canvas.height = Math.round(size * dpr);
  canvas.className = "unit-marker";
  canvas.style.width = canvas.style.height = `${size}px`;
  canvas.dataset.state = task.state;
  canvas.title = `${task.name} · ${names[dir] ?? set.name}`;
  live.set(canvas, { pane: task.id, state: task.state });
  paint(canvas, task.id, task.state);
  timer ??= window.setInterval(tick, FRAME_MS);
  return canvas;
}
