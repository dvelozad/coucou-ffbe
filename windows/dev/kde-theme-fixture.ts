// The desktop theme as the Rust bridge reads it on this machine, frozen into a
// fixture so the browser previews (dev/*.html?kde=1) can show the look without
// a Tauri backend. The values are the ones `src-tauri/src/kde.rs` printed for
// MacTahoeDark / WhiteSurDark on nrodia, 2026-11-27. Update them if the desktop
// theme changes; this file is never loaded by the app itself.

import { applyTokens, type KdeTheme } from "../src/theme/kde.ts";

export const MACTAHOE_DARK: KdeTheme = {
  scheme: "MacTahoeDark",
  window: "#242424", window_alt: "#2e2e2e",
  view: "#242424", view_alt: "#303030",
  button: "#242424", button_alt: "#2e2e2e",
  header: "#333333", header_alt: "#424242",
  tooltip: "#333333", tooltip_alt: "#4d4d4d",
  text: "#dedede", text_inactive: "#888888",
  link: "#315bef", negative: "#da4453", neutral: "#f67400", positive: "#27ae60",
  selection_bg: "#315bef", selection_fg: "#ffffff",
  focus: "#315bef", accent: "#686b6f",
  font_family: "SF Pro Text", font_px: 13.3, font_small_px: 10.7,
  fixed_family: "JetBrains Mono",
  kvantum_theme: "WhiteSurDark",
  translucent: true, blur: true, kwin_blur: true,
  scroll_width: 12, check_size: 16, slider_width: 6,
};

/** Applies the fixture to the document, as the app does at boot. */
export function usePreviewTheme(): number {
  return applyTokens(MACTAHOE_DARK);
}
