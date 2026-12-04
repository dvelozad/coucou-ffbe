//! A session's conversation, read from the harness's own transcript and cut
//! down to what its terminal shows: what the user asked, what the agent said,
//! each tool call as one line with the head of its result. Thinking, side
//! chains, reminders and other machinery are left out. Read-only; the text is
//! returned to the caller and never logged.
//!
//! Claude Code's format only for now (Claude Code and the wrappers that share
//! its files); other harnesses answer "none" and the UI shows the screen.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// How much of the end of a transcript is read.
const TAIL: u64 = 900 * 1024;
const TEXT_MAX: usize = 6000;
const LINE_MAX: usize = 220;

/// Where Claude Code and its wrappers keep transcripts.
pub fn roots(home: &Path) -> Vec<PathBuf> {
    [".claude/projects", ".claude-fcc/projects", ".claude-omni/projects"]
        .iter()
        .map(|dir| home.join(dir))
        .collect()
}

/// `<root>/<project>/<id>.jsonl`, the most recently written when several exist.
pub fn find(roots: &[PathBuf], native_id: &str) -> Option<PathBuf> {
    if native_id.is_empty()
        || !native_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let name = format!("{native_id}.jsonl");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for root in roots {
        let Ok(projects) = fs::read_dir(root) else {
            continue;
        };
        for project in projects.flatten() {
            let candidate = project.path().join(&name);
            let Ok(meta) = fs::metadata(&candidate) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map_or(true, |(at, _)| modified > *at) {
                best = Some((modified, candidate));
            }
        }
    }
    best.map(|(_, path)| path)
}

pub fn none() -> Value {
    json!({ "source": "none", "items": [] })
}

/// What a conversation holds besides its lines: the task list the agent keeps
/// and the sub-agents it started. They are shown as parts of the page, not as
/// lines of text.
#[derive(Default)]
struct Parts {
    /// The latest whole list (TodoWrite), or the tasks made one by one.
    tasks: Vec<Value>,
    agents: Vec<Value>,
}

fn status_word(raw: &str) -> &'static str {
    match raw {
        "completed" | "done" => "done",
        "in_progress" | "active" => "active",
        "deleted" | "cancelled" => "gone",
        _ => "pending",
    }
}

/// `{ items: [{text, status}], done, total, more }` from a list of tasks.
pub fn tasks_value(tasks: &[Value], total: Option<u64>, done: Option<u64>, more: u64) -> Value {
    let shown: Vec<&Value> = tasks.iter().filter(|t| t["status"] != "gone").collect();
    let finished = shown.iter().filter(|t| t["status"] == "done").count() as u64;
    json!({
        "items": shown,
        "done": done.unwrap_or(finished + more),
        "total": total.unwrap_or(shown.len() as u64 + more),
        "more": more,
    })
}

/// The last `limit` items of the conversation in `path`.
pub fn read(path: &Path, limit: usize, cwd: Option<&str>) -> Value {
    match tail(path) {
        Some(text) => read_text(&text, limit, cwd),
        None => none(),
    }
}

/// The same, from text already in hand (the tail of a file on another machine:
/// its first line may be cut, and is then not JSON and skipped).
pub fn read_text(text: &str, limit: usize, cwd: Option<&str>) -> Value {
    let mut items: Vec<Value> = Vec::new();
    let mut parts = Parts::default();
    for line in text.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let at = entry.get("timestamp").and_then(Value::as_str).unwrap_or("");
        match entry.get("type").and_then(Value::as_str) {
            Some("user") => user(&entry, at, &mut items, &mut parts),
            Some("assistant") => assistant(&entry, at, cwd, &mut items, &mut parts),
            Some("system")
                if entry.get("subtype").and_then(Value::as_str) == Some("compact_boundary") =>
            {
                items.push(json!({ "kind": "note", "at": at, "text": "Conversation compacted" }));
            }
            _ => {}
        }
    }
    let skip = items.len().saturating_sub(limit.max(1));
    let items: Vec<Value> = items
        .into_iter()
        .skip(skip)
        .map(|mut item| {
            if let Some(map) = item.as_object_mut() {
                map.remove("toolId");
                map.remove("agentIx");
            }
            item
        })
        .collect();
    let mut out = json!({ "source": "transcript", "items": items, "agents": parts.agents });
    if !parts.tasks.is_empty() {
        out["tasks"] = tasks_value(&parts.tasks, None, None, 0);
    }
    out
}

fn tail(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let from = size.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if from > 0 {
        // The first line is cut: drop it.
        let cut = text.find('\n').map_or(text.len(), |at| at + 1);
        text.drain(..cut);
    }
    Some(text)
}

fn user(entry: &Value, at: &str, items: &mut Vec<Value>, parts: &mut Parts) {
    if entry.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return;
    }
    if entry.get("isCompactSummary").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let content = entry.pointer("/message/content");
    match content {
        Some(Value::String(text)) => said(text, at, items),
        Some(Value::Array(blocks)) => {
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            said(text, at, items);
                        }
                    }
                    Some("tool_result") => result(block, items, parts),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// What the user typed, without the wrappers the harness adds around it.
fn said(raw: &str, at: &str, items: &mut Vec<Value>) {
    if let Some(name) = between(raw, "<command-name>", "</command-name>") {
        let args = between(raw, "<command-args>", "</command-args>").unwrap_or_default();
        let text = format!("{} {}", name.trim(), args.trim());
        items.push(json!({ "kind": "user", "at": at, "text": text.trim() }));
        return;
    }
    let text = strip_blocks(raw, "<system-reminder>", "</system-reminder>");
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if text.starts_with("[Request interrupted") {
        items.push(json!({ "kind": "note", "at": at, "text": "Interrupted" }));
        return;
    }
    if text.starts_with('<') || text.starts_with("Caveat: The messages below") {
        // Local command output, task notifications and the like.
        return;
    }
    items.push(json!({ "kind": "user", "at": at, "text": clip(text, TEXT_MAX) }));
}

fn assistant(entry: &Value, at: &str, cwd: Option<&str>, items: &mut Vec<Value>, parts: &mut Parts) {
    let Some(blocks) = entry.pointer("/message/content").and_then(Value::as_array) else {
        return;
    };
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = block.get("text").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty() {
                    items.push(json!({ "kind": "assistant", "at": at, "text": clip(text, TEXT_MAX) }));
                }
            }
            Some("tool_use") => {
                let name = block.get("name").and_then(Value::as_str).unwrap_or("Tool");
                let empty = Map::new();
                let input = block.get("input").and_then(Value::as_object).unwrap_or(&empty);
                let id = block.get("id").and_then(Value::as_str).unwrap_or("");
                if component(name, input, id, at, cwd, items, parts) {
                    continue;
                }
                items.push(json!({
                    "kind": "tool", "at": at, "tool": name,
                    "text": argument(name, input, cwd),
                    "result": "running", "detail": [], "more": 0,
                    "toolId": block.get("id").and_then(Value::as_str).unwrap_or(""),
                }));
            }
            _ => {}
        }
    }
}

/// Tool calls that are parts of the page rather than lines: the task list, a
/// question to the user, a plan, an edit (shown as its diff), a sub-agent.
/// True when the call was taken care of here.
fn component(
    name: &str,
    input: &Map<String, Value>,
    id: &str,
    at: &str,
    cwd: Option<&str>,
    items: &mut Vec<Value>,
    parts: &mut Parts,
) -> bool {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("");
    match name {
        "TodoWrite" => {
            parts.tasks = input
                .get("todos")
                .and_then(Value::as_array)
                .map(|todos| {
                    todos
                        .iter()
                        .map(|todo| {
                            let status = status_word(todo["status"].as_str().unwrap_or(""));
                            let words = if status == "active" { todo["activeForm"].as_str() } else { None }
                                .or(todo["content"].as_str())
                                .unwrap_or("");
                            json!({ "text": clip(words, 240), "status": status })
                        })
                        .collect()
                })
                .unwrap_or_default();
            true
        }
        "TaskCreate" => {
            let words = if text("subject").is_empty() { text("description") } else { text("subject") };
            parts.tasks.push(json!({ "text": clip(words, 240), "status": "pending" }));
            true
        }
        "TaskUpdate" => {
            // Tasks are numbered in the order they were made.
            let index = input
                .get("taskId")
                .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
                .and_then(|id| id.trim_start_matches('#').parse::<usize>().ok());
            if let Some(task) = index.and_then(|n| n.checked_sub(1)).and_then(|n| parts.tasks.get_mut(n)) {
                if !text("status").is_empty() {
                    task["status"] = json!(status_word(text("status")));
                }
                if !text("subject").is_empty() {
                    task["text"] = json!(clip(text("subject"), 240));
                }
            }
            true
        }
        "TaskList" | "TaskGet" => true,
        "AskUserQuestion" => {
            let questions: Vec<Value> = input
                .get("questions")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|q| {
                            json!({
                                "header": q["header"].as_str().unwrap_or(""),
                                "question": clip(q["question"].as_str().unwrap_or(""), 600),
                                "options": q["options"].as_array().map(|options| {
                                    options.iter().map(|o| clip(o["label"].as_str().unwrap_or(""), 120)).collect::<Vec<_>>()
                                }).unwrap_or_default(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            items.push(json!({ "kind": "question", "at": at, "text": "", "questions": questions,
                               "answer": "", "result": "running", "toolId": id }));
            true
        }
        "ExitPlanMode" => {
            items.push(json!({ "kind": "plan", "at": at, "text": clip(text("plan"), TEXT_MAX),
                               "result": "running", "toolId": id }));
            true
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let mut pairs: Vec<(String, String)> = Vec::new();
            match name {
                "Write" => pairs.push((String::new(), text("content").to_string())),
                "MultiEdit" => {
                    for edit in input.get("edits").and_then(Value::as_array).into_iter().flatten() {
                        pairs.push((
                            edit["old_string"].as_str().unwrap_or("").to_string(),
                            edit["new_string"].as_str().unwrap_or("").to_string(),
                        ));
                    }
                }
                "NotebookEdit" => pairs.push((String::new(), text("new_source").to_string())),
                _ => pairs.push((text("old_string").to_string(), text("new_string").to_string())),
            }
            let (mut added, mut removed, mut lines) = (0u64, 0u64, Vec::new());
            for (old, new) in &pairs {
                let (a, d) = diff(old, new, &mut lines);
                added += a;
                removed += d;
            }
            let hidden = (added + removed).saturating_sub(lines.len() as u64);
            items.push(json!({
                "kind": "tool", "at": at, "tool": name, "text": argument(name, input, cwd),
                "result": "running", "detail": [], "more": 0, "toolId": id,
                "diff": { "added": added, "removed": removed, "lines": lines, "more": hidden,
                          "created": name == "Write" },
            }));
            true
        }
        "Agent" | "Task" => {
            parts.agents.push(json!({
                "name": clip(text("description"), 120),
                "type": text("subagent_type"),
                "state": "running",
                "background": input.get("run_in_background").and_then(Value::as_bool) == Some(true),
            }));
            items.push(json!({
                "kind": "tool", "at": at, "tool": name, "text": argument(name, input, cwd),
                "result": "running", "detail": [], "more": 0, "toolId": id,
                "agentIx": parts.agents.len() - 1,
            }));
            true
        }
        _ => false,
    }
}

/// The changed lines between two texts, without what they share at both ends:
/// (added, removed), and up to eight of them pushed onto `lines`.
fn diff(old: &str, new: &str, lines: &mut Vec<Value>) -> (u64, u64) {
    let a: Vec<&str> = if old.is_empty() { Vec::new() } else { old.lines().collect() };
    let b: Vec<&str> = if new.is_empty() { Vec::new() } else { new.lines().collect() };
    let mut head = 0;
    while head < a.len() && head < b.len() && a[head] == b[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head && tail < b.len() - head && a[a.len() - 1 - tail] == b[b.len() - 1 - tail] {
        tail += 1;
    }
    let gone = &a[head..a.len() - tail];
    let come = &b[head..b.len() - tail];
    for (sign, group) in [("-", gone), ("+", come)] {
        for line in group.iter().take(4) {
            if lines.len() < 8 {
                lines.push(json!({ "sign": sign, "text": clip(line, LINE_MAX) }));
            }
        }
    }
    (come.len() as u64, gone.len() as u64)
}

/// The one thing a tool call is about, as the terminal shows it in brackets.
fn argument(name: &str, input: &Map<String, Value>, cwd: Option<&str>) -> String {
    let get = |key: &str| input.get(key).and_then(Value::as_str);
    let text = match name {
        "Bash" => get("command"),
        "Read" | "Edit" | "Write" | "NotebookEdit" => get("file_path").or(get("notebook_path")),
        "Grep" | "Glob" => get("pattern"),
        "Agent" | "Task" => get("description"),
        "WebFetch" => get("url"),
        "WebSearch" | "ToolSearch" => get("query"),
        "Skill" => get("skill"),
        _ => None,
    }
    .or_else(|| input.values().find_map(Value::as_str))
    .unwrap_or("");
    let text = match cwd {
        Some(dir) if !dir.is_empty() => text
            .strip_prefix(dir)
            .map(|rest| rest.trim_start_matches('/'))
            .filter(|rest| !rest.is_empty())
            .unwrap_or(text),
        _ => text,
    };
    clip(text.lines().next().unwrap_or("").trim(), 300)
}

/// A tool's result goes onto the call it answers: the first lines and a count.
fn result(block: &Value, items: &mut [Value], parts: &mut Parts) {
    let id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
    let Some(item) = items
        .iter_mut()
        .rev()
        .find(|item| item.get("toolId").and_then(Value::as_str) == Some(id) && !id.is_empty())
    else {
        return;
    };
    let text = match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    };
    let text = strip_blocks(&text, "<system-reminder>", "</system-reminder>");
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
    item["result"] = json!(if failed { "error" } else { "ok" });
    if let Some(agent) = item["agentIx"].as_u64().and_then(|ix| parts.agents.get_mut(ix as usize)) {
        // A background agent answers at once and goes on working.
        if agent["background"] != true {
            agent["state"] = json!(if failed { "error" } else { "done" });
        }
    }
    match item["kind"].as_str() {
        Some("question") => {
            // "User has answered your questions: "Q"="A", …" (or a refusal).
            item["answer"] = json!(clip(text.trim(), 600));
            return;
        }
        Some("plan") => return,
        _ => {}
    }
    // An edit is shown as its diff; what the tool said back adds nothing.
    if item.get("diff").is_some() && !failed {
        return;
    }
    item["detail"] = json!(lines.iter().take(3).map(|line| clip(line.trim_end(), LINE_MAX)).collect::<Vec<_>>());
    item["more"] = json!(lines.len().saturating_sub(3));
}

fn between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(text[start..end].to_string())
}

fn strip_blocks(text: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        match rest[start..].find(close) {
            Some(end) => rest = &rest[start + end + close.len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("coucou-transcript-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("proj")).unwrap();
        dir
    }

    #[test]
    fn keeps_what_the_terminal_shows() {
        let root = scratch("shape");
        let lines = [
            r#"{"type":"user","timestamp":"t1","message":{"content":"Run the tests <system-reminder>hidden</system-reminder>"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}"#,
            r#"{"type":"assistant","timestamp":"t2","message":{"content":[{"type":"thinking","thinking":"secret"},{"type":"text","text":"Running them."},{"type":"tool_use","id":"a1","name":"Bash","input":{"command":"cargo test\n--all","description":"x"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a1","content":"l1\n\nl2\nl3\nl4\nl5"}]}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"side"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a2","name":"Read","input":{"file_path":"/w/src/main.rs"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a2","is_error":true,"content":[{"type":"text","text":"No such file"}]}]}}"#,
            r#"{"type":"user","message":{"content":"<command-name>/compact</command-name><command-args></command-args>"}}"#,
            r#"{"type":"user","message":{"content":"<local-command-stdout>x</local-command-stdout>"}}"#,
            "not json",
        ];
        let path = root.join("proj/abc-1.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        assert_eq!(find(&[root.clone()], "abc-1"), Some(path.clone()));
        assert_eq!(find(&[root.clone()], "../abc-1"), None);

        let out = read(&path, 50, Some("/w"));
        let items = out["items"].as_array().unwrap();
        let kinds: Vec<&str> = items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["user", "assistant", "tool", "tool", "user"]);
        assert_eq!(items[0]["text"], "Run the tests");
        assert_eq!(items[2]["text"], "cargo test");
        assert_eq!(items[2]["result"], "ok");
        assert_eq!(items[2]["detail"], json!(["l1", "l2", "l3"]));
        assert_eq!(items[2]["more"], 2);
        assert!(items[2].get("toolId").is_none());
        assert_eq!(items[3]["text"], "src/main.rs");
        assert_eq!(items[3]["result"], "error");
        assert_eq!(items[4]["text"], "/compact");
        assert!(!out.to_string().contains("secret"));

        assert_eq!(read(&path, 2, None)["items"].as_array().unwrap().len(), 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn components_are_parts_not_lines() {
        let root = scratch("parts");
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"TodoWrite","input":{"todos":[{"content":"Build","status":"completed","activeForm":"Building"},{"content":"Test","status":"in_progress","activeForm":"Testing it"},{"content":"Ship","status":"pending","activeForm":"Shipping"}]}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"Todos have been modified"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"e1","name":"Edit","input":{"file_path":"/w/a.rs","old_string":"fn a() {\n    1\n}","new_string":"fn a() {\n    2\n    3\n}"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"e1","content":"The file has been updated"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"q1","name":"AskUserQuestion","input":{"questions":[{"question":"Which?","header":"Pick","options":[{"label":"A","description":"x"},{"label":"B","description":"y"}]}]}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"q1","content":"User has answered: \"Which?\"=\"A\""}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"p1","name":"ExitPlanMode","input":{"plan":"1. do it"}},{"type":"tool_use","id":"g1","name":"Agent","input":{"description":"Read the docs","subagent_type":"Explore","prompt":"…"}},{"type":"tool_use","id":"g2","name":"Agent","input":{"description":"Long job","run_in_background":true}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"g1","content":"found"},{"type":"tool_result","tool_use_id":"g2","content":"started"}]}}"#,
        ];
        let path = root.join("proj/parts.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        let out = read(&path, 50, Some("/w"));
        let items = out["items"].as_array().unwrap();
        let kinds: Vec<&str> = items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["tool", "question", "plan", "tool", "tool"]);
        assert_eq!(out["tasks"]["total"], 3);
        assert_eq!(out["tasks"]["done"], 1);
        assert_eq!(out["tasks"]["items"][1], json!({ "text": "Testing it", "status": "active" }));
        let diff = &items[0]["diff"];
        assert_eq!((diff["added"].as_u64(), diff["removed"].as_u64()), (Some(2), Some(1)));
        assert_eq!(diff["lines"], json!([{ "sign": "-", "text": "    1" }, { "sign": "+", "text": "    2" }, { "sign": "+", "text": "    3" }]));
        assert_eq!(items[0]["detail"], json!([]));
        assert_eq!(items[1]["questions"][0]["options"], json!(["A", "B"]));
        assert!(items[1]["answer"].as_str().unwrap().contains("=\"A\""));
        assert_eq!(items[2]["text"], "1. do it");
        assert_eq!(out["agents"][0], json!({ "name": "Read the docs", "type": "Explore", "state": "done", "background": false }));
        assert_eq!(out["agents"][1]["state"], "running");
        assert!(items[3].get("agentIx").is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_file_is_none() {
        assert_eq!(read(Path::new("/nonexistent/x.jsonl"), 10, None)["source"], "none");
    }
}
