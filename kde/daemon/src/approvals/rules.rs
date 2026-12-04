//! "Always allow": the rules a user makes with one click, and the checks that
//! keep that click from becoming a blanket permission (CONTRACT.md, 1.6).
//!
//! A rule is deliberately narrow and visible: one harness, one tool, one exact
//! match (for Bash, the first two words of the command; for anything else, the
//! exact command), and one project folder. A later request is allowed only when
//! all four agree *and* the full command still passes the refusal checks below:
//! a rule for `cargo test` must not let `cargo test | sh` through, so the
//! command is re-checked every time, never just at the moment the rule is made.
//!
//! This is the only file that touches `~/.config/coucou/allow-rules.json`; the
//! queue stays free of I/O, as its own comment promises.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::timefmt::rfc3339;

/// Beside the daemon's other settings (`~/.config/coucou/`).
pub const FILE: &str = "allow-rules.json";
/// A rule list larger than this is not one we wrote (or is a mistake).
const MAX_FILE: u64 = 1 << 20;
/// More rules than this cannot be seen or removed by a person; refuse to grow.
const MAX_RULES: usize = 500;

/// One visible always-allow rule. Field names are the contract's
/// (`kde/dbus/CONTRACT.md`, "Added in 1.6").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub harness: String,
    pub tool: String,
    /// For Bash, the first two words of the command (the whole command when it
    /// starts with an interpreter); for anything else, the exact command.
    #[serde(rename = "match")]
    pub r#match: String,
    pub cwd: String,
    pub created_at: String,
}

/// The rules, loaded once and kept in memory; every change is written whole.
/// The daemon is the only writer, so a file edited by hand is picked up at the
/// next start and not mid-session.
pub struct RuleStore {
    /// None in a test or a process without HOME: the rules live in memory.
    path: Option<PathBuf>,
    rules: Vec<Rule>,
}

impl RuleStore {
    /// The daemon's own file.
    pub fn from_env() -> RuleStore {
        RuleStore::load(Some(coucou_core::platform::config_dir().join(FILE)))
    }

    /// Tests only: nothing reaches disk, so a test never touches the user's
    /// rules.
    #[cfg(test)]
    pub fn memory() -> RuleStore {
        RuleStore::load(None)
    }

    /// Tests only: the daemon reads the user's file (from_env) and a test must
    /// never touch it.
    #[cfg(test)]
    pub fn at(path: PathBuf) -> RuleStore {
        RuleStore::load(Some(path))
    }

    /// A file that cannot be read or parsed is ignored as a whole (one corrupt
    /// rule must not hide the others, but guessing at half an object is worse),
    /// and the store starts empty rather than refusing every agent.
    fn load(path: Option<PathBuf>) -> RuleStore {
        let rules = path.as_deref().map(read_rules).unwrap_or_default();
        RuleStore { path, rules }
    }

    #[cfg(test)]
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// The contract's JSON list.
    pub fn json(&self) -> String {
        serde_json::to_string(&self.rules).unwrap_or_else(|_| "[]".to_string())
    }

    /// The rule that allows this exact request, if any. `None` for a command
    /// that would be refused a rule today (the rule is not a stub, it is a
    /// decision about that command), and for every request without a command or
    /// a project folder.
    pub fn matching(&self, harness: &str, tool: &str, command: &str, cwd: &str) -> Option<&Rule> {
        if refusal(tool, command, cwd).is_some() {
            return None;
        }
        let pattern = pattern_of(tool, command);
        let cwd = folder(cwd);
        self.rules.iter().find(|rule| {
            rule.harness == harness
                && rule.tool == tool
                && rule.r#match == pattern
                && rule.cwd == cwd
        })
    }

    /// Records a rule for exactly this request, or says why it cannot. An
    /// identical rule is returned rather than duplicated, so two clicks on
    /// "always" leave one line in the file.
    pub fn add(&mut self, harness: &str, tool: &str, command: &str, cwd: &str) -> Result<Rule, String> {
        if let Some(why) = refusal(tool, command, cwd) {
            return Err(why.to_string());
        }
        let pattern = pattern_of(tool, command);
        if pattern.is_empty() {
            return Err("no command to match".to_string());
        }
        let cwd = folder(cwd);
        if cwd.is_empty() {
            return Err("no project folder".to_string());
        }
        if let Some(existing) = self
            .rules
            .iter()
            .find(|r| r.harness == harness && r.tool == tool && r.r#match == pattern && r.cwd == cwd)
        {
            return Ok(existing.clone());
        }
        if self.rules.len() >= MAX_RULES {
            return Err("too many rules; remove one first".to_string());
        }
        let rule = Rule {
            id: new_id(),
            harness: harness.to_string(),
            tool: tool.to_string(),
            r#match: pattern,
            cwd,
            created_at: rfc3339(SystemTime::now()),
        };
        self.rules.push(rule.clone());
        if let Err(err) = self.save() {
            // Not persisted is not recorded: the click must not appear in the
            // list and then vanish at the next restart.
            self.rules.pop();
            return Err(format!("the rules file cannot be written: {}", err.kind()));
        }
        Ok(rule)
    }

    /// Forgets one rule. A failed write puts it back, so the answer and the file
    /// always agree.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(at) = self.rules.iter().position(|rule| rule.id == id) else { return false };
        let rule = self.rules.remove(at);
        if let Err(err) = self.save() {
            eprintln!("approvals: the rules file cannot be written: {}", err.kind());
            self.rules.insert(at, rule);
            return false;
        }
        true
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let text = serde_json::to_string_pretty(&json!({ "version": 1, "rules": self.rules }))
            .unwrap_or_else(|_| "{\"version\":1,\"rules\":[]}".to_string());
        write_atomic(path, &text)
    }
}

fn read_rules(path: &Path) -> Vec<Rule> {
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(MAX_FILE).read_to_string(&mut text));
    match read {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            eprintln!("approvals: allow rules ignored ({}), starting with none", err.kind());
            return Vec::new();
        }
    }
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("approvals: allow rules ignored (not JSON), starting with none");
            return Vec::new();
        }
    };
    // `{"version":1,"rules":[…]}` is ours; a bare array is what a person may
    // write by hand, so both are read.
    let list = match &value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => map.get("rules").and_then(Value::as_array).cloned().unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut rules = Vec::new();
    for item in list.into_iter().take(MAX_RULES) {
        match serde_json::from_value::<Rule>(item) {
            Ok(rule) => rules.push(rule),
            Err(_) => {
                eprintln!("approvals: one allow rule ignored (not a rule)");
            }
        }
    }
    rules
}

/// A new temporary file beside the target, 0600, then a rename: a reader sees
/// the old rules or the new ones, never half of either.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&dir)?;
    // The rules say what a click allowed; the user's alone (CONTRACT.md 1.6).
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or(FILE);
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn new_id() -> String {
    let mut bytes = [0u8; 6];
    let rc = unsafe { libc::getrandom(bytes.as_mut_ptr().cast::<libc::c_void>(), bytes.len(), 0) };
    if rc == bytes.len() as isize {
        return format!("rule-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    static FALLBACK: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("rule-{nanos:x}-{:x}", FALLBACK.fetch_add(1, Ordering::Relaxed))
}

/// Why this request may never become a rule, or None when it may. The reasons
/// are the contract's list (destructive, remote or privileged commands, a pipe
/// to a shell, a redirection outside the project) plus two that are stricter on
/// purpose: any pipe at all, and any compound command. Both would otherwise be
/// covered only by the first two words of the match, and a rule for
/// `cargo test` would then allow `cargo test | tee /etc/passwd`.
pub fn refusal(_tool: &str, command: &str, cwd: &str) -> Option<&'static str> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Some("an empty command");
    }
    if !cwd.is_empty() && !cwd.starts_with('/') {
        return Some("no project folder");
    }
    let words = tokens(trimmed);
    let plain: Vec<&str> = words.iter().filter(|w| !is_operator(w)).map(String::as_str).collect();
    let base: Vec<String> = plain.iter().map(|w| basename(w).to_ascii_lowercase()).collect();
    // `find … -delete` removes as surely as `rm` does.
    if base.iter().any(|w| matches!(w.as_str(), "rm" | "rmdir" | "shred" | "truncate" | "-delete")) {
        return Some("a command that removes files");
    }
    if base.iter().any(|w| matches!(w.as_str(), "sudo" | "doas" | "su")) {
        return Some("a command that changes user");
    }
    if base.iter().any(|w| matches!(w.as_str(), "curl" | "wget" | "ssh" | "scp" | "sftp" | "rsync" | "nc" | "ncat" | "ftp")) {
        return Some("a command that reaches the network");
    }
    if base.iter().any(|w| w == "dd" || w.starts_with("mkfs")) {
        return Some("a command that writes a device");
    }
    if let Some(at) = base.iter().position(|w| w == "git") {
        if base[at + 1..].iter().any(|w| w == "push") {
            return Some("a push");
        }
    }
    if words.iter().any(|w| w == "|" || w == "|&") {
        return Some("a pipe");
    }
    if words.iter().any(|w| matches!(w.as_str(), ";" | "&&" | "||"))
        || has_background(trimmed)
        || trimmed.contains('\n')
        || trimmed.contains('`')
        || trimmed.contains("$(")
        || trimmed.contains("<(")
        || trimmed.contains(">(")
    {
        return Some("a compound command");
    }
    if redirection_outside(&words, cwd) {
        return Some("a redirection outside the project folder");
    }
    None
}

/// For Bash, the command's first two words (never only a bare interpreter: for
/// `bash`, `sh`, `python`, `sudo` and their kin, the whole command). For
/// anything else the exact command. A leading `VAR=value` also takes the whole
/// command: two words would name an environment, not an action.
pub fn pattern_of(tool: &str, command: &str) -> String {
    let trimmed = command.trim();
    if !tool.eq_ignore_ascii_case("Bash") {
        return trimmed.to_string();
    }
    let words: Vec<String> = tokens(trimmed).into_iter().filter(|w| !is_operator(w)).collect();
    let Some(first) = words.first() else { return String::new() };
    if is_assignment(first) {
        return trimmed.to_string();
    }
    let first = basename(first).to_ascii_lowercase();
    if is_interpreter(&first) {
        return trimmed.to_string();
    }
    match words.get(1) {
        Some(second) => format!("{first} {second}"),
        None => trimmed.to_string(),
    }
}

/// The folder a rule belongs to, with the trailing slash a shell or a file
/// picker may have left.
fn folder(cwd: &str) -> String {
    let trimmed = cwd.trim();
    if trimmed.len() > 1 {
        trimmed.trim_end_matches('/').to_string()
    } else {
        trimmed.to_string()
    }
}

fn basename(word: &str) -> &str {
    match word.rsplit_once('/') {
        Some((_, name)) if !name.is_empty() => name,
        _ => word,
    }
}

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else { return false };
    !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The first word decides how much of the command a rule may cover. Everything
/// that runs code from text, or runs another command as itself, belongs here.
fn is_interpreter(word: &str) -> bool {
    matches!(
        word,
        "sh" | "bash"
            | "zsh"
            | "dash"
            | "ksh"
            | "fish"
            | "csh"
            | "tcsh"
            | "python"
            | "python2"
            | "python3"
            | "perl"
            | "ruby"
            | "node"
            | "nodejs"
            | "deno"
            | "bun"
            | "php"
            | "lua"
            | "rscript"
            | "osascript"
            | "pwsh"
            | "powershell"
            | "cmd"
            | "sudo"
            | "doas"
            | "su"
            | "env"
            | "xargs"
            | "eval"
            | "exec"
            | "source"
            | "."
            | "nohup"
            | "time"
            | "nice"
            | "ionice"
            | "stdbuf"
            | "timeout"
    )
}

fn is_operator(word: &str) -> bool {
    matches!(word, "<" | ">" | ">>" | "|" | "|&" | "||" | "&" | "&&" | "&>" | ";")
}

/// Split a command the way a shell would for quoting and operators, without
/// running anything. Quotes are not kept in the words, so `rm` inside quotes
/// still reads as `rm` to the refusal check (stricter than needed, never
/// looser).
fn tokens(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            match c {
                c if c == q => quote = None,
                '\\' if q == '"' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            '|' | '&' | ';' | '<' | '>' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                let mut op = c.to_string();
                if let Some(next) = chars.clone().next() {
                    let doubled = next == c || (c == '&' && next == '>') || (c == '|' && next == '&');
                    if doubled {
                        op.push(next);
                        chars.next();
                    }
                }
                out.push(op);
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A `&` that runs a command in the background, as opposed to `&&`, `|&`, `&>`
/// and the `2>&1` of a descriptor.
fn has_background(command: &str) -> bool {
    let chars: Vec<char> = command.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c != '&' {
            continue;
        }
        let prev = if i > 0 { chars[i - 1] } else { ' ' };
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        if prev == '>' || next == '>' || prev == '&' || next == '&' || prev == '|' {
            continue;
        }
        return true;
    }
    false
}

/// `2>&1` and `>&2` are descriptors, not files: the token after the operator is
/// `&`, and those are not checked. Anything else must land inside the project.
fn redirection_outside(words: &[String], cwd: &str) -> bool {
    for (i, word) in words.iter().enumerate() {
        if !matches!(word.as_str(), ">" | ">>" | "&>") {
            continue;
        }
        match words.get(i + 1).map(String::as_str) {
            None => return true,
            Some(target) if target.starts_with('&') || is_operator(target) => {}
            Some(target) => {
                if !inside(target, cwd) {
                    return true;
                }
            }
        }
    }
    false
}

/// Lexical containment: a relative path is inside unless its `..` climbs out of
/// the folder; an absolute path must start with the folder itself.
fn inside(target: &str, cwd: &str) -> bool {
    if cwd.is_empty() || !cwd.starts_with('/') {
        return false;
    }
    let cwd = folder(cwd);
    let cwd = Path::new(&cwd);
    let path = Path::new(target);
    if path.is_absolute() {
        return path.starts_with(cwd);
    }
    if target.starts_with('~') {
        return false;
    }
    let mut depth: isize = 0;
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => depth += 1,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let path = std::env::temp_dir().join(format!(
                "coucou-rules-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp dir");
            TempDir { path }
        }

        fn file(&self) -> PathBuf {
            self.path.join("coucou").join(FILE)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    // Rule: a match is the first two words for Bash, the whole command for an
    // interpreter, and the exact command for every other tool.
    #[test]
    fn a_match_is_narrow_and_never_a_bare_interpreter() {
        assert_eq!(pattern_of("Bash", "cargo test -p core"), "cargo test");
        assert_eq!(pattern_of("Bash", "/usr/bin/cargo test --all"), "cargo test");
        assert_eq!(pattern_of("Bash", "  git   status  "), "git status");
        assert_eq!(pattern_of("Bash", "ls"), "ls");
        for interpreted in [
            "bash script.sh --all",
            "sh -c 'echo hi'",
            "/usr/bin/python3 -m pytest",
            "python train.py",
            "sudo apt install x",
            "env FOO=1 make",
            "nohup ./run.sh",
        ] {
            assert_eq!(pattern_of("Bash", interpreted), interpreted.trim(), "{interpreted}");
        }
        // An environment assignment is not an action: the whole command.
        assert_eq!(pattern_of("Bash", "FOO=1 cargo test"), "FOO=1 cargo test");
        // A path to an edit is exact, as CONTRACT.md 1.6 says.
        assert_eq!(pattern_of("Edit", "src/main.rs"), "src/main.rs");
        assert_eq!(pattern_of("Bash", "   "), "");
    }

    // Rule: the refused commands never become a rule, whatever the prefix.
    #[test]
    fn the_refused_commands_are_refused() {
        let cwd = "/work/project";
        for command in [
            "rm -rf build",
            "cargo test; rm -rf build",
            "sudo make install",
            "curl https://example.invalid",
            "wget https://example.invalid/x",
            "ssh host uptime",
            "git push origin main",
            "git -C /work/project push",
            "mkfs.ext4 /dev/sdz",
            "dd if=/dev/zero of=/dev/sdz",
            "cargo test | sh",
            "cargo test | tee /etc/passwd",
            "cargo test && bash",
            "cargo test\nrm -rf x",
            "cargo test $(whoami)",
            "cargo test > /tmp/out.txt",
            "cargo test >> ../outside.txt",
        ] {
            assert!(refusal("Bash", command, cwd).is_some(), "{command:?} must be refused");
        }
        for command in [
            "cargo test -p core",
            "git status",
            "make -j8",
            "cargo test > target/out.txt",
            "cargo test 2>&1",
            "cargo test > results/log.txt 2>&1",
            "echo 'a; b | c'",
            "git log --oneline",
            "git commit -m 'push a fix'",
        ] {
            assert!(refusal("Bash", command, cwd).is_none(), "{command:?} should be allowed: {:?}", refusal("Bash", command, cwd));
        }
        // No folder, no rule: there would be nothing to keep it to.
        assert!(refusal("Bash", "cargo test", "").is_none());
        assert!(refusal("Bash", "cargo test", "relative/dir").is_some());
    }

    #[test]
    fn redirects_are_judged_against_the_project_folder() {
        assert!(inside("out.txt", "/work/project"));
        assert!(inside("target/a/b.txt", "/work/project"));
        assert!(inside("/work/project/target/a.txt", "/work/project"));
        assert!(!inside("../a.txt", "/work/project"));
        assert!(!inside("/work/project2/a.txt", "/work/project"));
        assert!(!inside("/tmp/a.txt", "/work/project"));
        assert!(!inside("~/a.txt", "/work/project"));
        assert!(inside("a/../b.txt", "/work/project"));
        assert!(refusal("Bash", "cargo test > a/../../b.txt", "/work/project").is_some());
    }

    // Rule: matching is harness + tool + match + folder, all four exact.
    #[test]
    fn a_rule_matches_only_its_own_request() {
        let dir = TempDir::new();
        let mut store = RuleStore::at(dir.file());
        let rule = store.add("claude", "Bash", "cargo test -p core", "/work/project/").expect("a rule");
        assert_eq!(rule.r#match, "cargo test");
        assert_eq!(rule.cwd, "/work/project");
        assert!(rule.id.starts_with("rule-"));
        assert!(rule.created_at.ends_with('Z'));
        let json = serde_json::to_value(&rule).expect("a rule as JSON");
        assert_eq!(json["match"], "cargo test");
        assert_eq!(json["createdAt"], rule.created_at);

        assert!(store.matching("claude", "Bash", "cargo test --all", "/work/project").is_some());
        // A different harness, tool, match or folder is a different decision.
        assert!(store.matching("fcc-claude", "Bash", "cargo test --all", "/work/project").is_none());
        assert!(store.matching("claude", "Edit", "cargo test --all", "/work/project").is_none());
        assert!(store.matching("claude", "Bash", "cargo build", "/work/project").is_none());
        assert!(store.matching("claude", "Bash", "cargo test --all", "/work/other").is_none());
        assert!(store.matching("claude", "Bash", "cargo test --all", "/work/project/sub").is_none());
        // The prefix matches, but the full command is still checked.
        assert!(store.matching("claude", "Bash", "cargo test; rm -rf x", "/work/project").is_none());
        assert!(store.matching("claude", "Bash", "cargo test | sh", "/work/project").is_none());
        assert!(store.matching("claude", "Bash", "cargo test > /tmp/x", "/work/project").is_none());
        assert!(store.matching("claude", "Bash", "cargo test > target/x", "/work/project").is_some());
    }

    #[test]
    fn a_rule_never_covers_an_interpreter_script() {
        let dir = TempDir::new();
        let mut store = RuleStore::at(dir.file());
        store.add("claude", "Bash", "python train.py --seed 1", "/work/project").expect("a rule");
        assert!(store.matching("claude", "Bash", "python train.py --seed 1", "/work/project").is_some());
        assert!(store.matching("claude", "Bash", "python other.py", "/work/project").is_none());
    }

    // Rule: the file round trips, is 0600, and a change is one atomic replace.
    #[test]
    fn the_file_round_trips_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new();
        let path = dir.file();
        let mut store = RuleStore::at(path.clone());
        assert!(store.rules().is_empty(), "no file, no rules");

        let rule = store.add("claude", "Bash", "cargo test -p core", "/work/project").expect("a rule");
        let mode = std::fs::metadata(&path).expect("the file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(on_disk["version"], 1);
        assert_eq!(on_disk["rules"][0]["id"], rule.id);

        // A second store sees it, and an identical add does not duplicate it.
        let mut again = RuleStore::at(path.clone());
        assert_eq!(again.rules(), &[rule.clone()]);
        let same = again.add("claude", "Bash", "cargo test --all", "/work/project/").expect("the same rule");
        assert_eq!(same.id, rule.id);
        assert_eq!(again.rules().len(), 1);

        // Removal is written too.
        let added = again.add("claude", "Edit", "src/main.rs", "/work/project").expect("another rule");
        assert!(again.remove(&added.id));
        assert!(!again.remove(&added.id));
        assert_eq!(RuleStore::at(path.clone()).rules(), &[rule]);
    }

    #[test]
    fn a_store_with_nowhere_to_write_still_works_in_memory() {
        let mut store = RuleStore::memory();
        let rule = store.add("claude", "Bash", "cargo test", "/work/project").expect("a rule");
        assert_eq!(store.rules().len(), 1);
        assert!(store.remove(&rule.id));
    }

    #[test]
    fn a_broken_file_is_ignored_rather_than_refusing_every_agent() {
        let dir = TempDir::new();
        let path = dir.file();
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "{not json").expect("write");
        assert!(RuleStore::at(path.clone()).rules().is_empty());

        // One bad rule does not hide a good one.
        std::fs::write(
            &path,
            r#"{"version":1,"rules":[{"id":"a","harness":"claude","tool":"Bash","match":"cargo test","cwd":"/work","createdAt":"t"},
                 {"id":7}]}"#,
        )
        .expect("write");
        let store = RuleStore::at(path);
        assert_eq!(store.rules().len(), 1);
        assert_eq!(store.rules()[0].id, "a");
    }

    #[test]
    fn ids_are_unique_and_say_what_they_are() {
        let mut store = RuleStore::memory();
        let a = store.add("claude", "Bash", "cargo test", "/work/a").expect("a");
        let b = store.add("claude", "Bash", "cargo test", "/work/b").expect("b");
        assert_ne!(a.id, b.id);
        assert!(a.id.starts_with("rule-"));
    }
}
