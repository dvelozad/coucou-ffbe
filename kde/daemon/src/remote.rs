//! A session's transcript on another machine: the end of the harness's file,
//! fetched over ssh to the same machine herdr reaches (its saved profile's
//! target). Read-only: one fixed command that finds the file by the session's
//! id and prints its tail. Answers are kept for a few seconds, a machine that
//! does not answer is left alone for a while, and the connection is shared.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::process::Command;

const KEEP: Duration = Duration::from_secs(10);
const BACK_OFF: Duration = Duration::from_secs(90);
const LIMIT: Duration = Duration::from_secs(10);
const TAIL_BYTES: u32 = 600_000;

#[derive(Default)]
struct Memory {
    /// session id -> (when, text)
    texts: HashMap<String, (Instant, Option<String>)>,
    /// ssh target -> when it last failed
    failed: HashMap<String, Instant>,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Memory) -> T) -> T {
    let mut guard = MEMORY.lock().unwrap_or_else(|poison| poison.into_inner());
    f(guard.get_or_insert_with(Memory::default))
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 100 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A target ssh takes as a host, never as an option.
fn safe_target(target: &str) -> bool {
    !target.is_empty()
        && !target.starts_with('-')
        && target.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@' | ':'))
}

/// The command run there: the newest file named after the session, its tail.
pub fn script(native_id: &str) -> String {
    format!(
        "f=$(ls -t \"$HOME\"/.claude/projects/*/{id}.jsonl \"$HOME\"/.claude-fcc/projects/*/{id}.jsonl \
         \"$HOME\"/.claude-omni/projects/*/{id}.jsonl 2>/dev/null | head -n 1); \
         [ -n \"$f\" ] && tail -c {bytes} \"$f\"",
        id = native_id,
        bytes = TAIL_BYTES
    )
}

/// The tail of a Claude transcript on `target`, or None (not found, unreachable).
pub async fn claude_tail(target: &str, session: &str, native_id: &str) -> Option<String> {
    if !safe_id(native_id) || !safe_target(target) {
        return None;
    }
    let now = Instant::now();
    let known = with(|m| {
        if m.failed.get(target).is_some_and(|at| now.duration_since(*at) < BACK_OFF) {
            return Some(None);
        }
        m.texts
            .get(session)
            .filter(|(at, _)| now.duration_since(*at) < KEEP)
            .map(|(_, text)| text.clone())
    });
    if let Some(answer) = known {
        return answer;
    }
    let control = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| format!("{}/coucou-ssh-%C", dir.to_string_lossy()))
        .unwrap_or_else(|| "/tmp/coucou-ssh-%C".into());
    let child = Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ControlMaster=auto"])
        .args(["-o", &format!("ControlPath={control}"), "-o", "ControlPersist=180", "-T"])
        .arg("--")
        .arg(target)
        .arg(script(native_id))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(LIMIT, child).await;
    let text = match out {
        // 255 is ssh's own failure; anything else is the command's answer.
        Ok(Ok(output)) if output.status.code() != Some(255) => {
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            (!text.trim().is_empty()).then_some(text)
        }
        _ => {
            with(|m| m.failed.insert(target.to_string(), Instant::now()));
            None
        }
    };
    with(|m| {
        m.texts.retain(|_, (at, _)| now.duration_since(*at) < Duration::from_secs(120));
        m.texts.insert(session.to_string(), (Instant::now(), text.clone()));
    });
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_and_hosts() {
        assert!(safe_id("0b1c-22_a"));
        assert!(!safe_id("a;rm -rf"));
        assert!(!safe_id("../x"));
        assert!(safe_target("user@192.0.2.7"));
        assert!(safe_target("labhost"));
        assert!(!safe_target("-oProxyCommand=x"));
        assert!(!safe_target("a b"));
        assert!(script("abc-1").contains("/.claude/projects/*/abc-1.jsonl"));
    }
}
