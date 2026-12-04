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

/// The last `limit` items of the conversation in `path`.
pub fn read(path: &Path, limit: usize, cwd: Option<&str>) -> Value {
    let Some(text) = tail(path) else {
        return none();
    };
    let mut items: Vec<Value> = Vec::new();
    for line in text.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let at = entry.get("timestamp").and_then(Value::as_str).unwrap_or("");
        match entry.get("type").and_then(Value::as_str) {
            Some("user") => user(&entry, at, &mut items),
            Some("assistant") => assistant(&entry, at, cwd, &mut items),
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
            }
            item
        })
        .collect();
    json!({ "source": "transcript", "items": items })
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

fn user(entry: &Value, at: &str, items: &mut Vec<Value>) {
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
                    Some("tool_result") => result(block, items),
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

fn assistant(entry: &Value, at: &str, cwd: Option<&str>, items: &mut Vec<Value>) {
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
fn result(block: &Value, items: &mut [Value]) {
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
    fn a_missing_file_is_none() {
        assert_eq!(read(Path::new("/nonexistent/x.jsonl"), 10, None)["source"], "none");
    }
}
