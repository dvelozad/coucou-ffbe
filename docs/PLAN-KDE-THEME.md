# Making Coucou look like it belongs to this KDE desktop

Status: 2026-11-27. K0, K1 and K3 are implemented and verified on nrodia.
Every window Coucou opens asks for the theme and is translucent over the KWin
blur (`coucou-blur`); K2 (card-by-card polish), K4 (fonts/scrollbars) and K5
(screenshot pass) remain.

Implemented and seen on screen:

- **Four entry points ask for the theme** — island (`src/main.ts`), hub
  (`src/settings/main.ts`), desktop Mochi (`src/desktop/main.ts`) and the pill
  (`src/pill/main.ts`). Before this only the island did, which is why the hub
  stayed black however the tokens were set.
- **The hub window is `transparent(true)` and its body paints the theme surface
  at 88 %** (raised panels 94 %). Verified on the real desktop: the article
  behind the window reads through it, blurred by KWin.
- **The pill bubble** (`src/pill/pill.css`) uses the same surface instead of
  `rgba(0,0,0,.94)`.
- **The dev origin is allowed**: `tauri dev` serves the webview from
  `localhost:1420`, which was missing from the dashboard's CORS list, so the
  sprite never loaded in development and the island fell back to Mochi. Added to
  `~/dashboard/app.py`; `coucou.log` now records a sprite failure instead of
  hiding it.

The complaint: the island, its cards and the hub are dark grey-on-black with
their own palette. On this desktop that reads as a foreign app sitting on top of
a themed session. The goal is not "a nicer dark theme" — it is the opposite: the
app should stop having a palette of its own and wear the desktop's.

## What the desktop actually is

Measured with `kreadconfig6` and by reading the files it points at. Not guesses.

| Setting | Value |
|---|---|
| Color scheme | `MacTahoeDark` (`~/.local/share/color-schemes/MacTahoeDark.colors`) |
| Accent (`kdeglobals` `AccentColor`) | `104,107,111` → `#686b6f` |
| Widget style | `kvantum-dark`, Kvantum theme **`WhiteSurDark`** |
| UI font | `SF Pro Text,10,-1,5,400,…` — 10 pt ≈ **13.33 px** at 96 dpi |
| Smallest readable | `SF Pro Text,8` — 8 pt ≈ **10.67 px** |
| Scale | 1 |
| KWin blur | enabled |

Palette, as the scheme defines it (`R,G,B` → hex):

| Role | Window | View | Button | Selection | Tooltip |
|---|---|---|---|---|---|
| background | `#242424` | `#242424` | `#242424` | `#315bef` | `#333333` |
| alternate | `#2e2e2e` | `#303030` | `#2e2e2e` | `#4f7fef` | `#4d4d4d` |
| text | `#dedede` | `#dedede` | `#dedede` | `#ffffff` | `#dedede` |
| inactive text | `#888888` | `#888888` | `#888888` | `#829cef` | `#bdc3c7` |
| link | `#315bef` | `#315bef` | `#315bef` | `#fdbc4b` | `#315bef` |
| negative | `#da4453` | `#da4453` | `#da4453` | `#da4453` | `#da4453` |
| neutral | `#f67400` | `#f67400` | `#f67400` | `#f67400` | `#f67400` |
| positive | `#27ae60` | `#27ae60` | `#27ae60` | `#27ae60` | `#27ae60` |
| decoration focus/hover | `#315bef` | `#315bef` | `#315bef` | `#ffffff` | `#315bef` |

Complementary/Header surfaces are `#333333` and `#424242`. Disabled text is
`#383838` with a 0.65 contrast effect.

Kvantum `WhiteSurDark` metrics (`~/.config/Kvantum/WhiteSur/WhiteSurDark.kvconfig`):
`translucent_windows=true`, `blurring=true`, `scroll_width=12`, `check_size=16`,
`slider_width=6`, `menu_shadow_depth=4`, `tooltip_shadow_depth=6`,
`progressbar_thickness=6`. The desktop screenshot confirms what that looks like:
macOS-style traffic lights, blurred translucent titlebars, rounded top corners,
a floating dock.

## What Coucou has now

`windows/src/style.css` opens with a hardcoded palette copied from the Swift
views ("Every colour below is copied from the Swift views"):

```
--ink #f5f6f8   --dim #9398a1   --card #141518   --card-flat #0e0f11
--tab-on #1d1f23  --red #f4505e  --green #22c55e  --amber #f5a524  --indigo #6366f1
```

and `style.css:77` paints the island `#000`. That is the black panel the user
means. 6030 CSS lines across `style.css` (4043), `hub.css` (1176), `pill.css`
(378) and `settings.css` (433), with hundreds of literals: `#c5c8cd` ×30,
`#000` ×27, `#e8e9ec` ×19, `#8e939c` ×18, plus a dozen `rgba(255,255,255,0.0x)`
hairlines.

The palette is not wrong so much as *own-brand*: `#141518` sits far below the
desktop's `#242424`, so every card is a black hole punched in a Tahoe window.

## The design

Three layers, in this order. Each is useful alone, which is what makes it safe
to land in phases.

### 1. A theme bridge, in Rust (`src-tauri/src/kde.rs`)

Read the desktop's own configuration and hand it to the web view as data.

- Read `$XDG_CONFIG_HOME/kdeglobals` → `ColorScheme`, `AccentColor`, `font`,
  `fixed`, `smallestReadableFont`, `widgetStyle`.
- Read the scheme file it names, from `~/.local/share/color-schemes/` then
  `/usr/share/color-schemes/` → the `[Colors:Window]`, `[Colors:View]`,
  `[Colors:Button]`, `[Colors:Selection]`, `[Colors:Tooltip]`,
  `[Colors:Complementary]` blocks.
- Read `~/.config/Kvantum/kvantum.kvconfig` → the theme name, then that theme's
  `*.kvconfig` → `translucent_windows`, `blurring`, `scroll_width`,
  `check_size`, `slider_width`, `menu_shadow_depth`, `tooltip_shadow_depth`.
- Read `~/.config/kwinrc` → `Plugins/blurEnabled`.

Parsing is a plain INI reader (`^key=value`, `[section]`), no new crate. Colors
are `R,G,B` or `R,G,B,A`; fonts are `Family,pointsize,-1,…`; points become px at
`96/72`.

Exposed two ways:
- `#[tauri::command] fn kde_theme() -> KdeTheme` for the first paint.
- a `kde-theme` event whenever one of those files' mtime changes (a 2 s stat
  loop), so switching the colour scheme or Kvantum theme repaints a running app
  instead of needing a restart.

Off KDE, off Linux, or on any read failure the command returns `None` and the
web view keeps today's palette. **The Windows build is unchanged by design.**

### 2. A token layer (`src/theme/tokens.ts` + the `:root` block)

The bridge's output becomes CSS custom properties on `:root`. Every existing
name keeps working during the migration; the KDE values override them, and the
old values stay as fallbacks:

```
--surface          window background, with the Kvantum alpha
--surface-raised   view/alternate  (cards, popovers)
--surface-sunken   below the window colour (inputs, wells)
--ink / --ink-2    ForegroundNormal
--dim … --dim-5    ForegroundInactive at 100/85/70/55/40 %
--hairline         ForegroundNormal at 6 %
--accent           AccentColor   (#686b6f here)
--select-bg/fg     [Colors:Selection]
--red / --green / --amber   ForegroundNegative / Positive / Neutral
--font / --font-size / --mono
--radius-{sm,md,lg}  4 / 6 / 8 px  (WhiteSur geometry)
--scroll-width, --check-size, --control-h   from Kvantum
```

The semantic names already in `style.css` (`--red`, `--green`, `--amber`,
`--ink`, `--dim*`, `--card*`, `--hairline`) are the migration seam: fill them
from KDE and most of the app re-themes without touching 4000 lines.

### 3. Component restyle

- Delete `background: #000` at `style.css:77`; the island's own surface becomes
  `--surface` with the theme's alpha.
- Cards move from `#141518`/`#0e0f11` to `--surface-raised` and
  `--surface-sunken`; borders become `--hairline`; focus rings use
  `--decoration-focus` at 2 px, as Qt draws them.
- Buttons: 28 px high, `6px` radius, `8px 12px` padding, hover = text at 8 %,
  pressed = text at 12 %, matching WhiteSur's flat-button look (no gradients).
- Scrollbars: 12 px, rounded, thumb = text at 20 %, matching `scroll_width`.
- Selection: `--select-bg`/`--select-fg` everywhere text can be selected
  (chat, code, diff).
- Headings: `--font-size` +1 pt (Heading) and +2 pt (Title); smallest text
  `--font-size-sm` = 8 pt, never below.

### 4. Translucency and blur

The island window is already `transparent: true`, so alpha works. WebKitGTK has
no reliable `backdrop-filter`, so:

- panels use `--surface` at Kvantum's alpha (WhiteSur ≈ 0.82 for windows,
  ~0.6 for popovers) plus a 1 px `rgba(255,255,255,.06)` top highlight and a
  12 px shadow, which is what the theme does in Qt;
- the real blur comes from KWin: a Force-Blur window rule for Coucou's windows,
  written by the installer script (`kwriteconfig6 … kwinrulesrc`) and documented
  for manual use. Without the rule the panels are still translucent, just not
  blurred — a decent fallback rather than a broken look.

### 5. Live switching

Watch mtimes of `kdeglobals`, the active `.colors`, `kvantum.kvconfig`, the
theme's `.kvconfig`, `kwinrc`; on change, re-emit `kde-theme`. Switching scheme
or theme in System Settings repaints Coucou within ~2 s.

## Phases

| Phase | Work | Visible change |
|---|---|---|
| K0 | `kde.rs` + `kde_theme` command + `tokens.ts` applying vars, old values as fallbacks | none; verify the tokens equal the table above |
| K1 | island + panel surfaces, remove `#000`, hairlines, radii | the black panel is gone |
| K2 | cards, hub, settings, pills on tokens | app matches the desktop |
| K3 | translucency, KWin force-blur rule, shadows, rounded corners | blends into the compositor |
| K4 | fonts, sizes, scrollbars, selection, focus rings | typography matches |
| K5 | verification: screenshots beside Dolphin/System Settings, contrast ≥ 4.5:1 | — |

## Constraints that do not move

- Pill IDs stay stable contract values; no behaviour changes in this work.
- No new strings in the UI: the app ships 14 languages and every new string
  costs 14 translations. The redesign is colours and metrics, not copy.
- No new runtime dependencies unless unavoidable; the INI parser is ~120 lines.
- Never restyle what already ships *except* where this plan says so; the pill
  list stays recognisable.
- The Windows build keeps its palette: everything KDE is behind a
  `cfg(target_os = "linux")` + "theme found" check.
- No telemetry, no network: the bridge reads local files only.

## How it gets verified

- `spectacle -b -n -o shot.png` works from this shell with
  `WAYLAND_DISPLAY=wayland-0`, so screenshots of a running app are cheap.
- Side-by-side with Dolphin and System Settings on the same desktop.
- Contrast checked on the token pairs (text on surface, dim on surface,
  selection fg on selection bg).

## Open questions for the user

1. The accent is a **grey** (`#686b6f`) while the scheme's selection and focus
   rings are **blue** (`#315bef`). Which should Coucou's active pill and focus
   ring use — the accent, or the selection colour like the rest of KDE?
2. Frames (`--card`) currently separate the island from the screen with a dark
   fill. On this desktop, should the island be a translucent blurred panel (a
   floating sheet, like a Qt popup) or an opaque `#242424` window like Dolphin?
3. The dock and titlebars use 10 px rounded corners; should cards follow at 8 px
   or go bolder (12 px) to read as "same family"?

## Native blur (2026-11-27)

The Plasma widget (`linux/plasma/org.coucou.lab`) gets theme and blur from KDE
natively, verified on screen. The `coucou-blur` KWin rule described above was
**removed**: it was never seen to blur the Tauri windows, and `kwinrulesrc` is
back to its original empty state. The Tauri island and hub windows are therefore
translucent and near-opaque (0.96), without compositor blur.
