//! The desktop's own theme, so the island can wear it instead of shipping a
//! palette of its own.
//!
//! Everything is read from KDE's configuration files — never from a running
//! service, never through a shell, never over the network. The values are the
//! same ones Qt hands to every other window on this desktop, which is what
//! makes Coucou look like it belongs: colour scheme, accent, fonts, and the
//! metrics of the Qt style (Kvantum) in use.
//!
//! Off Linux, or when there is no KDE configuration, `current()` returns None
//! and the web view keeps its built-in palette. Nothing here touches Windows.

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::Emitter;

/// One `[section]` map of a KDE INI file.
type Ini = HashMap<String, HashMap<String, String>>;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KdeTheme {
    /// The colour scheme's name, e.g. "MacTahoeDark".
    pub scheme: String,
    /// "R,G,B" KDE colours, converted to "#rrggbb".
    pub window: String,
    pub window_alt: String,
    pub view: String,
    pub view_alt: String,
    pub button: String,
    pub button_alt: String,
    pub header: String,
    pub header_alt: String,
    pub tooltip: String,
    pub tooltip_alt: String,
    pub text: String,
    pub text_inactive: String,
    pub link: String,
    pub negative: String,
    pub neutral: String,
    pub positive: String,
    pub selection_bg: String,
    pub selection_fg: String,
    pub focus: String,
    /// `kdeglobals` `[General] AccentColor` — the user's accent, which is not
    /// always the selection colour.
    pub accent: String,
    /// UI font family and size in CSS pixels (points × 96/72).
    pub font_family: String,
    pub font_px: f32,
    /// `smallestReadableFont`, same conversion.
    pub font_small_px: f32,
    pub fixed_family: String,
    /// The Kvantum theme name, empty when the style is not Kvantum.
    pub kvantum_theme: String,
    /// Kvantum's translucency and blurring switches.
    pub translucent: bool,
    pub blur: bool,
    /// KWin's global blur, from `kwinrc`.
    pub kwin_blur: bool,
    /// Kvantum metrics, in px at scale 1.
    pub scroll_width: u32,
    pub check_size: u32,
    pub slider_width: u32,
}

// ── INI ───────────────────────────────────────────────────────────────────────

/// A KDE INI file as `section → key → value`. Missing file: empty. Comments
/// (`#`, `;`) and lines without `=` are skipped, which is all KDE writes.
fn parse_ini(text: &str) -> Ini {
    let mut out: Ini = HashMap::new();
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.entry(section.clone())
                .or_default()
                .insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    out
}

fn read_ini(path: &Path) -> Ini {
    std::fs::read_to_string(path).map(|s| parse_ini(&s)).unwrap_or_default()
}

fn get<'a>(ini: &'a Ini, section: &str, key: &str) -> Option<&'a str> {
    ini.get(section)?.get(key).map(|s| s.as_str())
}

/// "36,36,36" or "36,36,36,255" → "#242424". Anything else passes through as
/// the empty string so the caller can fall back.
fn colour(value: Option<&str>) -> String {
    let Some(v) = value else { return String::new() };
    let parts: Vec<&str> = v.split(',').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return String::new();
    }
    let mut out = String::from('#');
    for p in parts.iter().take(3) {
        match p.parse::<u16>() {
            Ok(n) if n <= 255 => out.push_str(&format!("{n:02x}")),
            _ => return String::new(),
        }
    }
    out
}

/// KDE font strings look like "SF Pro Text,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1":
/// family first, then the size in points. A family may not contain a comma in
/// practice; everything after the first comma is the point size.
fn font(value: Option<&str>) -> (String, f32) {
    let Some(v) = value else { return (String::new(), 0.0) };
    let (family, rest) = match v.split_once(',') {
        Some(x) => x,
        None => (v, ""),
    };
    let pt = rest
        .split(',')
        .next()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|n| *n > 0.0)
        .unwrap_or(0.0);
    (family.trim().to_string(), pt)
}

/// Points to CSS pixels: KDE lays out at 96 dpi, so 1 pt = 96/72 px.
fn pt_to_px(pt: f32) -> f32 {
    (pt * 96.0 / 72.0 * 10.0).round() / 10.0
}

// ── Reading ───────────────────────────────────────────────────────────────────

fn config_home() -> PathBuf {
    std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .ok()
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home).join(".config")
        })
}

fn data_homes() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(v) = std::env::var("XDG_DATA_HOME") {
        if !v.is_empty() {
            out.push(PathBuf::from(v));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        out.push(PathBuf::from(home).join(".local/share"));
    }
    out.push(PathBuf::from("/usr/share"));
    out
}

/// The scheme file the user picked, wherever it lives.
fn scheme_file(name: &str, data_dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    data_dirs
        .iter()
        .map(|d| d.join("color-schemes").join(format!("{name}.colors")))
        .find(|p| p.is_file())
}

/// The Kvantum theme's own config. Themes live in a directory whose name need
/// not equal the theme's, so every directory is tried.
fn kvantum_config(config: &Path, theme: &str) -> Option<PathBuf> {
    if theme.is_empty() {
        return None;
    }
    let root = config.join("Kvantum");
    let direct = root.join(theme).join(format!("{theme}.kvconfig"));
    if direct.is_file() {
        return Some(direct);
    }
    for entry in std::fs::read_dir(&root).ok()?.flatten() {
        let candidate = entry.path().join(format!("{theme}.kvconfig"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn kvantum_num(ini: &Ini, key: &str, fallback: u32) -> u32 {
    ini.values()
        .find_map(|s| s.get(key))
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(fallback)
}

fn kvantum_flag(ini: &Ini, key: &str) -> bool {
    ini.values()
        .find_map(|s| s.get(key))
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// The desktop's theme as read from `config` and the given data directories.
/// None when there is no KDE configuration at all — the caller then keeps its
/// own palette.
pub fn read_from(config: &Path, data_dirs: &[PathBuf]) -> Option<KdeTheme> {
    let globals = read_ini(&config.join("kdeglobals"));
    if globals.is_empty() {
        return None;
    }
    let scheme = get(&globals, "General", "ColorScheme").unwrap_or("").to_string();
    let scheme_ini = scheme_file(&scheme, data_dirs)
        .map(|p| read_ini(&p))
        .unwrap_or_default();

    // A scheme may omit a block; the window block is the one KDE itself falls
    // back to, so every colour is looked up there last.
    let pick = |section: &str, key: &str| -> String {
        let v = get(&scheme_ini, section, key)
            .or_else(|| get(&scheme_ini, "Colors:Window", key))
            .or_else(|| get(&scheme_ini, "Colors:View", key));
        colour(v)
    };

    let (font_family, font_pt) = font(get(&globals, "General", "font"));
    let (_, small_pt) = font(get(&globals, "General", "smallestReadableFont"));
    let (fixed_family, _) = font(get(&globals, "General", "fixed"));

    let kv_theme = read_ini(&config.join("Kvantum").join("kvantum.kvconfig"));
    let kvantum_theme = get(&kv_theme, "General", "theme").unwrap_or("").to_string();
    let kv = kvantum_config(config, &kvantum_theme)
        .map(|p| read_ini(&p))
        .unwrap_or_default();

    let kwin = read_ini(&config.join("kwinrc"));

    Some(KdeTheme {
        scheme,
        window: pick("Colors:Window", "BackgroundNormal"),
        window_alt: pick("Colors:Window", "BackgroundAlternate"),
        view: pick("Colors:View", "BackgroundNormal"),
        view_alt: pick("Colors:View", "BackgroundAlternate"),
        button: pick("Colors:Button", "BackgroundNormal"),
        button_alt: pick("Colors:Button", "BackgroundAlternate"),
        header: pick("Colors:Header", "BackgroundNormal"),
        header_alt: pick("Colors:Header", "BackgroundAlternate"),
        tooltip: pick("Colors:Tooltip", "BackgroundNormal"),
        tooltip_alt: pick("Colors:Tooltip", "BackgroundAlternate"),
        text: pick("Colors:Window", "ForegroundNormal"),
        text_inactive: pick("Colors:Window", "ForegroundInactive"),
        link: pick("Colors:Window", "ForegroundLink"),
        negative: pick("Colors:Window", "ForegroundNegative"),
        neutral: pick("Colors:Window", "ForegroundNeutral"),
        positive: pick("Colors:Window", "ForegroundPositive"),
        selection_bg: pick("Colors:Selection", "BackgroundNormal"),
        selection_fg: pick("Colors:Selection", "ForegroundNormal"),
        focus: pick("Colors:Window", "DecorationFocus"),
        accent: colour(get(&globals, "General", "AccentColor")),
        font_family,
        font_px: pt_to_px(font_pt),
        font_small_px: pt_to_px(small_pt),
        fixed_family,
        kvantum_theme,
        translucent: kvantum_flag(&kv, "translucent_windows"),
        blur: kvantum_flag(&kv, "blurring"),
        // KWin only writes the key when the user turns blur off, and its
        // default is on — an absent key means blur is available.
        kwin_blur: get(&kwin, "Plugins", "blurEnabled")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(true),
        scroll_width: kvantum_num(&kv, "scroll_width", 12),
        check_size: kvantum_num(&kv, "check_size", 16),
        slider_width: kvantum_num(&kv, "slider_width", 6),
    })
}

/// This session's theme, or None when the desktop is not KDE.
pub fn current() -> Option<KdeTheme> {
    #[cfg(target_os = "linux")]
    {
        read_from(&config_home(), &data_homes())
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The theme as the web view asks for it on first paint.
#[tauri::command]
pub fn kde_theme() -> Option<KdeTheme> {
    current()
}

/// What "changed" means: every watched file's size and mtime. A theme switch
/// rewrites at least one of them.
fn fingerprint() -> Vec<(PathBuf, u64, i64)> {
    watched_paths()
        .into_iter()
        .map(|p| {
            let meta = std::fs::metadata(&p).ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            (p, size, mtime)
        })
        .collect()
}

/// Re-read the theme whenever a KDE file changes, so switching the colour
/// scheme or the Kvantum theme repaints a running island instead of needing a
/// restart. A 2 s stat loop: no inotify crate, no watcher to leak.
pub fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last = fingerprint();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = fingerprint();
            if now != last {
                last = now;
                let _ = app.emit("kde-theme", current());
            }
        }
    });
}

/// The files whose change should re-read the theme: the scheme list, the
/// Kvantum selection and the window manager's blur switch.
pub fn watched_paths() -> Vec<PathBuf> {
    let config = config_home();
    let mut out = vec![config.join("kdeglobals"), config.join("kwinrc")];
    let globals = read_ini(&config.join("kdeglobals"));
    if let Some(name) = get(&globals, "General", "ColorScheme") {
        if let Some(p) = scheme_file(name, &data_homes()) {
            out.push(p);
        }
    }
    out.push(config.join("Kvantum").join("kvantum.kvconfig"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempdir::Temp, PathBuf, Vec<PathBuf>) {
        let tmp = tempdir::Temp::new("kde-theme");
        let config = tmp.path().join("config");
        let data = tmp.path().join("data");
        std::fs::create_dir_all(data.join("color-schemes")).unwrap();
        std::fs::create_dir_all(config.join("Kvantum/MacTahoe")).unwrap();
        std::fs::write(
            config.join("kdeglobals"),
            "[General]\nColorScheme=MacTahoeDark\nAccentColor=104,107,111\n\
             font=SF Pro Text,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n\
             smallestReadableFont=SF Pro Text,8,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n\
             fixed=JetBrains Mono,10,-1,5,400\n[KDE]\nwidgetStyle=kvantum-dark\n",
        )
        .unwrap();
        std::fs::write(
            data.join("color-schemes/MacTahoeDark.colors"),
            "[Colors:Window]\nBackgroundNormal=36,36,36\nBackgroundAlternate=46,46,46\n\
             ForegroundNormal=222,222,222\nForegroundInactive=136,136,136\n\
             ForegroundLink=49,91,239\nForegroundNegative=218,68,83\n\
             ForegroundNeutral=246,116,0\nForegroundPositive=39,174,96\n\
             DecorationFocus=49,91,239\n\
             [Colors:View]\nBackgroundNormal=36,36,36\nBackgroundAlternate=48,48,48\n\
             [Colors:Selection]\nBackgroundNormal=49,91,239\nForegroundNormal=255,255,255\n",
        )
        .unwrap();
        std::fs::write(
            config.join("Kvantum/kvantum.kvconfig"),
            "[General]\ntheme=WhiteSurDark\n",
        )
        .unwrap();
        // The theme's directory need not match its name: found by search.
        std::fs::write(
            config.join("Kvantum/MacTahoe/WhiteSurDark.kvconfig"),
            "[%General]\ntranslucent_windows=true\nblurring=true\n\
             scroll_width=12\ncheck_size=16\nslider_width=6\n",
        )
        .unwrap();
        std::fs::write(
            config.join("kwinrc"),
            "[Plugins]\nblurEnabled=true\n",
        )
        .unwrap();
        (tmp, config, vec![data])
    }

    #[test]
    fn reads_the_scheme_the_fonts_and_the_style() {
        let (_tmp, config, data) = fixture();
        let t = read_from(&config, &data).expect("a theme");
        assert_eq!(t.scheme, "MacTahoeDark");
        assert_eq!(t.window, "#242424");
        assert_eq!(t.window_alt, "#2e2e2e");
        assert_eq!(t.view_alt, "#303030");
        assert_eq!(t.text, "#dedede");
        assert_eq!(t.text_inactive, "#888888");
        assert_eq!(t.negative, "#da4453");
        assert_eq!(t.positive, "#27ae60");
        assert_eq!(t.selection_bg, "#315bef");
        assert_eq!(t.selection_fg, "#ffffff");
        assert_eq!(t.focus, "#315bef");
        assert_eq!(t.accent, "#686b6f");
        assert_eq!(t.font_family, "SF Pro Text");
        assert_eq!(t.font_px, 13.3);
        assert_eq!(t.font_small_px, 10.7);
        assert_eq!(t.fixed_family, "JetBrains Mono");
    }

    #[test]
    fn reads_kvantum_translucency_and_metrics_by_searching_for_the_theme() {
        let (_tmp, config, data) = fixture();
        let t = read_from(&config, &data).unwrap();
        assert_eq!(t.kvantum_theme, "WhiteSurDark");
        assert!(t.translucent);
        assert!(t.blur);
        assert!(t.kwin_blur);
        assert_eq!(t.scroll_width, 12);
        assert_eq!(t.check_size, 16);
        assert_eq!(t.slider_width, 6);
    }

    #[test]
    fn without_kdeglobals_there_is_no_theme() {
        let tmp = tempdir::Temp::new("kde-none");
        assert_eq!(read_from(&tmp.path().join("config"), &[]), None);
    }

    #[test]
    fn a_missing_scheme_file_still_gives_the_fonts_and_style() {
        let (tmp, config, _data) = fixture();
        let t = read_from(&config, &[]).expect("still a theme");
        assert_eq!(t.scheme, "MacTahoeDark");
        assert_eq!(t.window, "", "no scheme: colours are empty, not invented");
        assert_eq!(t.font_family, "SF Pro Text");
        assert_eq!(t.kvantum_theme, "WhiteSurDark");
        drop(tmp);
    }

    #[test]
    fn colours_and_fonts_are_parsed_strictly() {
        assert_eq!(colour(Some("36,36,36")), "#242424");
        assert_eq!(colour(Some("36, 36, 36, 255")), "#242424");
        assert_eq!(colour(Some("999,0,0")), "", "out of range is refused");
        assert_eq!(colour(Some("nope")), "");
        assert_eq!(colour(None), "");
        assert_eq!(font(Some("SF Pro Text,10,-1,5,400")), ("SF Pro Text".into(), 10.0));
        assert_eq!(font(Some("Noto Sans,9")), ("Noto Sans".into(), 9.0));
        assert_eq!(font(Some("")), ("".into(), 0.0));
        assert_eq!(pt_to_px(10.0), 13.3);
        assert_eq!(pt_to_px(8.0), 10.7);
    }

    #[test]
    #[ignore = "reads this machine's real KDE configuration"]
    fn live_theme_from_this_desktop() {
        let t = current().expect("a KDE theme on this desktop");
        println!(
            "scheme={} window={} text={} selection={} accent={} font={} {}px kvantum={} \
             translucent={} blur={} kwin_blur={}",
            t.scheme, t.window, t.text, t.selection_bg, t.accent, t.font_family, t.font_px,
            t.kvantum_theme, t.translucent, t.blur, t.kwin_blur
        );
        assert!(!t.scheme.is_empty());
        assert!(t.font_px > 0.0);
    }

    #[test]
    fn ini_parsing_skips_comments_and_keeps_sections() {
        let ini = parse_ini("# c\n[General]\nA=1\n; x\nB = 2 \n[Other]\nA=3\njunk\n");
        assert_eq!(get(&ini, "General", "A"), Some("1"));
        assert_eq!(get(&ini, "General", "B"), Some("2"));
        assert_eq!(get(&ini, "Other", "A"), Some("3"));
        assert_eq!(get(&ini, "General", "C"), None);
    }
}

/// A temporary directory that removes itself. Kept here rather than adding a
/// dependency for six tests.
#[cfg(test)]
mod tempdir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);

    pub struct Temp(PathBuf);

    impl Temp {
        pub fn new(prefix: &str) -> Self {
            let n = N.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "{prefix}-{}-{n}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Temp(path)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
