//! Harness variants (DESIGN.md 5.4, spike 2 §5): herdr reports the same `agent`
//! label for a harness and its wrappers, so the daemon refines it from the
//! pane's foreground argv and from `/proc/<pid>/environ`.
//!
//! Only variable **names** and the values of `ALLOWED_VALUES` may be read.
//! Everything else in the environment (API keys, tokens) stays unread: the
//! probe drops it while parsing and nothing here logs a value.
//!
//! The rule table is a constant for now; the harness registry
//! (`~/.config/coucou/harnesses.toml`, DESIGN.md 5.4) will replace it with data.

use std::collections::BTreeMap;

/// One harness the registry can name. `id` is the registry id, `kind` the hook
/// format and herdr agent kind, `label` what the UI shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Harness {
    pub id: String,
    pub kind: String,
    pub label: String,
}

impl Harness {
    fn new(id: &str, kind: &str, label: &str) -> Self {
        Harness {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
        }
    }
}

/// One variant rule. A rule applies only when every condition it states holds:
/// the herdr agent label, an environment value suffix and/or the argv[0]
/// basename. A `None` condition is not checked.
struct Rule {
    agent: &'static str,
    harness: &'static str,
    label: &'static str,
    kind: &'static str,
    env_suffix: Option<(&'static str, &'static str)>,
    argv0: Option<&'static str>,
}

const RULES: &[Rule] = &[
    Rule {
        agent: "claude",
        harness: "fcc-claude",
        label: "Claude (fcc)",
        kind: "claude",
        env_suffix: Some(("CLAUDE_CONFIG_DIR", ".claude-fcc")),
        argv0: None,
    },
    Rule {
        agent: "claude",
        harness: "claude-omni",
        label: "Claude (omni)",
        kind: "claude",
        env_suffix: Some(("CLAUDE_CONFIG_DIR", ".claude-omni")),
        argv0: None,
    },
    Rule {
        agent: "claude",
        harness: "fcc-claude",
        label: "Claude (fcc)",
        kind: "claude",
        env_suffix: None,
        argv0: Some("fcc-claude"),
    },
];

/// Base harnesses, for the labels and kinds herdr's own `agent` label gives.
const KNOWN: &[(&str, &str, &str)] = &[
    ("claude", "claude", "Claude Code"),
    ("codex", "codex", "Codex"),
    ("opencode", "opencode", "OpenCode"),
    ("agy", "agy", "Antigravity"),
    ("gemini", "gemini", "Gemini CLI"),
    ("copilot", "copilot", "GitHub Copilot CLI"),
    ("muse", "muse", "Muse Code"),
    ("amp", "amp", "Amp"),
    ("hermes", "hermes", "Hermes"),
];

/// The harness a registry id names, for `Launch` (which only has the id).
pub fn kind_of(harness: &str) -> String {
    for rule in RULES {
        if rule.harness == harness {
            return rule.kind.to_string();
        }
    }
    for (id, kind, _) in KNOWN {
        if *id == harness {
            return (*kind).to_string();
        }
    }
    // A harness we do not know is started with its own id as the kind; herdr
    // answers `agent start` with a clear error if it has no such kind.
    harness.to_string()
}

/// The unrefined harness for a herdr agent label.
pub fn default_for(agent: &str) -> Harness {
    let agent = agent.trim();
    for (id, kind, label) in KNOWN {
        if id.eq_ignore_ascii_case(agent) {
            return Harness::new(id, kind, label);
        }
    }
    Harness::new(agent, agent, agent)
}

/// Whether any rule can refine this agent label; stops the link from calling
/// `pane.process_info` and reading `/proc` for agents whose label is enough.
pub fn needs_probe(agent: &str) -> bool {
    RULES
        .iter()
        .any(|rule| rule.agent.eq_ignore_ascii_case(agent.trim()))
}

/// A foreground process, as far as variant detection needs it.
#[derive(Clone, Debug)]
pub struct ProcHint {
    pub pid: u32,
    pub argv0: Option<String>,
}

/// Classify a pane's agent. Every foreground process of the pane is tried
/// because a wrapper may exec another program; the first matching rule wins.
pub fn classify(agent: &str, processes: &[ProcHint]) -> Harness {
    let fallback = default_for(agent);
    if !needs_probe(agent) {
        return fallback;
    }
    for process in processes {
        let Some(env) = EnvProbe::read(process.pid) else {
            continue;
        };
        if let Some(rule) = match_rule(agent, process.argv0.as_deref(), &env) {
            return Harness::new(rule.harness, rule.kind, rule.label);
        }
    }
    fallback
}

fn match_rule(agent: &str, argv0: Option<&str>, env: &EnvProbe) -> Option<&'static Rule> {
    let base = argv0.map(basename);
    RULES.iter().find(|rule| {
        rule.agent.eq_ignore_ascii_case(agent.trim())
            && rule.env_suffix.is_none_or(|(name, suffix)| {
                env.value(name)
                    .is_some_and(|value| value.trim_end_matches('/').ends_with(suffix))
            })
            && rule.argv0.is_none_or(|want| {
                base.as_deref()
                    .is_some_and(|have| have.eq_ignore_ascii_case(want))
            })
    })
}

fn basename(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

/// The variables whose values may be compared. Everything else is recorded by
/// name only, which is enough for presence rules and never keeps a secret.
const ALLOWED_VALUES: &[&str] = &["CLAUDE_CONFIG_DIR"];

/// The readable part of one process's environment.
#[derive(Clone, Debug, Default)]
pub struct EnvProbe {
    names: Vec<String>,
    allowed: BTreeMap<String, String>,
}

impl EnvProbe {
    /// Reads `/proc/<pid>/environ`; `None` when it is not readable (another
    /// user, a setuid binary, or a process that already exited).
    pub fn read(pid: u32) -> Option<Self> {
        let bytes = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
        Some(Self::parse(&bytes))
    }

    fn parse(bytes: &[u8]) -> Self {
        let mut names = Vec::new();
        let mut allowed = BTreeMap::new();
        for entry in bytes.split(|byte| *byte == 0) {
            if entry.is_empty() {
                continue;
            }
            let Some(equals) = entry.iter().position(|byte| *byte == b'=') else {
                continue;
            };
            let name = String::from_utf8_lossy(&entry[..equals]).into_owned();
            if ALLOWED_VALUES.contains(&name.as_str()) {
                allowed.insert(
                    name.clone(),
                    String::from_utf8_lossy(&entry[equals + 1..]).into_owned(),
                );
            }
            names.push(name);
        }
        EnvProbe { names, allowed }
    }

    /// Whether the variable is present. Kept for the rules the harness registry
    /// will bring; names are safe to hold, values are not.
    #[allow(dead_code)]
    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|candidate| candidate == name)
    }

    /// A value from the allow-list only.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.allowed.get(name).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc_hint(pid: u32, argv0: &str) -> ProcHint {
        ProcHint {
            pid,
            argv0: Some(argv0.into()),
        }
    }

    #[test]
    fn fcc_claude_is_recognised_by_its_config_dir() {
        let env = EnvProbe::parse(b"CLAUDE_CONFIG_DIR=/home/x/.claude-fcc\0PATH=/bin\0");
        let rule = match_rule("claude", None, &env).expect("fcc rule");
        assert_eq!(rule.harness, "fcc-claude");
        assert_eq!(kind_of("fcc-claude"), "claude");
    }

    #[test]
    fn a_plain_claude_stays_claude() {
        let env = EnvProbe::parse(b"CLAUDE_CONFIG_DIR=/home/x/.claude\0");
        assert!(match_rule("claude", None, &env).is_none());
        let harness = Harness::new("claude", "claude", "Claude Code");
        assert_eq!(default_for("claude"), harness);
    }

    #[test]
    fn a_trailing_slash_does_not_hide_the_suffix() {
        let env = EnvProbe::parse(b"CLAUDE_CONFIG_DIR=/home/x/.claude-fcc/\0");
        assert_eq!(
            match_rule("claude", None, &env).map(|r| r.harness),
            Some("fcc-claude")
        );
    }

    #[test]
    fn a_wrapper_is_recognised_from_argv0() {
        let env = EnvProbe::parse(b"PATH=/bin\0");
        assert_eq!(
            match_rule("claude", Some("/opt/bin/fcc-claude"), &env).map(|r| r.harness),
            Some("fcc-claude")
        );
    }

    #[test]
    fn only_allow_listed_values_are_kept() {
        let env =
            EnvProbe::parse(b"CLAUDE_CONFIG_DIR=/home/x/.claude-fcc\0ANTHROPIC_API_KEY=not-kept\0");
        assert_eq!(env.value("CLAUDE_CONFIG_DIR"), Some("/home/x/.claude-fcc"));
        assert!(env.value("ANTHROPIC_API_KEY").is_none());
        assert!(env.has("ANTHROPIC_API_KEY"));
    }

    #[test]
    fn agents_without_rules_never_need_proc() {
        assert!(!needs_probe("codex"));
        assert!(needs_probe("claude"));
        assert_eq!(classify("codex", &[proc_hint(1, "codex")]).id, "codex");
        assert_eq!(default_for("agy").label, "Antigravity");
        assert_eq!(default_for("future-agent").id, "future-agent");
    }
}
