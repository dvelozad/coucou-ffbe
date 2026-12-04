//! Codex's conversation, from its own session file (`~/.codex/sessions/…/
//! rollout-…-<id>.jsonl`), in the shape `transcript.rs` gives for Claude Code:
//! what was asked, what it said, each command with the head of its output, its
//! plan as a task list, a question it asked. Reasoning and the harness's own
//! messages are left out.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const TAIL: u64 = 1500 * 1024;
const TEXT_MAX: usize = 6000;

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// `<root>/YYYY/MM/DD/rollout-<time>-<id>.jsonl`.
pub fn find(root: &Path, native_id: &str) -> Option<PathBuf> {
    if native_id.is_empty() || !native_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let tail = format!("-{native_id}.jsonl");
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 3 {
                    stack.push((path, depth + 1));
                }
            } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(&tail)) {
                return Some(path);
            }
        }
    }
    None
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// The shell command inside Codex's `exec` script (`tools.exec_command({cmd:"…"})`).
fn command(script: &str) -> String {
    for key in ["cmd:", "\"cmd\":", "command:"] {
        if let Some(at) = script.find(key) {
            let rest = script[at + key.len()..].trim_start();
            let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else {
                continue;
            };
            let mut out = String::new();
            let mut chars = rest[1..].chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some('n') => out.push(' '),
                        Some(other) => out.push(other),
                        None => break,
                    },
                    c if c == quote => return out,
                    c => out.push(c),
                }
            }
            return out;
        }
    }
    script.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim().to_string()
}

fn status_word(raw: &str) -> &'static str {
    match raw {
        "completed" | "done" => "done",
        "in_progress" | "active" => "active",
        _ => "pending",
    }
}

pub fn read(path: &Path, limit: usize) -> Value {
    let Some(text) = tail(path) else {
        return crate::transcript::none();
    };
    let mut items: Vec<Value> = Vec::new();
    let mut tasks: Vec<Value> = Vec::new();
    let mut context: Option<f64> = None;
    for line in text.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let at = entry.get("timestamp").and_then(Value::as_str).unwrap_or("");
        let payload = &entry["payload"];
        let kind = payload["type"].as_str().unwrap_or("");
        match entry["type"].as_str() {
            Some("compacted") => items.push(json!({ "kind": "note", "at": at, "text": "Conversation compacted" })),
            Some("event_msg") => match kind {
                "turn_aborted" => items.push(json!({ "kind": "note", "at": at, "text": "Interrupted" })),
                "token_count" => {
                    let used = payload.pointer("/info/last_token_usage/total_tokens").and_then(Value::as_f64);
                    let window = payload.pointer("/info/model_context_window").and_then(Value::as_f64);
                    if let (Some(used), Some(window)) = (used, window) {
                        if window > 0.0 {
                            context = Some((used / window * 100.0).clamp(0.0, 100.0).round());
                        }
                    }
                }
                _ => {}
            },
            Some("response_item") => match kind {
                "message" => {
                    let text = text_of(&payload["content"]);
                    let text = text.trim();
                    match payload["role"].as_str() {
                        // The harness wraps its own notes in tags; the user's words are plain.
                        Some("user") if !text.is_empty() && !text.starts_with('<') => {
                            items.push(json!({ "kind": "user", "at": at, "text": clip(text, TEXT_MAX) }));
                        }
                        Some("assistant") if !text.is_empty() => {
                            items.push(json!({ "kind": "assistant", "at": at, "text": clip(text, TEXT_MAX) }));
                        }
                        _ => {}
                    }
                }
                "custom_tool_call" | "function_call" | "local_shell_call" => {
                    let name = payload["name"].as_str().unwrap_or("");
                    let id = payload["call_id"].as_str().unwrap_or("");
                    let arguments: Value = payload["arguments"]
                        .as_str()
                        .and_then(|raw| serde_json::from_str(raw).ok())
                        .unwrap_or(Value::Null);
                    match name {
                        "update_plan" => {
                            tasks = arguments["plan"]
                                .as_array()
                                .map(|plan| {
                                    plan.iter()
                                        .map(|step| json!({
                                            "text": clip(step["step"].as_str().unwrap_or(""), 240),
                                            "status": status_word(step["status"].as_str().unwrap_or("")),
                                        }))
                                        .collect()
                                })
                                .unwrap_or_default();
                        }
                        // Waiting on something it started: not a line.
                        "wait" | "sleep" => {}
                        name if name.starts_with("request_user_input") => {
                            let questions: Vec<Value> = arguments["questions"]
                                .as_array()
                                .map(|list| {
                                    list.iter()
                                        .map(|q| json!({
                                            "header": q["title"].as_str().unwrap_or(""),
                                            "question": clip(q["question"].as_str().or(q["title"].as_str()).unwrap_or(""), 600),
                                            "options": q["options"].as_array().map(|options| options.iter().map(|o| {
                                                clip(o.as_str().or(o["label"].as_str()).unwrap_or(""), 120)
                                            }).collect::<Vec<_>>()).unwrap_or_default(),
                                        }))
                                        .collect()
                                })
                                .unwrap_or_default();
                            items.push(json!({ "kind": "question", "at": at, "text": "", "questions": questions,
                                               "answer": "", "result": "running", "toolId": id }));
                        }
                        _ => {
                            let (tool, what) = if name == "exec" || name == "shell" || kind == "local_shell_call" {
                                ("Shell", command(payload["input"].as_str().or(payload["arguments"].as_str()).unwrap_or("")))
                            } else {
                                let first = arguments
                                    .as_object()
                                    .and_then(|map| map.values().find_map(Value::as_str))
                                    .unwrap_or("");
                                (name, first.to_string())
                            };
                            items.push(json!({ "kind": "tool", "at": at, "tool": tool, "text": clip(what.trim(), 300),
                                               "result": "running", "detail": [], "more": 0, "toolId": id }));
                        }
                    }
                }
                "custom_tool_call_output" | "function_call_output" | "local_shell_call_output" => {
                    let id = payload["call_id"].as_str().unwrap_or("");
                    let Some(item) = items
                        .iter_mut()
                        .rev()
                        .find(|item| !id.is_empty() && item["toolId"].as_str() == Some(id))
                    else {
                        continue;
                    };
                    let out = text_of(&payload["output"]);
                    // "Script completed / Wall time … / Output:" is the harness, not the command.
                    let out = out.split_once("Output:\n").map_or(out.as_str(), |(_, rest)| rest);
                    if item["kind"] == "question" {
                        item["answer"] = json!(clip(out.trim(), 600));
                        item["result"] = json!("ok");
                        continue;
                    }
                    let lines: Vec<&str> = out.lines().filter(|line| !line.trim().is_empty()).collect();
                    let failed = out.contains("exited with code") && !out.contains("exited with code 0");
                    item["result"] = json!(if failed { "error" } else { "ok" });
                    item["detail"] = json!(lines.iter().take(3).map(|line| clip(line.trim_end(), 220)).collect::<Vec<_>>());
                    item["more"] = json!(lines.len().saturating_sub(3));
                }
                _ => {}
            },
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
    let mut out = json!({ "source": "transcript", "items": items, "agents": [] });
    if !tasks.is_empty() {
        out["tasks"] = crate::transcript::tasks_value(&tasks, None, None, 0);
    }
    if let Some(pct) = context {
        out["contextPct"] = json!(pct);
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
        let cut = text.find('\n').map_or(text.len(), |at| at + 1);
        text.drain(..cut);
    }
    Some(text)
}

/// OpenCode's task list for a session, from its own database, read-only.
pub async fn opencode_tasks(home: &Path, native_id: &str) -> Option<Value> {
    if native_id.is_empty() || !native_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let db = home.join(".local/share/opencode/opencode.db");
    if !db.is_file() {
        return None;
    }
    let query = format!("select content, status from todo where session_id = '{native_id}' order by position");
    let child = tokio::process::Command::new("sqlite3")
        .args(["-readonly", "-json"])
        .arg(&db)
        .arg(query)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(std::time::Duration::from_secs(4), child).await.ok()?.ok()?;
    let rows: Vec<Value> = serde_json::from_slice(&output.stdout).ok()?;
    if rows.is_empty() {
        return None;
    }
    let tasks: Vec<Value> = rows
        .iter()
        .map(|row| json!({
            "text": clip(row["content"].as_str().unwrap_or(""), 240),
            "status": status_word(row["status"].as_str().unwrap_or("")),
        }))
        .collect();
    Some(crate::transcript::tasks_value(&tasks, None, None, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rollout_reads_as_a_conversation() {
        let root = std::env::temp_dir().join(format!("coucou-codex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("2026/11/22")).unwrap();
        let lines = [
            r#"{"type":"session_meta","payload":{"id":"abc"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"You are Codex"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Draw the sheet"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"reasoning","encrypted_content":"zzz"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"update_plan","call_id":"p","arguments":"{\"plan\":[{\"step\":\"Look\",\"status\":\"completed\"},{\"step\":\"Draw\",\"status\":\"in_progress\"}]}"}}"#,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c1","input":"const r = await tools.exec_command({cmd:\"ls -la && pwd\"});"}}"#,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"c1","output":[{"type":"input_text","text":"Script completed\nWall time 0.2 seconds\nOutput:\n"},{"type":"input_text","text":"a.png\nb.png\nc.png\nd.png\n"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"wait","call_id":"w","arguments":"{}"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"request_user_input_async","call_id":"q","arguments":"{\"questions\":[{\"title\":\"Two extra images\",\"options\":[\"Add\",\"Skip\"]}]}"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Here it is."}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":50000},"model_context_window":200000}}}"#,
            r#"{"type":"event_msg","payload":{"type":"turn_aborted","reason":"interrupted"}}"#,
        ];
        let path = root.join("2026/11/22/rollout-2026-11-22T10-00-00-abc-1.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        assert_eq!(find(&root, "abc-1"), Some(path.clone()));
        assert_eq!(find(&root, "../x"), None);
        let out = read(&path, 50);
        let kinds: Vec<&str> = out["items"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["user", "tool", "question", "assistant", "note"]);
        assert_eq!(out["items"][1]["tool"], "Shell");
        assert_eq!(out["items"][1]["text"], "ls -la && pwd");
        assert_eq!(out["items"][1]["detail"], json!(["a.png", "b.png", "c.png"]));
        assert_eq!(out["items"][1]["more"], 1);
        assert_eq!(out["items"][2]["questions"][0]["options"], json!(["Add", "Skip"]));
        assert_eq!(out["tasks"]["total"], 2);
        assert_eq!(out["tasks"]["items"][1]["status"], "active");
        assert_eq!(out["contextPct"], 25.0);
        assert!(!out.to_string().contains("zzz"));
        let _ = fs::remove_dir_all(root);
    }
}
