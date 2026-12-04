// Colour schemes for the conversation, as a terminal has them. "system" is not
// here: it is built from the desktop's own colours (see look()).
.pragma library

var NAMES = [
    ["system", "Follow the desktop"],
    ["crystal", "Crystal (Final Fantasy menu blue)"],
    ["breeze", "Breeze Dark"],
    ["solarized-dark", "Solarized Dark"],
    ["solarized-light", "Solarized Light"],
    ["gruvbox", "Gruvbox Dark"],
    ["nord", "Nord"],
    ["dracula", "Dracula"],
    ["paper", "Paper (light)"]
];

//            bg         text       dim        user       link       heading    codeBg     codeText   ok         bad        warn       kw         str        com        num
var SCHEMES = {
    "crystal":         ["#0a1440", "#eef2fb", "#a9b7d6", "#f5c542", "#8fc7ff", "#ffe9a3", "#06102e", "#dfe7fb", "#7dffb0", "#ff8b8b", "#f5c542", "#8fc7ff", "#ffd27a", "#7584a6", "#c9a0ff"],
    "breeze":          ["#232629", "#fcfcfc", "#a1a9b1", "#f67400", "#3daee9", "#fcfcfc", "#1b1e20", "#eff0f1", "#27ae60", "#da4453", "#f67400", "#3daee9", "#f6c177", "#7f8c8d", "#9b59b6"],
    "solarized-dark":  ["#002b36", "#93a1a1", "#657b83", "#b58900", "#268bd2", "#eee8d5", "#073642", "#93a1a1", "#859900", "#dc322f", "#cb4b16", "#268bd2", "#2aa198", "#586e75", "#d33682"],
    "solarized-light": ["#fdf6e3", "#586e75", "#93a1a1", "#b58900", "#268bd2", "#073642", "#eee8d5", "#586e75", "#859900", "#dc322f", "#cb4b16", "#268bd2", "#2aa198", "#93a1a1", "#d33682"],
    "gruvbox":         ["#282828", "#ebdbb2", "#a89984", "#fabd2f", "#83a598", "#fbf1c7", "#1d2021", "#ebdbb2", "#b8bb26", "#fb4934", "#fe8019", "#fb4934", "#b8bb26", "#928374", "#d3869b"],
    "nord":            ["#2e3440", "#d8dee9", "#8f9bb3", "#ebcb8b", "#88c0d0", "#eceff4", "#272c36", "#d8dee9", "#a3be8c", "#bf616a", "#d08770", "#81a1c1", "#a3be8c", "#616e88", "#b48ead"],
    "dracula":         ["#282a36", "#f8f8f2", "#9aa0c0", "#f1fa8c", "#8be9fd", "#f8f8f2", "#1e1f29", "#f8f8f2", "#50fa7b", "#ff5555", "#ffb86c", "#ff79c6", "#f1fa8c", "#6272a4", "#bd93f9"],
    "paper":           ["#fbfbf8", "#24292f", "#6e7781", "#9a6700", "#0969da", "#101418", "#eef0f2", "#24292f", "#1a7f37", "#cf222e", "#9a6700", "#cf222e", "#0a3069", "#6e7781", "#8250df"]
};
var KEYS = ["bg", "text", "dim", "user", "link", "heading", "codeBg", "codeText", "ok", "bad", "warn", "kw", "str", "com", "num"];

/** The scheme's colours by name, or null for "system" and unknown names. */
function scheme(name) {
    var row = SCHEMES[String(name)];
    if (!row) return null;
    var out = {};
    KEYS.forEach(function (key, i) { out[key] = row[i]; });
    return out;
}

/**
 * Everything the conversation needs to draw: colours, fonts, sizes.
 *   system: the desktop's colours, same keys as a scheme (bg may be "")
 *   opts: { palette, font, mono, size, line, fallbackFont, fallbackMono, fallbackSize }
 */
function look(system, opts) {
    var c = scheme(opts.palette) || system;
    var size = Number(opts.size) > 0 ? Number(opts.size) : Number(opts.fallbackSize);
    var out = {};
    KEYS.forEach(function (key) { out[key] = c[key]; });
    out.framed = scheme(opts.palette) !== null;
    out.quote = c.dim;
    out.rule = c.dim;
    out.font = opts.font ? String(opts.font) : String(opts.fallbackFont);
    out.mono = opts.mono ? String(opts.mono) : String(opts.fallbackMono);
    out.size = Math.round(size);
    out.monoSize = Math.round(size * 0.9);
    out.line = Math.max(100, Math.min(200, Number(opts.line) || 130));
    return out;
}
