//! One harness turn in print mode: `claude -p` and the two variants, run the
//! way upstream's `claude_code.rs` runs the plain one.
//!
//! A variant is Claude Code with another config directory (`harnesses.toml`),
//! so the command is taken from the registry and `CLAUDE_CONFIG_DIR` is set to
//! the entry's own directory: the wrapper and the hooks then agree on which
//! account is answering. The run is kept apart from the user's sessions exactly
//! as upstream keeps its relay apart: no settings sources, no MCP servers, no
//! session persistence, no slash commands, and an empty working folder.
//!
//! `--output-format json` has no incremental stream, so the whole answer is one
//! Delta. That is the format upstream already parses; inventing `stream-json`
//! flags for a wrapper would be a guess.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use coucou_core::chat::Chat;

use crate::chat::attach::{self, Attachment};
use crate::chat::models::HarnessTarget;

/// The chat may search the web; a file read gets no web at all, as upstream's
/// relay does.
const TIMEOUT: Duration = Duration::from_secs(180);

#[allow(clippy::too_many_arguments)]
pub async fn run(
    target: &HarnessTarget,
    chat: &Chat,
    text: &str,
    attachments: &[Attachment],
    model: &str,
    persona: &str,
    workdir: &Path,
    on_delta: &mut (dyn FnMut(String) + Send),
) -> Result<String, String> {
    let binary = target
        .launch
        .first()
        .ok_or_else(|| "not installed".to_string())?;
    let exe = coucou_core::platform::cli_candidates(binary)
        .into_iter()
        .next()
        .ok_or_else(|| "not installed".to_string())?;

    std::fs::create_dir_all(workdir).map_err(|e| e.kind().to_string())?;

    // The history in this provider's own plain form; commit only once the run
    // really answered, so a failed turn is not part of the next prompt.
    let turn = chat.begin(&format!("harness:{}", target.id));
    let prompt = attach::harness_prompt(&turn.history, text, attachments);
    let plain = attach::plain(text, attachments);
    let web = attachments.is_empty();
    let system = system_prompt(web, persona);
    let tools: &[&str] = if web { &["WebSearch", "WebFetch"] } else { &["Read"] };

    let mut cmd = tokio::process::Command::new(&exe);
    cmd.arg("-p")
        .arg("--output-format")
        .arg("json")
        .arg("--system-prompt")
        .arg(&system)
        .arg("--tools")
        .arg(tools.join(","))
        .arg("--allowedTools")
        .arg(tools.join(","));
    if !model.is_empty() {
        cmd.arg("--model").arg(model);
    }
    for dir in attach::add_dirs(attachments) {
        cmd.arg("--add-dir").arg(dir);
    }
    for flag in ["--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--disable-slash-commands"] {
        cmd.arg(flag);
    }
    cmd.current_dir(workdir)
        .env("CLAUDE_CONFIG_DIR", &target.dir)
        .env("NO_COLOR", "1")
        .env_remove("CLAUDECODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // An npm install is a `#!/usr/bin/env node` script: its own folder first on
    // PATH so it finds its Node, as upstream does.
    if let Some(dir) = exe.parent() {
        let mut dirs = vec![dir.to_path_buf()];
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        if let Ok(joined) = std::env::join_paths(dirs) {
            cmd.env("PATH", joined);
        }
    }
    coucou_core::platform::no_console(cmd.as_std_mut());

    let mut child = cmd.spawn().map_err(|_| "could not start the harness".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .await
            .map_err(|_| "the harness did not read its prompt".to_string())?;
    }
    let output = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| "the harness took too long to answer".to_string())?
        .map_err(|_| "the harness ended without an answer".to_string())?;

    let answer = parse(&output.stdout)?;
    chat.commit(
        &turn,
        json!({ "role": "user", "content": plain }),
        json!({ "role": "assistant", "content": answer }),
        &plain,
        &answer,
    );
    on_delta(answer.clone());
    Ok(answer)
}

/// The value of `--system-prompt`: upstream's prompt, then the user's persona.
/// A print-mode run is a fresh process every turn, so the persona rides on the
/// flag every time; the harness has no other way to take one.
fn system_prompt(web: bool, persona: &str) -> String {
    let base = coucou_core::chat::system_prompt(web);
    match persona.trim() {
        "" => base,
        persona => format!("{base}\n\n{persona}"),
    }
}

/// The text of `--output-format json`, or why there is none. The last JSON
/// object wins: some wrappers print a line before it.
fn parse(stdout: &[u8]) -> Result<String, String> {
    let text = String::from_utf8_lossy(stdout);
    let value = serde_json::from_str::<Value>(text.trim())
        .ok()
        .filter(Value::is_object)
        .or_else(|| {
            let start = text.rfind("\n{")?;
            serde_json::from_str::<Value>(text[start + 1..].trim()).ok()
        })
        .ok_or_else(|| "the harness gave no answer".to_string())?;
    let result = value.get("result").and_then(Value::as_str).unwrap_or("").trim();
    if value.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
        let why = if result.is_empty() { "the harness could not answer".to_string() } else { result.to_string() };
        // Never the whole stderr: it can carry the prompt or a path.
        return Err(why);
    }
    if result.is_empty() {
        return Err("the harness gave no answer".to_string());
    }
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persona_is_appended_to_the_system_prompt_and_nothing_is_added_without_one() {
        let plain = system_prompt(true, "");
        assert_eq!(plain, coucou_core::chat::system_prompt(true));
        assert_eq!(system_prompt(true, "   \n"), plain, "whitespace is not a persona");
        let with = system_prompt(true, "Answer in French.\nBe brief.");
        assert!(with.starts_with(&plain));
        assert!(with.ends_with("\n\nAnswer in French.\nBe brief."));
    }
}
