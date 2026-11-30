// The FFBE sprite companion: the party leader from Mission Control (the local
// dashboard on 127.0.0.1:8811) drawn in Mochi's place. No art ships with
// Coucou: sheets are fetched at run time, and when the server is not there
// loadSprites gives null and Mochi stays.
// A sheet is one row of frames, or a grid of `cols` per row.

import type { BotStateName } from "../core/layout";

export type CharacterKind = "mochi" | "sprite";

export const CHARACTER_KINDS: readonly CharacterKind[] = ["mochi", "sprite"];

/** A value this build doesn't know reads as the default. */
export function characterSetting(value: unknown): CharacterKind {
  // Sprite only. Mochi is still drawn, but only as the offline fallback when
  // Mission Control cannot be reached — it is no longer a choice.
  void value;
  return "sprite";
}

// The Mission Control dashboard that serves the party and the sprite sheets.
// It defaults to this machine's loopback, and a build can point it elsewhere —
// which is how a Coucou running on another computer reaches bigmsi's dashboard:
//   VITE_SPRITE_BASE=https://bigmsi.tail500ddf.ts.net:8811 npm run tauri dev
export const DEFAULT_BASE_URL =
  (import.meta as ImportMeta & { env?: Record<string, string | undefined> })
    .env?.VITE_SPRITE_BASE || "http://127.0.0.1:8811";
const TIMEOUT_MS = 2000;

/** Coucou's character: a Final Fantasy Moogle, by its sprite directory. Mog,
 *  of Narshe (FFVI), is the default; the classic FFBE Moogle is the other. */
export const MOOGLES = { mog: "u206003007", moogle: "u100008806" } as const;
const COMPANION_KEY = "coucou.companion";

/** Remembers a companion picked elsewhere (the KDE widget's menu); "" is the
 *  default. False when nothing changed or the name is not a sprite directory. */
export function setCompanionDir(dir: string): boolean {
  const next = dir || MOOGLES.mog;
  if (!/^[A-Za-z0-9_-]{1,40}$/.test(next) || next === companionDir()) return false;
  try {
    globalThis.localStorage?.setItem(COMPANION_KEY, next);
  } catch {
    return false;
  }
  return true;
}

/** The companion's directory, or "leader" for Mission Control's party leader.
 *  `localStorage["coucou.companion"]` overrides the default. */
export function companionDir(): string {
  let picked: string | null = null;
  try {
    picked = globalThis.localStorage?.getItem(COMPANION_KEY) ?? null;
  } catch {
    /* no storage: the default */
  }
  return picked && /^[A-Za-z0-9_-]{1,40}$/.test(picked) ? picked : MOOGLES.mog;
}

/** Why the last load failed, or "" when it worked. Diagnostics only. */
export let lastSpriteError = "";

/** The animations Coucou uses, in the order they are looked for. */
export const SPRITE_ANIMS = [
  "idle", "atk", "win", "dead", "magic_atk", "limit_atk",
  // For the reactions: a ready stance, a charge, a jump and a fall.
  "standby", "magic_standby", "jump", "dying",
] as const;
export type SpriteAnimName = (typeof SPRITE_ANIMS)[number];

export interface SpriteAnim {
  sheet: string;
  /** Absolute URL of the sheet. */
  url: string;
  frameW: number;
  frameH: number;
  count: number;
  fps: number;
  /** Frames per row: a sheet may be a grid. */
  cols: number;
  /** Each frame's length in game ticks (60 a second), when the sheet says. */
  delays?: number[];
  /** The character's own height in a frame, without effects, when the sheet says. */
  charH?: number;
  /** Where the feet are in a frame, when the sheet says. */
  anchor?: [number, number];
  /** Null until loaded (and in tests). */
  image: CanvasImageSource | null;
}

/** One character as party.json describes it. */
export interface SpriteChar {
  id: string;
  name: string;
  dir: string;
  scale: number;
  displayHeight: number;
  animations: Record<string, Omit<SpriteAnim, "url" | "image">>;
}

export interface SpriteSet {
  id: string;
  name: string;
  displayHeight: number;
  anims: { idle: SpriteAnim } & Partial<Record<Exclude<SpriteAnimName, "idle">, SpriteAnim>>;
}

// ── Pure parts ────────────────────────────────────────────────────────────────

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const posNum = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) && v > 0 ? v : null);

function parseAnim(raw: unknown, base: string, dir: string): SpriteAnim | null {
  if (!isObj(raw) || typeof raw.sheet !== "string" || !raw.sheet) return null;
  const frameW = posNum(raw.frameW);
  const frameH = posNum(raw.frameH);
  const count = posNum(raw.count);
  if (frameW == null || frameH == null || count == null) return null;
  return {
    sheet: raw.sheet,
    url: `${base}/static/companion/${encodeURIComponent(dir)}/${encodeURIComponent(raw.sheet)}`,
    frameW,
    frameH,
    count: Math.floor(count),
    fps: posNum(raw.fps) ?? 1,
    cols: Math.max(1, Math.floor(posNum(raw.cols) ?? count)),
    ...(Array.isArray(raw.delays) && raw.delays.length === Math.floor(count) && raw.delays.every((n) => posNum(n) != null)
      ? { delays: raw.delays.map(Number) }
      : {}),
    ...(posNum(raw.charH) ? { charH: posNum(raw.charH)! } : {}),
    ...(Array.isArray(raw.anchor) && raw.anchor.length === 2 && raw.anchor.every((n) => Number.isFinite(n))
      ? { anchor: [Number(raw.anchor[0]), Number(raw.anchor[1])] as [number, number] }
      : {}),
    image: null,
  };
}

/**
 * The party leader's id: the member Mission Control marks `active` — the one
 * its Camp shows — falling back to `party[0]`. Null when the payload has no
 * usable party.
 */
export function leaderId(partyApi: unknown): string | null {
  if (!isObj(partyApi) || !Array.isArray(partyApi.party)) return null;
  const members = Array.isArray(partyApi.members) ? partyApi.members : [];
  const has = (id: unknown) => members.some((m) => isObj(m) && m.id === id);
  const activeId = typeof partyApi.active === "string" && partyApi.active ? partyApi.active : null;
  const leader = has(activeId) ? activeId : partyApi.party[0];
  return typeof leader === "string" && leader ? leader : null;
}

/**
 * The name the leader's manifest entry goes by: its `character` when the
 * member sets one, else its id. It is also the directory the unit's sheets and
 * its own manifest.json live in.
 */
export function leaderCharId(partyApi: unknown): string | null {
  const leader = leaderId(partyApi);
  if (!leader) return null;
  const raw = isObj(partyApi) ? partyApi.members : undefined;
  const members: unknown[] = Array.isArray(raw) ? raw : [];
  const member = members.find((m): m is Record<string, unknown> => isObj(m) && m.id === leader);
  return typeof member?.character === "string" && member.character ? member.character : leader;
}

/**
 * One manifest entry — a curated party.json character or the `manifest.json`
 * that sits inside a unit's sprite directory — as a sprite set without images.
 * Null when it has no usable idle animation.
 */
export function spriteFromChar(ch: unknown, id: string, baseUrl = DEFAULT_BASE_URL): SpriteSet | null {
  if (!isObj(ch) || !isObj(ch.animations)) return null;
  const dir = typeof ch.dir === "string" && ch.dir ? ch.dir : id;
  const base = baseUrl.replace(/\/+$/, "");

  const anims: Partial<Record<SpriteAnimName, SpriteAnim>> = {};
  for (const name of SPRITE_ANIMS) {
    const a = parseAnim(ch.animations[name], base, dir);
    if (a) anims[name] = a;
  }
  if (!anims.idle) return null;
  // limit_atk is only a stand-in for magic_atk: its frames are huge (up to
  // ~1800 px), so a character drawn from them shrinks to a dot. Not fetched
  // when magic_atk is there.
  if (anims.magic_atk) delete anims.limit_atk;
  return {
    id,
    name: typeof ch.name === "string" ? ch.name : id,
    displayHeight: posNum(ch.displayHeight) ?? 120,
    anims: anims as SpriteSet["anims"],
  };
}

/**
 * The leader's sprite set from `/api/party` and `party.json`, without images.
 * Null when anything is missing, including an idle animation. The curated
 * party.json only holds the characters it was built for, so a leader missing
 * from it is not an error here: `loadSprites` falls back to the unit's own
 * manifest.json, which every sprite directory carries.
 */
export function parseSpriteSet(partyApi: unknown, partyJson: unknown, baseUrl = DEFAULT_BASE_URL): SpriteSet | null {
  const charId = leaderCharId(partyApi);
  if (!charId) return null;
  if (!isObj(partyJson) || !Array.isArray(partyJson.characters)) return null;
  const ch = partyJson.characters.find((c): c is Record<string, unknown> => isObj(c) && c.id === charId);
  return spriteFromChar(ch, charId, baseUrl);
}

// `atk` and `win_before` carry a unit across the battle screen, so poses that
// stay where they are come first; the dash is only the last resort.
const WORK: readonly SpriteAnimName[] = ["magic_standby", "magic_atk", "standby", "atk"];
/** Blocked looks unlike working: weapon raised, waiting. */
const BLOCKED: readonly SpriteAnimName[] = ["standby", "magic_standby", "limit_atk", "atk"];

/** For each state, the animations it plays, in order of preference. */
const STATE_ANIMS: Record<string, readonly SpriteAnimName[]> = {
  idle: ["idle"],
  dizzy: ["dying", "dead", "idle"],
  working: WORK,
  thinking: WORK,
  searching: WORK,
  waiting: WORK,
  ratelimit: WORK,
  approval: BLOCKED,
  question: BLOCKED,
  finished: ["win"],
  done: ["win"],
  celebrate: ["win"],
  error: ["dying", "dead"],
  sleeping: ["dead"],
  asleep: ["dead"],
};

/** The sheet each of the original's reactions plays, over the state's own. */
export const MOOD_ANIMS: Record<string, readonly SpriteAnimName[]> = {
  greet: ["win"],
  happy: ["win"],
  proud: ["win"],
  love: ["win"],
  wink: ["win"],
  surprised: ["jump", "magic_standby"],
  annoyed: ["standby", "jump"],
  yawn: ["standby", "idle"],
};

/**
 * Which animation a state plays: the first of its preferences the character
 * has (working: atk, else magic_atk; blocked: magic_atk, else limit_atk, else
 * atk), else idle. Without `anims` the first preference is returned.
 */
export function animForState(state: BotStateName | string, anims?: Partial<SpriteSet["anims"]>): SpriteAnimName {
  const prefs = STATE_ANIMS[state] ?? ["idle"];
  if (!anims) return prefs[0];
  return prefs.find((name) => anims[name]) ?? "idle";
}

/** The state's animation has more than one frame: the island must keep drawing. */
export function spriteAnimates(sprites: SpriteSet, state: BotStateName | string): boolean {
  const anim = sprites.anims[animForState(state, sprites.anims)] ?? sprites.anims.idle;
  return anim.count > 1 && anim.fps > 0;
}

/** The frame shown `tMs` into the animation, looping. */
export function frameIndex(anim: Pick<SpriteAnim, "count" | "fps" | "delays">, tMs: number): number {
  const count = Math.max(1, Math.floor(anim.count));
  if (anim.delays && count > 1 && tMs > 0) {
    let ticks = (tMs * 0.06) % anim.delays.reduce((a, b) => a + b, 0);
    for (let i = 0; i < count; i++) {
      ticks -= anim.delays[i];
      if (ticks < 0) return i;
    }
  }
  if (count === 1 || !(anim.fps > 0) || !(tMs > 0)) return 0;
  return Math.floor(tMs / (1000 / anim.fps)) % count;
}

/**
 * Where a frame goes in a `W`×`H` box: the idle frame is `H * 0.9` tall and the
 * other animations keep its scale (so the character keeps its size), shrunk
 * only when the frame would not fit. Centred, bottom-aligned.
 */
export function spriteRect(set: SpriteSet, anim: SpriteAnim, W: number, H: number) {
  const idle = set.anims.idle;
  if (anim.anchor && idle.anchor) {
    // One scale for every sheet, with the feet where the idle frame has them,
    // so a wide effect spills past the box instead of shrinking the character.
    const k = Math.min((H * 0.9) / idle.frameH, W / idle.frameW);
    const left = (W - idle.frameW * k) / 2;
    const top = H - idle.frameH * k;
    return {
      x: left + (idle.anchor[0] - anim.anchor[0]) * k,
      y: top + (idle.anchor[1] - anim.anchor[1]) * k,
      w: anim.frameW * k,
      h: anim.frameH * k,
    };
  }
  const s = Math.min((H * 0.9) / set.anims.idle.frameH, H / anim.frameH, W / anim.frameW);
  const w = anim.frameW * s;
  const h = anim.frameH * s;
  return { x: (W - w) / 2, y: H - h, w, h };
}

// ── Canvas ────────────────────────────────────────────────────────────────────

/** Draws the frame for `state` at `tMs`. Clears nothing: the caller owns the canvas. */
export function drawSprite(
  ctx: CanvasRenderingContext2D, W: number, H: number,
  sprites: SpriteSet, state: BotStateName | string, tMs: number, mood?: string | null,
) {
  const reaction = mood ? MOOD_ANIMS[mood]?.find((name) => sprites.anims[name]) : undefined;
  const anim = sprites.anims[reaction ?? animForState(state, sprites.anims)] ?? sprites.anims.idle;
  if (!anim.image) return;
  const i = frameIndex(anim, tMs);
  const r = spriteRect(sprites, anim, W, H);
  const smooth = ctx.imageSmoothingEnabled;
  ctx.imageSmoothingEnabled = false;
  const sx = (i % anim.cols) * anim.frameW;
  const sy = Math.floor(i / anim.cols) * anim.frameH;
  ctx.drawImage(anim.image, sx, sy, anim.frameW, anim.frameH, r.x, r.y, r.w, r.h);
  ctx.imageSmoothingEnabled = smooth;
}

// ── Loading ───────────────────────────────────────────────────────────────────

function loadImage(url: string, signal: AbortSignal): Promise<CanvasImageSource | null> {
  if (typeof Image === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    const img = new Image();
    const done = (ok: boolean) => {
      signal.removeEventListener("abort", abort);
      resolve(ok ? img : null);
    };
    const abort = () => { img.src = ""; done(false); };
    img.onload = () => done(true);
    img.onerror = () => done(false);
    signal.addEventListener("abort", abort);
    img.src = url;
  });
}

async function getJson(url: string, signal: AbortSignal): Promise<unknown> {
  const r = await fetch(url, { signal, cache: "no-store" });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return r.json();
}

async function getJsonOrNull(url: string, signal: AbortSignal): Promise<unknown | null> {
  try {
    return await getJson(url, signal);
  } catch {
    return null;
  }
}

/** One unit's sprites from its own directory, images preloaded, or null. */
export async function loadSprite(dir: string, baseUrl = DEFAULT_BASE_URL): Promise<SpriteSet | null> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), TIMEOUT_MS * 3);
  try {
    const base = baseUrl.replace(/\/+$/, "");
    const unit = await getJson(`${base}/static/companion/${encodeURIComponent(dir)}/manifest.json`, ctrl.signal)
      .catch(async () => {
        const curated = (await getJson(`${base}/static/companion/party.json`, ctrl.signal)) as { characters?: { id?: string; dir?: string }[] };
        return curated.characters?.find((c) => (c.dir || c.id) === dir);
      });
    const set = spriteFromChar(unit, dir, base);
    return set && (await withImages(set, ctrl.signal));
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

/** The set with its sheets loaded; null without a loadable idle sheet. */
async function withImages(set: SpriteSet, signal: AbortSignal): Promise<SpriteSet | null> {
  if (typeof Image === "undefined") return set;
  const names = Object.keys(set.anims) as SpriteAnimName[];
  const images = await Promise.all(names.map((n) => loadImage(set.anims[n]!.url, signal)));
  if (signal.aborted) return null;
  names.forEach((n, k) => {
    if (images[k]) set.anims[n]!.image = images[k];
    else if (n !== "idle") delete set.anims[n];
  });
  return set.anims.idle.image ? set : null;
}

/**
 * The party leader's sprites, images preloaded, or null on any failure (server
 * down, timeout, bad data, idle sheet that will not load). Never throws.
 * Outside a browser (Node) the geometry comes back with `image: null`.
 */
export async function loadSprites(baseUrl = DEFAULT_BASE_URL): Promise<SpriteSet | null> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), TIMEOUT_MS);
  try {
    const base = baseUrl.replace(/\/+$/, "");
    // /api/party is the one thing that must answer; the curated manifest may be
    // missing or may not list the leader, and the fallback below covers both.
    const [api, json] = await Promise.all([
      getJson(`${base}/api/party`, ctrl.signal),
      getJsonOrNull(`${base}/static/companion/party.json`, ctrl.signal),
    ]);
    let set = parseSpriteSet(api, json, base);
    if (!set) {
      // The curated manifest only lists the characters it was built from. A
      // live party is usually not in it, so the leader's own manifest — which
      // every sprite directory carries beside its sheets — is the fallback.
      const dir = leaderCharId(api);
      if (dir) {
        const unit = await getJsonOrNull(
          `${base}/static/companion/${encodeURIComponent(dir)}/manifest.json`, ctrl.signal);
        set = spriteFromChar(unit, dir, base);
      }
    }
    if (!set) return null;
    return await withImages(set, ctrl.signal);
  } catch (err) {
    lastSpriteError = err instanceof Error ? `${err.name}: ${err.message}` : String(err);
    return null;
  } finally {
    clearTimeout(timer);
  }
}

/** The companion's sprites: the Moogle, else the party leader, else null (and
 *  Mochi is drawn, as when Mission Control is away). */
export async function loadCompanion(baseUrl = DEFAULT_BASE_URL): Promise<SpriteSet | null> {
  const dir = companionDir();
  const picked = dir === "leader" ? null : await loadSprite(dir, baseUrl);
  return picked ?? loadSprites(baseUrl);
}
