// The desktop's own theme, worn by the island.
//
// The Rust side (`src-tauri/src/kde.rs`) reads KDE's colour scheme, its fonts
// and the Qt style's metrics; this module turns that into the CSS custom
// properties `style.css` already uses (`--ink`, `--card`, `--red`, …), so most
// of the app re-themes without a single component change.
//
// It is off by default: the built-in palette stays until the direction is
// approved. Turn it on in a running app with
//   localStorage.setItem("coucou.kde-theme", "1")
// and off again with "0" — then reload the island.

import { onEvent } from "../core/bridge";
import { Bridge } from "../core/bridge";

export interface KdeTheme {
  scheme: string;
  window: string; window_alt: string;
  view: string; view_alt: string;
  button: string; button_alt: string;
  header: string; header_alt: string;
  tooltip: string; tooltip_alt: string;
  text: string; text_inactive: string;
  link: string; negative: string; neutral: string; positive: string;
  selection_bg: string; selection_fg: string;
  focus: string; accent: string;
  font_family: string; font_px: number; font_small_px: number;
  fixed_family: string;
  kvantum_theme: string;
  translucent: boolean; blur: boolean; kwin_blur: boolean;
  scroll_width: number; check_size: number; slider_width: number;
}

const ENABLED_KEY = "coucou.kde-theme";

/**
 * Whether the island wears the desktop theme.
 *
 * On wherever KDE is: the whole point is that the app belongs to this desktop,
 * so requiring a flag would leave it foreign by default. `"0"` turns it off for
 * anyone who wants the old palette back; any other machine (no KDE files) has
 * nothing to apply and keeps its built-in colours.
 */
export function kdeThemeEnabled(): boolean {
  try {
    return localStorage.getItem(ENABLED_KEY) !== "0";
  } catch {
    return true;
  }
}

export function setKdeThemeEnabled(on: boolean) {
  try {
    localStorage.setItem(ENABLED_KEY, on ? "1" : "0");
  } catch {
    /* a blocked localStorage is not a failure of the app */
  }
}

// ── Colour helpers ────────────────────────────────────────────────────────────

/** "#rrggbb" → [r, g, b], or null when the string is not one. */
export function rgb(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** `a` mixed over `b` by `t` (0 = all b, 1 = all a), as "#rrggbb". */
export function mix(a: string, b: string, t: number): string {
  const x = rgb(a);
  const y = rgb(b);
  if (!x || !y) return a;
  const k = Math.max(0, Math.min(1, t));
  const c = x.map((v, i) => Math.round(v * k + y[i] * (1 - k)));
  return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

/** "#rrggbb" at `alpha`, as a CSS rgba() — for hairlines and hovers. */
export function alpha(hex: string, a: number): string {
  const c = rgb(hex);
  if (!c) return hex;
  return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;
}

// ── Tokens ────────────────────────────────────────────────────────────────────

/**
 * The CSS properties to set, as `style.css` names them. Anything the theme
 * does not provide is left out, so its own value stands.
 */
export function tokens(t: KdeTheme, fallbackFont: string): Record<string, string> {
  const out: Record<string, string> = {};
  const set = (name: string, value: string) => {
    if (value) out[name] = value;
  };

  // Surfaces. The window colour is what every KDE window is; the view colour
  // is what a list or a form sits on. Cards sit on the view.
  //
  // The island is a translucent panel by decision (2026-11-27): the window
  // colour at 82 % over a KWin blur, which is what a Qt popup looks like here.
  // Without compositor blur it stays opaque, so the panel never reads as a
  // washed-out sheet with nothing behind it.
  const surface = t.window || t.view;
  const raised = t.view || t.view_alt || t.window_alt;
  const blurry = t.translucent && t.kwin_blur && surface;
  // Near-opaque: without compositor blur, 0.82 shows the desktop as sharp
  // text behind the panel. 0.96 reads as frosted glass instead.
  set("--kde-surface", blurry ? alpha(surface, 0.96) : surface);
  set("--kde-surface-solid", surface);
  set("--kde-surface-raised", blurry && raised ? alpha(raised, 0.94) : raised);
  set("--kde-surface-sunken", surface ? mix(surface, "#000000", 0.35) : "");
  set("--kde-surface-overlay", t.tooltip || t.header || raised);

  // Text. The dimmed steps are blends towards the surface, which is what a Qt
  // palette does when it greys text out.
  set("--kde-text", t.text);
  const text = t.text || "";
  if (surface && text) {
    set("--kde-text-inactive", t.text_inactive || mix(text, surface, 0.62));
    set("--kde-text-dim", mix(text, surface, 0.72));
    set("--kde-text-dim-2", mix(text, surface, 0.58));
    set("--kde-text-dim-3", mix(text, surface, 0.44));
    set("--kde-hairline", alpha(text, 0.07));
    set("--kde-hover", alpha(text, 0.08));
    set("--kde-pressed", alpha(text, 0.13));
  }

  // Semantic colours.
  set("--kde-red", t.negative);
  set("--kde-green", t.positive);
  set("--kde-amber", t.neutral);
  set("--kde-link", t.link);
  // The user picked the selection blue over the scheme's grey accent for
  // active pills, focus rings and highlights, which is what the rest of KDE
  // paints (2026-11-27).
  set("--kde-accent", t.selection_bg || t.accent);
  set("--kde-accent-grey", t.accent);
  set("--kde-selection-bg", t.selection_bg);
  set("--kde-selection-fg", t.selection_fg);
  set("--kde-focus", t.focus || t.selection_bg);

  // Corners: 10 px for panels and cards, 6 px for controls (the user's choice,
  // matching titlebars and Kvantum's buttons).
  out["--kde-radius-lg"] = "10px";
  out["--kde-radius-md"] = "6px";
  out["--kde-radius-sm"] = "4px";

  // Type.
  if (t.font_family) {
    set("--kde-font", `"${t.font_family}", ${fallbackFont}`);
    set("--kde-font-family", `"${t.font_family}"`);
  }
  if (t.font_px > 0) set("--kde-font-size", `${t.font_px}px`);
  if (t.font_small_px > 0) set("--kde-font-size-sm", `${t.font_small_px}px`);
  if (t.fixed_family) set("--kde-mono", `"${t.fixed_family}", ui-monospace, monospace`);

  // Metrics.
  if (t.scroll_width > 0) set("--kde-scrollbar", `${t.scroll_width}px`);
  if (t.check_size > 0) set("--kde-check", `${t.check_size}px`);
  if (t.slider_width > 0) set("--kde-slider", `${t.slider_width}px`);

  // Whether the compositor can blur behind a translucent window.
  out["--kde-translucent"] = t.translucent && t.kwin_blur ? "1" : "0";
  return out;
}

/** Puts the tokens on the document root; returns how many were set. */
export function applyTokens(t: KdeTheme | null, root: HTMLElement = document.documentElement): number {
  if (!t) return 0;
  const css = tokens(t, "system-ui, sans-serif");
  for (const [k, v] of Object.entries(css)) root.style.setProperty(k, v);
  root.dataset.kdeTheme = t.scheme || "kde";
  return Object.keys(css).length;
}

/**
 * Reads the theme once and keeps it current: the Rust side emits `kde-theme`
 * when one of KDE's files changes, so switching the colour scheme repaints a
 * running island. No-op when the desktop is not KDE or the feature is off.
 */
export async function initKdeTheme(): Promise<void> {
  if (!kdeThemeEnabled()) return;
  const apply = (t: KdeTheme | null) => {
    applyTokens(t);
  };
  void onEvent<KdeTheme | null>("kde-theme", apply);
  const first = await Bridge.kdeTheme();
  apply(first);
}
