//! A harness's terminal screen, taken apart into the same shape a transcript
//! gives (`transcript.rs`): the conversation's items, what it is doing right
//! now, the draft in its input box and what its status lines say (model,
//! context, cost, mode). This is what a session on another machine, or a
//! harness whose files are not read, is shown from.
//!
//! Three screen layouts are known: Claude Code's (Claude Code and every wrapper
//! of it, with or without the user's own status lines), Codex's and OpenCode's.
//! Anything else gets its paragraphs, without the frame.

use serde_json::{json, Map, Value};

const ITEM_MAX: usize = 4000;

pub struct View {
    pub items: Vec<Value>,
    /// The task list the screen shows, in `transcript::tasks_value`'s shape, or null.
    pub tasks: Value,
    pub activity: Value,
    pub status: Value,
    pub draft: String,
}

pub fn parse(kind: &str, text: &str) -> View {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let (body, composer, footer) = match kind {
        "codex" => split_codex(&lines),
        "opencode" => split_opencode(&lines),
        _ => split_claude(&lines),
    };
    let mut status = Map::new();
    read_status(kind, footer, composer, &mut status);
    // Claude Code's task panel sits at the end of the body: taken out first.
    let (body, tasks) = if kind == "codex" || kind == "opencode" {
        (body.to_vec(), Value::Null)
    } else {
        task_panel(body)
    };
    let body = &body[..];
    let (items, activity) = match kind {
        "codex" => body_marked(body, &["›"], &["•"], "└"),
        "opencode" => body_opencode(body),
        _ => body_marked(body, &["❯", ">"], &["●", "⏺"], "⎿"),
    };
    let draft = composer
        .iter()
        .map(|line| line.trim_start_matches(['❯', '›', '┃', '>', ' ']).trim())
        .filter(|line| !line.is_empty() && !line.starts_with("Ask Codex") && !line.contains(" · "))
        .collect::<Vec<_>>()
        .join("\n");
    View {
        items,
        tasks,
        activity,
        status: Value::Object(status),
        draft,
    }
}

// ── Where the conversation ends and the frame begins ────────────────────────

fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    let marks = trimmed
        .chars()
        .filter(|c| matches!(c, '─' | '━' | '═' | '┄' | '┈' | '╌' | '▀' | '▄' | '-' | '_'))
        .count();
    trimmed.chars().count() >= 12 && marks * 10 >= trimmed.chars().count() * 7
}

/// Claude Code: the input box sits between the last two full rules; the status
/// lines (its own and the user's) are under it.
fn split_claude<'a>(lines: &'a [&'a str]) -> (&'a [&'a str], &'a [&'a str], &'a [&'a str]) {
    let solid = |line: &&str| is_rule(line) && line.trim_start().starts_with('─');
    let Some(close) = lines.iter().rposition(solid) else {
        return (lines, &[], &[]);
    };
    // The box is at most a few lines tall.
    let open = lines[..close]
        .iter()
        .rposition(solid)
        .filter(|open| close - open <= 12);
    match open {
        Some(open) => (&lines[..open], &lines[open + 1..close], &lines[close + 1..]),
        None => (&lines[..close], &[], &lines[close + 1..]),
    }
}

/// Codex: the input line starts with "›" near the bottom; its status under it.
fn split_codex<'a>(lines: &'a [&'a str]) -> (&'a [&'a str], &'a [&'a str], &'a [&'a str]) {
    let from = lines.len().saturating_sub(8);
    match lines[from..].iter().rposition(|line| line.starts_with('›')) {
        Some(at) => {
            let at = from + at;
            (&lines[..at], &lines[at..at + 1], &lines[at + 1..])
        }
        None => (lines, &[], &[]),
    }
}

/// OpenCode: the input box is a run of "┃" lines closed by a "╹▀▀" rule.
fn split_opencode<'a>(lines: &'a [&'a str]) -> (&'a [&'a str], &'a [&'a str], &'a [&'a str]) {
    let Some(close) = lines.iter().rposition(|line| line.trim_start().starts_with('╹')) else {
        return (lines, &[], &[]);
    };
    let mut open = close;
    while open > 0 && lines[open - 1].trim_start().starts_with('┃') {
        open -= 1;
    }
    (&lines[..open], &lines[open..close], &lines[close + 1..])
}

// ── The task panel ──────────────────────────────────────────────────────────

/// "26/28 tasks done · 2 in progress", then "◼ doing", "◻ to do", "✔ done" and
/// "… +23 tasks (done)". Returns the body without those lines, and the list.
fn task_panel<'a>(lines: &[&'a str]) -> (Vec<&'a str>, Value) {
    let mut rest = Vec::with_capacity(lines.len());
    let mut tasks: Vec<Value> = Vec::new();
    let (mut total, mut done, mut more) = (None, None, 0u64);
    for line in lines {
        let inner = line.trim_start();
        let indent = line.len() - inner.len();
        let mark = inner.chars().next().unwrap_or(' ');
        let after = inner[mark.len_utf8().min(inner.len())..].trim();
        if indent <= 6 && matches!(mark, '◼' | '◻' | '✔' | '☐' | '☒' | '☑') && !after.is_empty() {
            let status = match mark {
                '◼' => "active",
                '✔' | '☒' | '☑' => "done",
                _ => "pending",
            };
            tasks.push(json!({ "text": after, "status": status }));
            continue;
        }
        if indent <= 6 && inner.contains(" tasks done") {
            let counts = inner.split_whitespace().next().unwrap_or("");
            if let Some((a, b)) = counts.split_once('/') {
                if let (Ok(a), Ok(b)) = (a.parse::<u64>(), b.parse::<u64>()) {
                    done = Some(a);
                    total = Some(b);
                    continue;
                }
            }
        }
        if indent <= 6 && inner.starts_with("… +") && inner.contains(" task") {
            more = inner[inner.find('+').unwrap_or(0) + 1..]
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            continue;
        }
        rest.push(*line);
    }
    if tasks.is_empty() && total.is_none() {
        return (rest, Value::Null);
    }
    (rest, crate::transcript::tasks_value(&tasks, total, done, more))
}

// ── The status lines ────────────────────────────────────────────────────────

/// The number just before the first '%' after `label` (any label when empty).
fn percent_after(text: &str, label: &str) -> Option<f64> {
    let from = if label.is_empty() { 0 } else { text.find(label)? + label.len() };
    let rest = &text[from..];
    let at = rest.find('%')?;
    let digits: String = rest[..at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    digits.parse().ok()
}

fn word_after<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let rest = text[text.find(label)? + label.len()..].trim_start();
    let word = rest.split_whitespace().next()?;
    (!word.is_empty()).then_some(word)
}

fn read_status(kind: &str, footer: &[&str], composer: &[&str], out: &mut Map<String, Value>) {
    for line in footer.iter().chain(composer.iter()) {
        let line = line.trim().trim_start_matches('┃').trim();
        if line.is_empty() || is_rule(line) {
            continue;
        }
        if line.contains("CONTEXT") {
            if let Some(pct) = percent_after(line, "CONTEXT") {
                out.insert("contextPct".into(), json!(pct));
            }
            if let Some(of) = word_after(line, "% of") {
                out.insert("contextOf".into(), json!(of));
            }
            if let Some(pct) = percent_after(line, "CACHE") {
                out.insert("cachePct".into(), json!(pct));
            }
            if let Some(cost) = word_after(line, "SESSION") {
                out.insert("cost".into(), json!(cost));
            }
            for window in ["5H", "7D"] {
                if let Some(pct) = percent_after(line, window) {
                    out.insert("quotaPct".into(), json!(pct));
                    out.insert("quotaLabel".into(), json!(window.to_lowercase()));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("⏵⏵") {
            let mode = rest.split(['(', '·']).next().unwrap_or("").trim();
            if !mode.is_empty() {
                out.insert("mode".into(), json!(mode.trim_end_matches(" on")));
            }
            for part in line.split(" · ") {
                if let Some(count) = part.trim().strip_suffix(" shell").or_else(|| part.trim().strip_suffix(" shells")) {
                    if let Ok(n) = count.trim().parse::<u32>() {
                        out.insert("shells".into(), json!(n));
                    }
                }
            }
            if let Some(at) = line.find(" agent") {
                let count: String = line[..at].chars().rev().take_while(char::is_ascii_digit).collect();
                if let Ok(n) = count.chars().rev().collect::<String>().parse::<u32>() {
                    out.insert("agents".into(), json!(n));
                }
            }
            continue;
        }
        let parts: Vec<&str> = line.split(" · ").map(str::trim).collect();
        match kind {
            // "Build · DeepSeek V4 Flash 0731 SAIA (GWDG Chat AI)" in the box,
            // "~   33.5K (17%)  ctrl+p commands" under it.
            "opencode" => {
                if parts.len() == 2 && !out.contains_key("model") && !line.contains("ctrl+") {
                    out.insert("mode".into(), json!(parts[0]));
                    out.insert("model".into(), json!(parts[1]));
                } else if line.contains("%)") {
                    if let Some(pct) = percent_after(line, "") {
                        out.insert("contextPct".into(), json!(pct));
                    }
                }
            }
            // "GPT-6-Luna medium · ~/dir · title"
            "codex" => {
                if parts.len() >= 2 && !out.contains_key("model") && !line.contains("for shortcuts") {
                    out.insert("model".into(), json!(parts[0]));
                }
            }
            // "FCC LAB · provider/model · s:ab12cd34" (the user's line), when there.
            _ => {
                if parts.len() >= 2 && !out.contains_key("model") && parts.iter().any(|p| p.starts_with("s:")) {
                    out.insert("provider".into(), json!(parts[0]));
                    let model = parts[1].rsplit('/').next().unwrap_or(parts[1]);
                    out.insert("model".into(), json!(model));
                }
            }
        }
    }
}

// ── The conversation ────────────────────────────────────────────────────────

fn spinner(line: &str) -> Option<&str> {
    let mut chars = line.chars();
    let first = chars.next()?;
    if !matches!(first, '✻' | '✽' | '✶' | '✳' | '✢' | '·' | '*' | '✦' | '⠋' | '⠙' | '⠹' | '⠸' | '⠼' | '⠴' | '⠦' | '⠧' | '⠇' | '⠏') {
        return None;
    }
    let rest = chars.as_str();
    rest.starts_with(' ').then(|| rest.trim())
}

fn push_text(item: &mut Value, more: &str) {
    let text = item["text"].as_str().unwrap_or("").to_string();
    if text.chars().count() < ITEM_MAX {
        item["text"] = json!(if text.is_empty() { more.to_string() } else { format!("{text}\n{more}") });
    }
}

/// "Name(what)" at the start of a marked line is a tool call.
fn tool_call(text: &str) -> Option<(&str, &str)> {
    let open = text.find('(')?;
    let name = &text[..open];
    if name.is_empty()
        || name.len() > 40
        || !name.chars().next()?.is_ascii_uppercase()
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '-')
    {
        return None;
    }
    Some((name, text[open + 1..].trim_end_matches(['…', ' ']).trim_end_matches(')')))
}

/// Claude Code's and Codex's bodies: a mark in the first column opens an item,
/// indented lines continue it, a hanging mark under it is a result.
fn body_marked(lines: &[&str], user: &[&str], agent: &[&str], hang: &str) -> (Vec<Value>, Value) {
    let mut items: Vec<Value> = Vec::new();
    let mut activity = Value::Null;
    let mut in_detail = false;
    let mut blank = false;
    for line in lines {
        if line.trim().is_empty() {
            blank = true;
            in_detail = false;
            continue;
        }
        // A notice pushed to the right edge, cut by the pane's width.
        if line.len() - line.trim_start().len() > 60 || is_rule(line) {
            continue;
        }
        let was_blank = std::mem::take(&mut blank);
        if let Some(text) = spinner(line) {
            let done = !text.contains('…');
            activity = json!({ "text": text, "kind": if done { "done" } else { "working" } });
            continue;
        }
        activity = Value::Null;
        if let Some(rest) = user.iter().find_map(|mark| line.strip_prefix(mark)) {
            if rest.is_empty() || rest.starts_with(' ') {
                items.push(json!({ "kind": "user", "text": rest.trim() }));
                continue;
            }
        }
        if let Some(rest) = agent.iter().find_map(|mark| line.strip_prefix(mark)) {
            let rest = rest.trim();
            items.push(match tool_call(rest) {
                Some((name, what)) => json!({ "kind": "tool", "tool": name, "text": what,
                                              "result": "ok", "detail": [], "more": 0 }),
                None => json!({ "kind": "assistant", "text": rest }),
            });
            continue;
        }
        let inner = line.trim_start();
        if let Some(rest) = inner.strip_prefix(hang) {
            if let Some(last) = items.last_mut() {
                add_detail(last, rest.trim());
                in_detail = true;
            }
            continue;
        }
        let indented = line.starts_with("  ");
        match items.last_mut() {
            Some(last) if in_detail && indented => add_detail(last, inner),
            // "Ran 1 shell command", "Read 2 files": tool calls the screen folded.
            Some(_) if indented && was_blank && folded(inner) => {
                items.push(json!({ "kind": "tool", "tool": "", "text": inner,
                                   "result": "ok", "detail": [], "more": 0 }));
            }
            Some(last) if indented && last["kind"] != "tool" => {
                if was_blank {
                    push_text(last, "");
                }
                push_text(last, inner);
            }
            Some(last) if indented => add_detail(last, inner),
            // The top of the screen cuts an item in two: what is left of it.
            _ => items.push(json!({ "kind": "assistant", "text": inner, "cut": true })),
        }
    }
    (items, activity)
}

fn folded(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or("");
    matches!(first, "Ran" | "Read" | "Searched" | "Edited" | "Wrote" | "Listed" | "Fetched" | "Updated" | "Created")
        && text.chars().count() < 80
        && text.chars().any(|c| c.is_ascii_digit())
}

fn add_detail(item: &mut Value, line: &str) {
    if line.is_empty() {
        return;
    }
    let failed = line.starts_with("Error") || line.contains("error:");
    if !item["detail"].is_array() {
        item["detail"] = json!([]);
    }
    let detail = item["detail"].as_array_mut().expect("just set");
    if detail.len() < 3 {
        detail.push(json!(line));
    } else {
        item["more"] = json!(item["more"].as_u64().unwrap_or(0) + 1);
    }
    if failed && item["kind"] == "tool" {
        item["result"] = json!("error");
    }
}

/// OpenCode: blocks set in from the left, a blank line between them.
fn body_opencode(lines: &[&str]) -> (Vec<Value>, Value) {
    let mut items: Vec<Value> = Vec::new();
    let mut open = false;
    for line in lines {
        let inner = line.trim();
        if inner.is_empty() || is_rule(inner) {
            open = false;
            continue;
        }
        if let Some(rest) = inner.strip_prefix('┃') {
            // A boxed block in the body is what the user sent.
            let rest = rest.trim();
            if rest.is_empty() {
                continue;
            }
            match items.last_mut() {
                Some(last) if open && last["kind"] == "user" => push_text(last, rest),
                _ => items.push(json!({ "kind": "user", "text": rest })),
            }
            open = true;
            continue;
        }
        if let Some(rest) = inner.strip_prefix('↳').or_else(|| inner.strip_prefix('+')) {
            items.push(json!({ "kind": "tool", "tool": "", "text": rest.trim(),
                               "result": "ok", "detail": [], "more": 0 }));
            open = false;
            continue;
        }
        // "Build · DeepSeek V4 Flash 0731 · 20.4s · 71.9 tok/s" closes a turn.
        if inner.matches(" · ").count() >= 2 && inner.chars().count() < 90 && !open {
            items.push(json!({ "kind": "note", "text": inner }));
            continue;
        }
        match items.last_mut() {
            Some(last) if open && last["kind"] == "assistant" => push_text(last, inner),
            _ => items.push(json!({ "kind": "assistant", "text": inner })),
        }
        open = true;
    }
    (items, Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = "\
● Migration applied. Now update schema.sql to match:

  Searched for 1 pattern

● Bash(cargo test -p core)
  ⎿  running 12 tests
     test a ... ok
     test b ... ok
     test c ... ok

❯ /model
  ⎿  Set model to Other Gateway

❯ How is it going?

✻ Compacting conversation… (5m 32s)
                                                                                                    aut
────────────────────────────────────────────────────────────
❯ half typed
────────────────────────────────────────────────────────────
  FCC LAB  ·  custom_9d43/deepseek-v4.1-flash  ·  s:ab12cd34
  ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄
  ⚡ LOW MEDIUM HIGH XHIGH MAX
  CONTEXT ▰▰▰▱▱▱ 27% of 1M   │   CACHE ▱▱▱ 0%   │   SESSION $12.50
  “A quote.”  — Planck
  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt · ← 1 agent";

    #[test]
    fn claude_screen_comes_apart() {
        let view = parse("claude", CLAUDE);
        let kinds: Vec<&str> = view.items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["assistant", "tool", "tool", "user", "user"]);
        assert_eq!(view.items[1]["text"], "Searched for 1 pattern");
        assert_eq!(view.items[2]["tool"], "Bash");
        assert_eq!(view.items[2]["text"], "cargo test -p core");
        assert_eq!(view.items[2]["detail"].as_array().unwrap().len(), 3);
        assert_eq!(view.items[2]["more"], 1);
        assert_eq!(view.items[3]["text"], "/model");
        assert_eq!(view.items[3]["detail"][0], "Set model to Other Gateway");
        assert_eq!(view.activity["kind"], "working");
        assert_eq!(view.activity["text"], "Compacting conversation… (5m 32s)");
        assert_eq!(view.draft, "half typed");
        assert_eq!(view.status["provider"], "FCC LAB");
        assert_eq!(view.status["model"], "deepseek-v4.1-flash");
        assert_eq!(view.status["contextPct"], 27.0);
        assert_eq!(view.status["contextOf"], "1M");
        assert_eq!(view.status["cachePct"], 0.0);
        assert_eq!(view.status["cost"], "$12.50");
        assert_eq!(view.status["mode"], "bypass permissions");
        assert_eq!(view.status["agents"], 1);
        assert!(!serde_json::to_string(&view.items).unwrap().contains("Planck"));
        assert!(view.tasks.is_null());
    }

    #[test]
    fn the_task_panel_is_a_part_not_text() {
        let view = parse("claude", "● Working on it.\n\n✻ Whirlpooling… (3m 4s · ↓ 20.3k tokens)\n\n  26/28 tasks done · 2 in progress\n  ◼ Track B: acoustic background\n  ◻ Validate the deck\n  ✔ Build on Otter\n  … +23 tasks (done)\n\n────────────────\n❯\n────────────────\n  ⏵⏵ bypass permissions on · ← 9 agents · 1 shell · ctrl+t to hide tasks · ↓ to manage");
        assert_eq!(view.items.len(), 1);
        assert_eq!(view.activity["text"], "Whirlpooling… (3m 4s · ↓ 20.3k tokens)");
        assert_eq!(view.tasks["total"], 28);
        assert_eq!(view.tasks["done"], 26);
        assert_eq!(view.tasks["more"], 23);
        assert_eq!(view.tasks["items"][0], json!({ "text": "Track B: acoustic background", "status": "active" }));
        assert_eq!(view.tasks["items"].as_array().unwrap().len(), 3);
        assert_eq!(view.status["agents"], 9);
        assert_eq!(view.status["shells"], 1);
        assert_eq!(view.status["mode"], "bypass permissions");
    }

    #[test]
    fn a_finished_turn_and_a_quota() {
        let view = parse("claude", "● Done.\n\n✻ Crunched for 2s · done\n\n──────────────\n❯\n──────────────\n  Anthropic  ·  claude-opus-5-5  ·  s:44\n  CONTEXT ▰ 17% of 1M   │   7D ▰ 44% ↻5d1h\n  ⏵⏵ auto mode on (shift+tab to cycle)");
        assert_eq!(view.activity["kind"], "done");
        assert_eq!(view.status["quotaPct"], 44.0);
        assert_eq!(view.status["quotaLabel"], "7d");
        assert_eq!(view.status["mode"], "auto mode");
        assert_eq!(view.draft, "");
    }

    #[test]
    fn codex_and_opencode() {
        let view = parse("codex", "› Draw it\n\n• Ran ls\n  └ a.png\n\n• Here it is.\n\n  Worked for 5m\n\n› Ask Codex to do anything\n\n  GPT-6-Luna medium · ~/x · Title\n  ← for agents · ? for shortcuts");
        let kinds: Vec<&str> = view.items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds[..3], ["user", "assistant", "assistant"]);
        assert_eq!(view.items[1]["detail"][0], "a.png");
        assert_eq!(view.status["model"], "GPT-6-Luna medium");
        assert_eq!(view.draft, "");

        let view = parse("opencode", "     First line\n     second line\n\n     Build · DeepSeek V4 · 20.4s · 71.9 tok/s\n\n     ↳ Shell finished · ls\n\n     + 1 thought\n\n  ┃\n  ┃  Build · DeepSeek V4 SAIA\n  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀\n  ~      33.5K (17%)  ctrl+p commands");
        let kinds: Vec<&str> = view.items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["assistant", "note", "tool", "tool"]);
        assert_eq!(view.items[0]["text"], "First line\nsecond line");
        assert_eq!(view.status["model"], "DeepSeek V4 SAIA");
        assert_eq!(view.status["mode"], "Build");
        assert_eq!(view.status["contextPct"], 17.0);
    }
}
