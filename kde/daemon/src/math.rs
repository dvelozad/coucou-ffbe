//! Equations drawn by LaTeX itself, for the conversation views: a formula's
//! source goes in, a transparent image comes out, cached by what it shows.
//! The same engine that typesets the user's papers, so what the agent wrote is
//! what a paper would print.
//!
//! The source comes from an agent, so LaTeX runs shut in: no shell escape, file
//! access limited to its own scratch directory, a time limit, and the control
//! sequences that read, write or redefine the reader are refused.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::process::Command;
use tokio::sync::Semaphore;

const TEX_MAX: usize = 3000;
const LIMIT: Duration = Duration::from_secs(12);
/// Changing how formulas are drawn changes this, so old pictures are not reused.
const RECIPE: u32 = 2;

static SLOTS: Semaphore = Semaphore::const_new(2);

const REFUSED: [&str; 22] = [
    "\\input", "\\include", "\\openin", "\\openout", "\\write", "\\read", "\\immediate",
    "\\catcode", "\\csname", "\\usepackage", "\\documentclass", "\\special", "\\pdf",
    "\\newread", "\\newwrite", "\\closein", "\\closeout", "\\jobname", "\\loop", "\\directlua",
    "\\def", "\\let",
];

pub fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("coucou").join("math"))
}

/// "eef2fb" from "#eef2fb" or "#ffeef2fb"; None when it is not a colour.
fn hex(color: &str) -> Option<String> {
    let digits = color.trim().trim_start_matches('#');
    let digits = if digits.len() == 8 { &digits[2..] } else { digits };
    (digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| digits.to_ascii_uppercase())
}

pub fn check(tex: &str) -> Result<(), String> {
    if tex.trim().is_empty() {
        return Err("empty".into());
    }
    if tex.len() > TEX_MAX {
        return Err("too long".into());
    }
    match REFUSED.iter().find(|word| tex.contains(**word)) {
        Some(word) => Err(format!("{word} is not allowed in a formula")),
        None => Ok(()),
    }
}

pub fn document(tex: &str, display: bool, color: &str) -> String {
    let body = if display {
        // The environments that are displays by themselves, as their inline
        // twins, so the picture is as wide as the formula and no wider.
        let mut inner = tex.to_string();
        for (from, to) in [
            ("align*", "aligned"), ("align", "aligned"), ("gather*", "gathered"), ("gather", "gathered"),
            ("multline*", "gathered"), ("multline", "gathered"), ("eqnarray*", "aligned"), ("eqnarray", "aligned"),
        ] {
            inner = inner
                .replace(&format!("\\begin{{{from}}}"), &format!("\\begin{{{to}}}"))
                .replace(&format!("\\end{{{from}}}"), &format!("\\end{{{to}}}"));
        }
        for name in ["equation*", "equation"] {
            inner = inner
                .replace(&format!("\\begin{{{name}}}"), "")
                .replace(&format!("\\end{{{name}}}"), "");
        }
        format!("$\\displaystyle {inner}$")
    } else {
        // A strut: every inline formula is as tall and as deep as a line of
        // text, so it sits on the line when centred on it.
        format!("\\strut${tex}$")
    };
    format!(
        "\\documentclass[10pt]{{article}}\n\\usepackage{{amsmath,amssymb,amsfonts,bm,xcolor}}\n\
         \\usepackage[active,tightpage]{{preview}}\n\\setlength\\PreviewBorder{{0.5pt}}\n\
         \\pagestyle{{empty}}\n\\begin{{document}}\n\\begin{{preview}}\\color[HTML]{{{color}}}{body}\\end{{preview}}\n\
         \\end{{document}}\n"
    )
}

fn key(tex: &str, display: bool, color: &str, scale: u32) -> String {
    let mut hasher = DefaultHasher::new();
    (RECIPE, tex, display, color, scale).hash(&mut hasher);
    let first = hasher.finish();
    (color, display, tex, RECIPE, 0x9e37u16).hash(&mut hasher);
    format!("{first:016x}{:016x}", hasher.finish())
}

/// A PNG's size in pixels, from its header.
fn png_size(path: &Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 24 || &bytes[1..4] != b"PNG" {
        return None;
    }
    let read = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Some((read(16), read(20)))
}

fn answer(path: &Path) -> Option<Value> {
    let (width, height) = png_size(path)?;
    Some(json!({
        "ok": true,
        "path": path.to_string_lossy(),
        // In pixels: drawn at the size asked for, to be shown as it is.
        "width": width,
        "height": height,
    }))
}

fn failed(reason: &str) -> Value {
    json!({ "ok": false, "error": reason })
}

async fn run(program: &str, args: &[&str], dir: &Path) -> bool {
    let child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("openin_any", "p")
        .env("openout_any", "p")
        .env("TEXMFOUTPUT", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    matches!(tokio::time::timeout(LIMIT, child).await, Ok(Ok(status)) if status.success())
}

/// Draw a formula (or find it drawn). Never fails: `{ok:false, error}` instead.
/// `scale` is pixels per TeX point of a 10 pt document, in hundredths.
pub async fn render(tex: &str, display: bool, color: &str, scale: u32) -> Value {
    let scale = scale.clamp(50, 1200);
    let Some(color) = hex(color) else {
        return failed("not a colour");
    };
    let tex = tex.trim();
    if let Err(reason) = check(tex) {
        return failed(&reason);
    }
    let Some(cache) = cache_dir() else {
        return failed("no cache directory");
    };
    let name = key(tex, display, &color, scale);
    let image = cache.join(format!("{name}.png"));
    if let Some(found) = answer(&image) {
        return found;
    }
    // A formula LaTeX refused once is not tried again.
    let refused = cache.join(format!("{name}.err"));
    if refused.exists() {
        return failed("LaTeX could not typeset it");
    }
    let Ok(_slot) = SLOTS.acquire().await else {
        return failed("busy");
    };
    if let Some(found) = answer(&image) {
        return found;
    }
    let work = cache.join(format!("work-{name}"));
    if std::fs::create_dir_all(&work).is_err() {
        return failed("cannot write the cache");
    }
    let done = async {
        std::fs::write(work.join("f.tex"), document(tex, display, &color)).ok()?;
        let typeset = run(
            "pdflatex",
            &["-no-shell-escape", "-interaction=nonstopmode", "-halt-on-error", "f.tex"],
            &work,
        )
        .await;
        if !typeset {
            return None;
        }
        let dpi = (72 * scale / 100).to_string();
        run("pdftocairo", &["-png", "-transp", "-singlefile", "-r", &dpi, "f.pdf", "f"], &work)
            .await
            .then_some(())?;
        std::fs::rename(work.join("f.png"), &image).ok()
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    match done.and_then(|_| answer(&image)) {
        Some(found) => found,
        None => {
            let _ = std::fs::write(&refused, b"");
            failed("LaTeX could not typeset it")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_reads_or_writes() {
        assert!(check("x^2 + \\frac{a}{b}").is_ok());
        assert!(check("\\input{/etc/passwd}").is_err());
        assert!(check("\\immediate\\write18{ls}").is_err());
        assert!(check("\\catcode`\\@=11").is_err());
        assert!(check("  ").is_err());
        assert!(check(&"x".repeat(TEX_MAX + 1)).is_err());
    }

    #[test]
    fn colours_and_documents() {
        assert_eq!(hex("#eef2fb").as_deref(), Some("EEF2FB"));
        assert_eq!(hex("#ffeef2fb").as_deref(), Some("EEF2FB"));
        assert_eq!(hex("red"), None);
        assert!(document("x", false, "000000").contains("\\strut$x$"));
        assert!(document("x", true, "000000").contains("$\\displaystyle x$"));
        let own = document("\\begin{align}a&=b\\end{align}", true, "000000");
        assert!(own.contains("\\begin{aligned}a&=b\\end{aligned}") && own.contains("displaystyle"));
        assert!(!document("\\begin{equation}a\\end{equation}", true, "000000").contains("equation"));
        assert_ne!(key("x", true, "000000", 140), key("x", false, "000000", 140));
        assert_ne!(key("x", true, "000000", 140), key("x", true, "000000", 168));
    }
}
