//! The harness registry (DESIGN.md 5.4): hook format, label, config directory,
//! launch and resume commands, transcripts and quota source as data.
//!
//! Two layers: the shipped `kde/daemon/data/harnesses.toml`, compiled in, and
//! `~/.config/coucou/harnesses.toml` when the user has one. An entry with the
//! same id replaces the shipped one in place; a new id is added after it. A
//! user file that cannot be read or parsed is ignored as a whole — the shipped
//! registry stays in force and [`Registry::error`] says why, because half a
//! registry is worse than none.
//!
//! `config_dir` is the entry's own, never the daemon's environment: upstream's
//! installer reads `$CLAUDE_CONFIG_DIR` of the process it runs in, which is
//! exactly what a variant cannot use (DESIGN.md 5.4, work package "harnesses").

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The entries every install ships. `include_str!` so a fresh daemon always has
/// a registry, even on a machine where the user's file does not exist yet.
pub const SHIPPED: &str = include_str!("../../data/harnesses.toml");

/// The hook formats upstream's installers know. An entry naming anything else
/// is refused when the registry is read, not silently kept.
pub const KINDS: &[&str] =
    &["claude", "codex", "gemini", "agy", "opencode", "cursor", "copilot", "amp", "hermes", "muse"];

/// How a running pane is recognised as one variant.
///
/// The two condition groups are alternatives, not a conjunction: a wrapper may
/// exec the base program (so `argv0` is `claude` while the environment says
/// `fcc`), and a plain binary may be launched with the variant's directory. A
/// base entry states neither and matches its kind alone; any entry that states
/// and matches a condition outranks it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Detect {
    /// Variable name → glob on its value. Only the variables named here are
    /// read; the value is compared and dropped (never stored or logged).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Globs on the program name: argv[0]'s file name.
    #[serde(default)]
    pub argv0: Vec<String>,
}

/// One `[[harness]]` table, as written.
#[derive(Clone, Debug, Deserialize)]
pub struct Spec {
    pub id: String,
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub detect: Detect,
    pub config_dir: String,
    #[serde(default)]
    pub launch: Vec<String>,
    #[serde(default)]
    pub resume: Vec<String>,
    #[serde(default)]
    pub transcripts: Vec<String>,
    #[serde(default = "quota_none")]
    pub quota: String,
}

fn quota_none() -> String {
    "none".to_string()
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(default)]
    harness: Vec<Spec>,
}

/// One entry with its paths resolved. `config_dir` keeps the form the user
/// wrote (`~/.claude-fcc`) for display; `dir` is what the daemon opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub detect: Detect,
    pub config_dir: String,
    pub dir: PathBuf,
    pub launch: Vec<String>,
    pub resume: Vec<String>,
    pub transcripts: Vec<PathBuf>,
    pub quota: String,
}

impl Entry {
    /// A harness whose "install" is a plugin file Coucou generates whole,
    /// rather than hook entries merged into a config.
    pub fn is_plugin(&self) -> bool {
        matches!(self.kind.as_str(), "opencode" | "amp" | "hermes")
    }

    /// How specifically this entry answers to a pane process, or `None` when
    /// its conditions do not recognise it. Higher is more specific.
    fn score(&self, argv0: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> Option<u8> {
        let has_env = !self.detect.env.is_empty();
        let has_argv0 = !self.detect.argv0.is_empty();
        if !has_env && !has_argv0 {
            return Some(0);
        }
        let mut score = 0;
        if has_env
            && self.detect.env.iter().any(|(name, pattern)| {
                env(name).is_some_and(|value| glob_match(pattern, value.trim_end_matches('/')))
            })
        {
            score += 1;
        }
        if has_argv0
            && argv0.is_some_and(|argv0| {
                let name = program_name(argv0);
                self.detect.argv0.iter().any(|pattern| glob_match_ci(pattern, &name))
            })
        {
            score += 1;
        }
        (score > 0).then_some(score)
    }
}

/// The registry as read: entries in display order, and why the user's file was
/// ignored if it was.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    pub entries: Vec<Entry>,
    /// Why the user's file was ignored, when it was.
    pub error: Option<String>,
}

impl Registry {
    /// The shipped entries, overlaid with `user_path` when it exists.
    pub fn load(home: &Path, user_path: &Path) -> Registry {
        let mut registry = Registry { entries: Vec::new(), error: None };
        match parse(SHIPPED, home) {
            Ok(entries) => registry.entries = entries,
            Err(err) => {
                // Only reachable if the file shipped in the binary is broken,
                // which the tests below prevent; say so rather than panic.
                registry.error = Some(format!("shipped harnesses.toml: {err}"));
                return registry;
            }
        }
        match std::fs::read_to_string(user_path) {
            Ok(text) => match merge(registry.entries.clone(), &text, home) {
                Ok(entries) => registry.entries = entries,
                // No path in the message: it is logged (README rule 7), and the
                // daemon reads one file the user already knows.
                Err(err) => registry.error = Some(format!("the user registry was ignored: {err}")),
            },
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => registry.error = Some(format!("the user registry could not be read: {err}")),
        }
        registry
    }

    /// The user's file the daemon reads, next to its own settings.
    pub fn user_path() -> PathBuf {
        coucou_core::platform::config_dir().join("harnesses.toml")
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Which registry entry a herdr agent label and one pane process describe,
    /// or `None` when nothing here claims it (the caller keeps its own label).
    ///
    /// `env` is a lookup by variable *name*; only names the registry mentions
    /// are asked for, and the value is used for the glob and dropped.
    #[allow(dead_code)] // herdr/variant.rs keeps its own table until it is rewired
    pub fn classify(
        &self,
        agent_label: &str,
        argv0: Option<&str>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Option<String> {
        let label = agent_label.trim();
        let mut best: Option<(u8, &Entry)> = None;
        for entry in &self.entries {
            if !entry.kind.eq_ignore_ascii_case(label) && !entry.id.eq_ignore_ascii_case(label) {
                continue;
            }
            let Some(score) = entry.score(argv0, env) else { continue };
            if best.is_none_or(|(seen, _)| score > seen) {
                best = Some((score, entry));
            }
        }
        best.map(|(_, entry)| entry.id.clone())
    }
}

/// Every `[[harness]]` in `text`, with paths resolved against `home`.
pub fn parse(text: &str, home: &Path) -> Result<Vec<Entry>, String> {
    let file: File = toml::from_str(text).map_err(|err| format!("not valid TOML: {err}"))?;
    let mut entries: Vec<Entry> = Vec::with_capacity(file.harness.len());
    for spec in file.harness {
        let entry = entry(spec, home).map_err(|err| format!("not valid: {err}"))?;
        if entries.iter().any(|seen| seen.id == entry.id) {
            return Err(format!("harness id {:?} appears twice", entry.id));
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// `base` with `text`'s entries on top: same id replaces in place, new ids are
/// appended in file order.
pub fn merge(base: Vec<Entry>, text: &str, home: &Path) -> Result<Vec<Entry>, String> {
    let mut user = parse(text, home)?;
    let mut out = Vec::with_capacity(base.len() + user.len());
    for entry in base {
        match user.iter().position(|candidate| candidate.id == entry.id) {
            Some(index) => out.push(user.remove(index)),
            None => out.push(entry),
        }
    }
    out.extend(user);
    Ok(out)
}

fn entry(spec: Spec, home: &Path) -> Result<Entry, String> {
    if spec.id.is_empty()
        || !spec.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!(
            "id {:?} must be lowercase letters, digits and hyphens",
            spec.id
        ));
    }
    if !KINDS.contains(&spec.kind.as_str()) {
        return Err(format!(
            "harness {:?}: kind {:?} is not one of {}",
            spec.id,
            spec.kind,
            KINDS.join(", ")
        ));
    }
    if spec.label.trim().is_empty() {
        return Err(format!("harness {:?}: label is empty", spec.id));
    }
    let transcripts = spec
        .transcripts
        .iter()
        .map(|path| expand(path, home).ok_or_else(|| format!("harness {:?}: transcripts {path:?} must be absolute or start with ~/", spec.id)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Entry {
        dir: expand(&spec.config_dir, home).ok_or_else(|| {
            format!("harness {:?}: config_dir {:?} must be absolute or start with ~/", spec.id, spec.config_dir)
        })?,
        id: spec.id,
        kind: spec.kind,
        label: spec.label,
        detect: spec.detect,
        config_dir: spec.config_dir,
        launch: spec.launch,
        resume: spec.resume,
        transcripts,
        quota: spec.quota,
    })
}

/// `~/x` and `$HOME/x` against `home`; an absolute path as it is. Anything else
/// (a relative path, a variable this daemon does not know) is refused: the file
/// we are about to write must not depend on the daemon's working directory.
pub fn expand(path: &str, home: &Path) -> Option<PathBuf> {
    let (rest, base) = if let Some(rest) = path.strip_prefix("~/") {
        (rest, true)
    } else if path == "~" {
        ("", true)
    } else if let Some(rest) = path.strip_prefix("$HOME/") {
        (rest, true)
    } else if path == "$HOME" {
        ("", true)
    } else {
        (path, false)
    };
    if base {
        return Some(if rest.is_empty() { home.to_path_buf() } else { home.join(rest) });
    }
    Path::new(path).is_absolute().then(|| PathBuf::from(path))
}

/// One shell-free glob: `*` matches any run of characters, `?` one. Config
/// paths are compared, never expanded, so this is all the syntax that is
/// promised.
pub fn glob_match(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let value: Vec<char> = value.chars().collect();
    let (mut p, mut v) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while v < value.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            mark = v;
        } else if let Some(at) = star {
            p = at + 1;
            mark += 1;
            v = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Program names are matched without case: `fcc-claude` and `FCC-Claude` are
/// the same wrapper on a case-insensitive file system.
fn glob_match_ci(pattern: &str, value: &str) -> bool {
    glob_match(&pattern.to_lowercase(), &value.to_lowercase())
}

/// The file name of an argv[0] or a path, on Linux and on a Windows path.
pub fn program_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.trim_matches('"').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/home/tester")
    }

    fn shipped() -> Vec<Entry> {
        parse(SHIPPED, &home()).expect("the shipped registry parses")
    }

    fn entry_of(id: &str) -> Entry {
        shipped().into_iter().find(|entry| entry.id == id).expect(id)
    }

    #[test]
    fn the_shipped_registry_has_the_seven_harnesses_and_they_load() {
        let entries = shipped();
        let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["claude", "fcc-claude", "claude-omni", "codex", "opencode", "agy", "gemini"]);
        for entry in &entries {
            assert!(KINDS.contains(&entry.kind.as_str()), "{}", entry.kind);
            assert!(entry.dir.starts_with(home()), "{:?}", entry.dir);
            assert!(!entry.launch.is_empty(), "{} has no launch command", entry.id);
        }
        let fcc = entry_of("fcc-claude");
        assert_eq!(fcc.dir, home().join(".claude-fcc"));
        assert_eq!(fcc.config_dir, "~/.claude-fcc");
        assert_eq!(fcc.launch, ["fcc-claude"]);
        assert_eq!(fcc.resume, ["fcc-claude", "--resume", "{session}"]);
        assert_eq!(entry_of("agy").dir, home().join(".gemini/config"));
        assert_eq!(entry_of("opencode").dir, home().join(".config/opencode"));
    }

    #[test]
    fn a_user_file_overrides_by_id_and_appends_new_ones() {
        let text = r#"
            [[harness]]
            id = "codex"
            kind = "codex"
            label = "Codex (work)"
            config_dir = "/srv/codex"
            launch = ["codex-work"]

            [[harness]]
            id = "reviewer"
            kind = "claude"
            label = "Reviewer"
            config_dir = "~/.claude-review"
            launch = ["claude"]
        "#;
        let merged = merge(shipped(), text, &home()).expect("merges");
        let ids: Vec<&str> = merged.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["claude", "fcc-claude", "claude-omni", "codex", "opencode", "agy", "gemini", "reviewer"]);
        assert_eq!(merged[3].label, "Codex (work)");
        assert_eq!(merged[3].dir, PathBuf::from("/srv/codex"));
        assert_eq!(merged[7].dir, home().join(".claude-review"));
    }

    #[test]
    fn a_broken_user_file_is_ignored_as_a_whole_and_says_why() {
        for text in [
            "[[harness]\nid = \"x\"",
            "[[harness]]\nid = \"x\"\nkind = \"nope\"\nlabel = \"X\"\nconfig_dir = \"~/.x\"",
            "[[harness]]\nid = \"Bad Id\"\nkind = \"claude\"\nlabel = \"X\"\nconfig_dir = \"~/.x\"",
            "[[harness]]\nid = \"x\"\nkind = \"claude\"\nlabel = \"X\"\nconfig_dir = \"relative/dir\"",
        ] {
            assert!(parse(text, &home()).is_err(), "{text}");
            let merged = merge(shipped(), text, &home());
            assert!(merged.is_err());
        }
        // A well-formed file with an unknown extra field is still read: fields
        // added by a newer Coucou must not break an older one.
        let future = r#"
            [[harness]]
            id = "codex"
            kind = "codex"
            label = "Codex"
            config_dir = "~/.codex"
            launch = ["codex"]
            something_new = true
        "#;
        assert!(parse(future, &home()).is_ok());
    }

    #[test]
    fn config_dirs_expand_only_from_home_or_an_absolute_path() {
        let h = home();
        assert_eq!(expand("~/.claude", &h), Some(h.join(".claude")));
        assert_eq!(expand("$HOME/.claude", &h), Some(h.join(".claude")));
        assert_eq!(expand("~", &h), Some(h.clone()));
        assert_eq!(expand("/opt/x", &h), Some(PathBuf::from("/opt/x")));
        assert_eq!(expand(".claude", &h), None);
        assert_eq!(expand("~someone/.claude", &h), None);
    }

    fn lookup(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_string())
        }
    }

    #[test]
    fn variants_are_recognised_by_config_dir_or_program_name() {
        let registry = Registry { entries: shipped(), error: None };
        let claude = || lookup(&[]);

        assert_eq!(registry.classify("claude", Some("claude"), &claude()).as_deref(), Some("claude"));
        assert_eq!(
            registry
                .classify("claude", Some("claude"), &lookup(&[("CLAUDE_CONFIG_DIR", "/home/x/.claude-fcc")]))
                .as_deref(),
            Some("fcc-claude")
        );
        // A wrapper that execs the base program is still the variant.
        assert_eq!(
            registry.classify("claude", Some("/opt/bin/claude"), &lookup(&[("CLAUDE_CONFIG_DIR", "/home/x/.claude-omni/")])).as_deref(),
            Some("claude-omni")
        );
        // …and one that keeps its own name is recognised even with no env.
        assert_eq!(
            registry.classify("claude", Some("/usr/local/bin/fcc-claude"), &claude()).as_deref(),
            Some("fcc-claude")
        );
        // A plain config dir is the plain harness.
        assert_eq!(
            registry.classify("claude", None, &lookup(&[("CLAUDE_CONFIG_DIR", "/home/x/.claude")])).as_deref(),
            Some("claude")
        );
    }

    #[test]
    fn an_unknown_or_mismatched_label_is_not_guessed() {
        let registry = Registry { entries: shipped(), error: None };
        assert_eq!(registry.classify("future-agent", None, &lookup(&[])), None);
        // A codex label with a claude config dir must not become a claude.
        assert_eq!(
            registry.classify("codex", Some("codex"), &lookup(&[("CLAUDE_CONFIG_DIR", "/x/.claude-fcc")])).as_deref(),
            Some("codex")
        );
    }

    #[test]
    fn the_glob_is_the_small_syntax_it_promises() {
        assert!(glob_match("*/.claude-fcc", "/home/x/.claude-fcc"));
        assert!(glob_match("*", "/home/x/.claude-fcc"));
        assert!(glob_match("*.claude-fcc", "/home/x/.claude-fcc"));
        assert!(!glob_match("*/.claude-fcc", "/home/x/.claude-fcc2"));
        assert!(!glob_match("*/.claude-fcc", "/home/x/.claude"));
        assert!(glob_match("fcc-??????", "fcc-claude"));
        assert!(glob_match("a*b*c", "aXXbYYc"));
        assert!(!glob_match("a*b*c", "aXXbYY"));
        assert!(glob_match("", ""));
        assert!(!glob_match("", "x"));
    }

    #[test]
    fn a_program_name_loses_its_path_and_quotes() {
        assert_eq!(program_name("/usr/bin/claude"), "claude");
        assert_eq!(program_name("\"C:\\Tools\\agy.exe\""), "agy.exe");
        assert_eq!(program_name("claude"), "claude");
    }
}
