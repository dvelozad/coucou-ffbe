// The KDE theme bridge's web side (src/theme/kde.ts): colour maths, the CSS
// tokens a theme produces, and that applying them leaves a theme-less machine
// untouched. No DOM beyond a stub root element.

import { test } from "node:test";
import assert from "node:assert/strict";
import { alpha, applyTokens, mix, rgb, tokens } from "../src/theme/kde.ts";

const THEME = {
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

test("hex colours parse and refuse anything else", () => {
  assert.deepEqual(rgb("#242424"), [36, 36, 36]);
  assert.deepEqual(rgb("#FFFFFF"), [255, 255, 255]);
  assert.equal(rgb("#fff"), null);
  assert.equal(rgb("242424"), null);
  assert.equal(rgb(""), null);
});

test("mix goes from one colour to the other and clamps", () => {
  assert.equal(mix("#000000", "#ffffff", 1), "#000000");
  assert.equal(mix("#000000", "#ffffff", 0), "#ffffff");
  assert.equal(mix("#000000", "#ffffff", 0.5), "#808080");
  assert.equal(mix("#000000", "#ffffff", 2), "#000000", "t is clamped");
  assert.equal(mix("#123456", "not a colour", 0.5), "#123456", "a bad colour is passed through");
});

test("alpha turns a hex into rgba", () => {
  assert.equal(alpha("#dedede", 0.07), "rgba(222, 222, 222, 0.07)");
  assert.equal(alpha("nope", 0.5), "nope");
});

test("a theme yields the tokens the stylesheet expects", () => {
  const t = tokens(THEME, "system-ui");
  // Kvantum + KWin both support blur here, so the island is a translucent
  // panel over it rather than an opaque window.
  assert.equal(t["--kde-surface"], "rgba(36, 36, 36, 0.96)");
  assert.equal(t["--kde-surface-solid"], "#242424");
  assert.equal(t["--kde-surface-raised"], "rgba(36, 36, 36, 0.94)");
  assert.equal(t["--kde-text"], "#dedede");
  assert.equal(t["--kde-red"], "#da4453");
  assert.equal(t["--kde-green"], "#27ae60");
  assert.equal(t["--kde-amber"], "#f67400");
  // The selection blue, not the scheme's grey accent (user's choice).
  assert.equal(t["--kde-accent"], "#315bef");
  assert.equal(t["--kde-accent-grey"], "#686b6f");
  assert.equal(t["--kde-radius-lg"], "10px");
  assert.equal(t["--kde-radius-md"], "6px");
  assert.equal(t["--kde-selection-bg"], "#315bef");
  assert.equal(t["--kde-selection-fg"], "#ffffff");
  assert.equal(t["--kde-focus"], "#315bef");
  assert.equal(t["--kde-font"], '"SF Pro Text", system-ui');
  assert.equal(t["--kde-font-size"], "13.3px");
  assert.equal(t["--kde-font-size-sm"], "10.7px");
  assert.equal(t["--kde-mono"], '"JetBrains Mono", ui-monospace, monospace');
  assert.equal(t["--kde-scrollbar"], "12px");
  assert.equal(t["--kde-check"], "16px");
  assert.equal(t["--kde-translucent"], "1");
  assert.match(t["--kde-hairline"], /^rgba\(222, 222, 222, 0\.07\)$/);
});

test("dimmed text steps blend towards the surface, and stop at the text", () => {
  const t = tokens(THEME, "system-ui");
  // Both ends are on the text→surface line, in that order.
  const rank = ["--kde-text-dim", "--kde-text-dim-2", "--kde-text-dim-3"];
  const lum = (hex) => rgb(hex).reduce((a, b) => a + b, 0);
  const values = rank.map((k) => lum(t[k]));
  assert.ok(values[0] > values[1], "dim is lighter than dim-2");
  assert.ok(values[1] > values[2], "dim-2 is lighter than dim-3");
  assert.ok(values[2] > lum("#242424"), "the darkest step still reads on the surface");
});

test("translucency needs both Kvantum and KWin to agree", () => {
  assert.equal(tokens({ ...THEME, kwin_blur: false }, "x")["--kde-translucent"], "0");
  assert.equal(tokens({ ...THEME, translucent: false }, "x")["--kde-translucent"], "0");
  assert.equal(tokens({ ...THEME, kwin_blur: true, translucent: true }, "x")["--kde-translucent"], "1");
});

test("without compositor blur the surfaces stay opaque", () => {
  const noBlur = tokens({ ...THEME, kwin_blur: false }, "x");
  assert.equal(noBlur["--kde-surface"], "#242424", "no washed-out sheet without blur");
  assert.equal(noBlur["--kde-surface-raised"], "#242424");
});

test("a theme missing colours leaves those tokens unset instead of inventing them", () => {
  const bare = { ...THEME, window: "", view: "", text: "", font_family: "" };
  const t = tokens(bare, "system-ui");
  assert.equal(t["--kde-surface"], undefined);
  assert.equal(t["--kde-text"], undefined);
  assert.equal(t["--kde-font"], undefined);
  assert.equal(t["--kde-font-size"], "13.3px", "the size still comes through");
});

test("applying a theme writes the custom properties and marks the root", () => {
  const set = new Map();
  const root = {
    style: { setProperty: (k, v) => set.set(k, v) },
    dataset: {},
  };
  const n = applyTokens(THEME, root);
  assert.ok(n > 10, `set ${n} properties`);
  assert.equal(set.get("--kde-surface"), "rgba(36, 36, 36, 0.96)");
  assert.equal(set.get("--kde-surface-solid"), "#242424");
  assert.equal(root.dataset.kdeTheme, "MacTahoeDark");
});

test("no theme means no writes at all", () => {
  const set = new Map();
  const root = { style: { setProperty: (k, v) => set.set(k, v) }, dataset: {} };
  assert.equal(applyTokens(null, root), 0);
  assert.equal(set.size, 0);
  assert.equal(root.dataset.kdeTheme, undefined);
});
