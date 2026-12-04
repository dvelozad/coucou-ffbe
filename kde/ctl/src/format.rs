//! Turning the daemon's JSON into the lines a person reads. Pure: every
//! function takes a `serde_json::Value` and returns a `String`, so the shapes
//! are tested without a bus (kde/ctl/src/format.rs, tests at the bottom).
//!
//! One line per fact, columns aligned, no colour and no locale: the same bytes
//! on every machine, which is also what makes the output testable.

use serde_json::Value;

use crate::client::BUS_NAME;

const MAX_TITLE: usize = 60;
const MAX_CELL: usize = 36;
const ITEMS_SHOWN: usize = 5;

/// `coucouctl status`.
pub fn status_text(status: &Value) -> String {
    let version = text(status, "version");
    let contract = text(status, "contract");
    let machines = status.pointer("/herdr/machines").and_then(Value::as_array).map_or(0, Vec::len);
    // The daemon answers null while it does not know: then nothing is claimed.
    let connected = status.pointer("/herdr/connected").and_then(Value::as_bool);
    let relay = status.pointer("/relay/listening").and_then(Value::as_bool).unwrap_or(false);
    let presenters = status.get("presenters").and_then(Value::as_u64).unwrap_or(0);
    let hex = status.pointer("/hex/running").and_then(Value::as_bool);
    let version = if version.is_empty() { "?" } else { version };
    let contract = if contract.is_empty() { "?" } else { contract };
    let mut lines = vec![
        format!("Coucou {version} (contract {contract}) on {BUS_NAME}"),
        format!(
            "herdr{} · {machines} machine{}",
            match connected { Some(true) => " connected", Some(false) => " not connected", None => "" },
            plural(machines as u64)
        ),
        format!(
            "relay {} · {presenters} presenter{}",
            if relay { "listening" } else { "not listening" },
            plural(presenters)
        ),
    ];
    if let Some(running) = hex {
        lines.push(format!("hex {}", if running { "running" } else { "not running" }));
    }
    lines.join("\n")
}

/// `coucouctl sessions`: a table, waiting sessions first.
pub fn sessions_text(snapshot: &Value) -> String {
    let sessions = snapshot.get("sessions").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    if sessions.is_empty() {
        return "No sessions.".to_string();
    }
    let mut rows: Vec<Row> = sessions.iter().map(row_of).collect();
    rows.sort_by(|a, b| {
        state_order(&a.state)
            .cmp(&state_order(&b.state))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    let id_width = width(rows.iter().map(|row| row.id.as_str()), "ID", MAX_CELL);
    let machine_width = width(rows.iter().map(|row| row.machine.as_str()), "MACHINE", 14);
    let harness_width = width(rows.iter().map(|row| row.harness.as_str()), "HARNESS", 14);
    let project_width = width(rows.iter().map(|row| row.project.as_str()), "PROJECT", 16);
    let mut out = String::new();
    out.push_str(&format!(
        "{:<id_width$}  {:<machine_width$}  {:<9}  {:<harness_width$}  {:<project_width$}  {}\n",
        "ID", "MACHINE", "STATE", "HARNESS", "PROJECT", "TITLE"
    ));
    for row in &rows {
        out.push_str(&format!(
            "{:<id_width$}  {:<machine_width$}  {:<9}  {:<harness_width$}  {:<project_width$}  {}\n",
            truncate(&row.id, id_width),
            truncate(&row.machine, machine_width),
            row.state,
            truncate(&row.harness, harness_width),
            truncate(&row.project, project_width),
            row.title,
        ));
    }
    let waiting = rows.iter().filter(|row| row.blocked).count();
    out.push_str(&format!(
        "\n{} session{} · {waiting} waiting\n",
        rows.len(),
        plural(rows.len() as u64)
    ));
    out
}

/// `coucouctl sessions --json`: the Session array as the daemon sent it.
pub fn sessions_json(snapshot: &Value) -> String {
    let empty = Value::Array(Vec::new());
    let sessions = snapshot.get("sessions").unwrap_or(&empty);
    serde_json::to_string_pretty(sessions).unwrap_or_else(|_| "[]".to_string())
}

/// `coucouctl usage`.
pub fn usage_text(snapshot: &Value) -> String {
    let plans = snapshot.get("plans").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut out = Vec::new();
    for plan in plans {
        let windows = plan.get("windows").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        if windows.is_empty() {
            continue;
        }
        let label = text(plan, "label");
        let label = if label.is_empty() { text(plan, "id") } else { label };
        let mut header = format!("{label} · {}", dash(text(plan, "source")));
        if plan.get("stale").and_then(Value::as_bool) == Some(true) {
            header.push_str(" · stale");
        }
        if !text(plan, "asOf").is_empty() {
            header.push_str(&format!(" · as of {}", text(plan, "asOf")));
        }
        out.push(header);
        for window in windows {
            let mut line = format!(
                "  {:<3}  {:>5}",
                truncate(text(window, "label"), 3),
                percent(window.get("usedPct"))
            );
            if !text(window, "resetsAt").is_empty() {
                line.push_str(&format!("  resets {}", text(window, "resetsAt")));
            }
            out.push(line);
        }
    }
    if out.is_empty() {
        "No plan usage is known (no local source has reported any).".to_string()
    } else {
        out.join("\n")
    }
}

/// `coucouctl lab`.
pub fn lab_text(snapshot: &Value) -> String {
    let reachable = snapshot.get("reachable").and_then(Value::as_bool).unwrap_or(false);
    let as_of = text(snapshot, "asOf");
    let mut lines = vec![if reachable {
        format!("Mission Control: reachable{}", if as_of.is_empty() { String::new() } else { format!(" · as of {as_of}") })
    } else {
        format!(
            "Mission Control: unreachable{}",
            if as_of.is_empty() { " · no answer yet".to_string() } else { format!(" · last as of {as_of}") }
        )
    }];
    let mut any = false;
    if let Some(mail) = snapshot.get("mail") {
        any = true;
        let unread = mail.get("unread").and_then(Value::as_i64);
        lines.push(format!(
            "mail: {}",
            unread.map_or_else(|| "unread count unknown".to_string(), |n| format!("{n} unread"))
        ));
        push_items(&mut lines, mail.get("items"), |item| {
            let from = text(item, "from");
            let subject = text(item, "subject");
            format!("{from} — {subject}")
        });
    }
    if let Some(calendar) = snapshot.get("calendar") {
        any = true;
        push_section(&mut lines, "calendar", calendar, |item| {
            let start = text(item, "start");
            let end = text(item, "end");
            let mut line = text(item, "title").to_string();
            if !start.is_empty() {
                line.push_str(&format!(" · {start}"));
                if !end.is_empty() {
                    line.push_str(&format!("–{end}"));
                }
            }
            if !text(item, "where").is_empty() {
                line.push_str(&format!(" · {}", text(item, "where")));
            }
            line
        });
    }
    if let Some(jobs) = snapshot.get("jobs") {
        any = true;
        let clusters = jobs.get("clusters").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        if clusters.is_empty() {
            lines.push("jobs:".to_string());
        } else {
            lines.push(format!("jobs ({} cluster{}):", clusters.len(), plural(clusters.len() as u64)));
            for cluster in clusters.iter().take(ITEMS_SHOWN) {
                lines.push(format!(
                    "  {}: {} · {} · ok={}",
                    text(cluster, "cluster"),
                    count_text(cluster.get("running"), "running"),
                    count_text(cluster.get("pending"), "pending"),
                    match cluster.get("ok").and_then(Value::as_bool) {
                        Some(true) => "true",
                        Some(false) => "false",
                        None => "?",
                    }
                ));
            }
        }
        push_items(&mut lines, jobs.get("items"), |item| {
            let mut line = text(item, "name").to_string();
            for key in ["cluster", "state", "elapsed"] {
                if !text(item, key).is_empty() {
                    line.push_str(&format!(" · {}", text(item, key)));
                }
            }
            line
        });
    }
    if let Some(goals) = snapshot.get("goals") {
        any = true;
        push_section(&mut lines, "goals", goals, |item| {
            let mut line = text(item, "title").to_string();
            let done = item.get("done").and_then(Value::as_i64);
            let total = item.get("total").and_then(Value::as_i64);
            if let (Some(done), Some(total)) = (done, total) {
                line.push_str(&format!(" · {done}/{total}"));
            }
            if !text(item, "current").is_empty() || !text(item, "ideal").is_empty() {
                line.push_str(&format!(" · {} → {}", text(item, "current"), text(item, "ideal")));
            }
            line
        });
    }
    if let Some(deadlines) = snapshot.get("deadlines") {
        any = true;
        push_section(&mut lines, "deadlines", deadlines, |item| {
            let mut line = text(item, "title").to_string();
            if !text(item, "due").is_empty() {
                line.push_str(&format!(" · due {}", text(item, "due")));
            }
            if !text(item, "dueLabel").is_empty() {
                line.push_str(&format!(" ({})", text(item, "dueLabel")));
            }
            line
        });
    }
    if !any {
        lines.push("No section is served.".to_string());
    }
    lines.join("\n")
}

/// `coucouctl rules`.
pub fn rules_text(rules: &Value) -> String {
    let rules = rules.as_array().map(Vec::as_slice).unwrap_or(&[]);
    if rules.is_empty() {
        return "No allow rules.".to_string();
    }
    let mut lines = Vec::new();
    for rule in rules {
        let mut line = format!(
            "{}\t{}/{}\t{:?}",
            text(rule, "id"),
            text(rule, "harness"),
            text(rule, "tool"),
            text(rule, "match")
        );
        if !text(rule, "cwd").is_empty() {
            line.push_str(&format!("\t{}", text(rule, "cwd")));
        }
        if !text(rule, "createdAt").is_empty() {
            line.push_str(&format!("\t{}", text(rule, "createdAt")));
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// `coucouctl transcript <session>`.
pub fn transcript_text(transcript: &Value) -> String {
    if text(transcript, "source") == "none" {
        return "No transcript is available here; the session's screen is the only view.".to_string();
    }
    let items = transcript.get("items").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut lines = Vec::new();
    for item in items {
        match text(item, "kind") {
            "user" => lines.push(format!("you: {}", text(item, "text"))),
            "assistant" => lines.push(format!("agent: {}", text(item, "text"))),
            "tool" => {
                let tool = text(item, "tool");
                let result = text(item, "result");
                let text_ = text(item, "text");
                let mut line = if text_.is_empty() {
                    format!("tool {tool}")
                } else {
                    format!("tool {tool}: {text_}")
                };
                if !result.is_empty() {
                    line.push_str(&format!(" [{result}]"));
                }
                lines.push(line);
                for detail in item.get("detail").and_then(Value::as_array).into_iter().flatten() {
                    if let Some(detail) = detail.as_str() {
                        lines.push(format!("    {detail}"));
                    }
                }
            }
            "plan" => lines.push(format!("plan: {}", text(item, "text"))),
            "note" => lines.push(format!("note: {}", text(item, "text"))),
            "question" => {
                let questions = item.get("questions").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                for question in questions {
                    let header = text(question, "header");
                    let body = text(question, "question");
                    lines.push(if header.is_empty() {
                        format!("question: {body}")
                    } else {
                        format!("question [{header}]: {body}")
                    });
                }
                if !text(item, "answer").is_empty() {
                    lines.push(format!("answer: {}", text(item, "answer")));
                }
            }
            _ => {}
        }
    }
    if let Some(activity) = transcript.get("activity").filter(|value| value.is_object()) {
        if !text(activity, "text").is_empty() {
            lines.push(format!("now: {}", text(activity, "text")));
        }
    }
    let status = transcript.get("status").filter(|value| value.is_object());
    if let Some(status) = status {
        let mut chips = Vec::new();
        for key in ["provider", "model", "mode", "cost"] {
            if !text(status, key).is_empty() {
                chips.push(text(status, key).to_string());
            }
        }
        if let Some(context) = status.get("contextPct").and_then(Value::as_f64) {
            chips.push(format!("context {}", percent(Some(&Value::from(context)))));
        }
        if let Some(quota) = status.get("quotaPct").and_then(Value::as_f64) {
            let label = text(status, "quotaLabel");
            chips.push(format!(
                "quota {}{}",
                percent(Some(&Value::from(quota))),
                if label.is_empty() { String::new() } else { format!(" ({label})") }
            ));
        }
        if !chips.is_empty() {
            lines.push(format!("status: {}", chips.join(" · ")));
        }
    }
    if lines.is_empty() {
        "The transcript is empty.".to_string()
    } else {
        lines.join("\n")
    }
}

/// `coucouctl drop`, before the method it needs exists.
pub fn selected_text(files: usize) -> String {
    format!("{} file{} selected.", files, if files == 1 { "" } else { "s" })
}

struct Row {
    id: String,
    machine: String,
    state: String,
    harness: String,
    project: String,
    title: String,
    blocked: bool,
}

fn row_of(session: &Value) -> Row {
    let state = text(session, "state").to_string();
    let project = text(session, "project");
    let title = match text(session, "title") {
        "" => match project {
            "" => "(untitled)".to_string(),
            project => project.to_string(),
        },
        title => one_line(title, MAX_TITLE),
    };
    Row {
        id: one_line(text(session, "id"), MAX_CELL),
        machine: dash(text(session, "machine")).to_string(),
        blocked: state == "blocked",
        state,
        harness: dash(text(session, "harness")).to_string(),
        project: dash(project).to_string(),
        title,
    }
}

fn state_order(state: &str) -> u8 {
    match state {
        "blocked" => 0,
        "error" => 1,
        "working" => 2,
        "done" => 3,
        "idle" => 4,
        "gone" => 5,
        _ => 6,
    }
}

fn width<'a>(values: impl Iterator<Item = &'a str>, header: &'a str, cap: usize) -> usize {
    values.chain(std::iter::once(header)).map(|value| value.chars().count()).max().unwrap_or(0).min(cap).max(header.len())
}

fn plural(n: u64) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn dash(value: &str) -> &str {
    if value.is_empty() {
        "-"
    } else {
        value
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn count_text(value: Option<&Value>, label: &str) -> String {
    match value.and_then(Value::as_i64) {
        Some(n) => format!("{n} {label}"),
        None => format!("{label} ?"),
    }
}

fn push_section(lines: &mut Vec<String>, name: &str, section: &Value, row: impl Fn(&Value) -> String) {
    let count = section.get("items").and_then(Value::as_array).map_or(0, Vec::len);
    lines.push(format!("{name}: {count} item{}", plural(count as u64)));
    push_items(lines, section.get("items"), row);
}

fn push_items(lines: &mut Vec<String>, items: Option<&Value>, row: impl Fn(&Value) -> String) {
    let items = items.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    for item in items.iter().take(ITEMS_SHOWN) {
        lines.push(format!("  {}", row(item)));
    }
    if items.len() > ITEMS_SHOWN {
        lines.push(format!("  … and {} more", items.len() - ITEMS_SHOWN));
    }
}

/// "41%" or "12.5%" from any JSON number; "?" otherwise.
fn percent(value: Option<&Value>) -> String {
    match value.and_then(Value::as_f64) {
        Some(pct) if pct.fract() == 0.0 => format!("{pct:.0}%"),
        Some(pct) => format!("{pct:.1}%"),
        None => "?".to_string(),
    }
}

/// One line of at most `max` characters; control characters and runs of
/// whitespace become one space, so a title cannot wrap or forge a line.
pub fn one_line(raw: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in raw.chars() {
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            space = true;
            continue;
        }
        if c == ' ' || c == '\t' {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
        if out.chars().count() >= max {
            break;
        }
    }
    out.trim().to_string()
}

/// `one_line`, cut to `max` characters with an ellipsis when longer.
fn truncate(raw: &str, max: usize) -> String {
    let line = one_line(raw, max + 1);
    if line.chars().count() > max {
        let mut cut = line.chars().take(max.saturating_sub(1)).collect::<String>();
        cut.push('…');
        cut
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session(id: &str, state: &str, title: &str, project: &str, harness: &str) -> Value {
        json!({
            "id": id, "machine": "local", "harness": harness, "kind": harness,
            "state": state, "title": title, "project": project, "lastActivity": "2026-12-04T19:29:58Z"
        })
    }

    #[test]
    fn status_is_a_few_lines_and_defaults_are_honest() {
        let status = json!({
            "version": "0.1.0", "contract": "1.7",
            "herdr": { "connected": true, "machines": [{"id":"local"}, {"id":"pckr258"}] },
            "relay": { "listening": true }, "presenters": 1, "hex": { "running": false }
        });
        let text = status_text(&status);
        assert!(text.starts_with("Coucou 0.1.0 (contract 1.7) on org.coucou.Daemon\n"));
        assert!(text.contains("herdr connected · 2 machines"));
        assert!(text.contains("relay listening · 1 presenter\n"));
        assert!(text.ends_with("hex not running"));
        let empty = status_text(&json!({}));
        assert!(empty.contains("Coucou ? (contract ?)"));
        assert!(empty.contains("herdr · 0 machines"));
    }

    #[test]
    fn sessions_are_waiting_first_and_aligned() {
        let snapshot = json!({ "sessions": [
            session("local/codex/b", "working", "Second", "side", "codex"),
            session("local/claude/a", "blocked", "First", "coucou", "claude"),
            session("local/claude/c", "done", "Third", "coucou", "claude")
        ]});
        let text = sessions_text(&snapshot);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("ID"));
        assert!(lines[1].contains("local/claude/a") && lines[1].contains("blocked"));
        assert!(lines[2].contains("local/codex/b"));
        assert!(text.contains("3 sessions · 1 waiting"));
        assert_eq!(sessions_text(&json!({ "sessions": [] })), "No sessions.");
    }

    #[test]
    fn a_title_cannot_wrap_or_forge_a_row() {
        let snapshot = json!({ "sessions": [
            session("local/claude/a", "idle", "one\ntwo\tthree", "", "claude")
        ]});
        let text = sessions_text(&snapshot);
        assert!(text.contains("one two three"));
        assert!(!text.contains("one\ntwo\tthree"));
        // No project and no title: the row still says something.
        let bare = json!({ "sessions": [{ "id": "x", "state": "idle" }] });
        assert!(sessions_text(&bare).contains("(untitled)"));
    }

    #[test]
    fn sessions_json_is_the_daemons_array() {
        let snapshot = json!({ "sessions": [session("a", "idle", "T", "P", "claude")], "pending": [] });
        let json: Value = serde_json::from_str(&sessions_json(&snapshot)).expect("JSON");
        assert_eq!(json.as_array().map(Vec::len), Some(1));
        assert_eq!(json[0]["id"], "a");
    }

    #[test]
    fn usage_names_each_window_and_marks_stale_numbers() {
        let snapshot = json!({ "plans": [
            { "id": "claude", "label": "Claude", "source": "statusline", "stale": true,
              "asOf": "2026-12-04T14:02:10Z",
              "windows": [
                { "label": "5h", "usedPct": 41, "resetsAt": "2026-12-04T19:00:00Z" },
                { "label": "7d", "usedPct": 12.5 } ] },
            { "id": "codex", "label": "Codex", "source": "file", "stale": false,
              "asOf": "2026-12-04T14:01:55Z", "windows": [{ "label": "5h", "usedPct": 90 }] }
        ]});
        let text = usage_text(&snapshot);
        assert!(text.contains("Claude · statusline · stale · as of 2026-12-04T14:02:10Z"));
        assert!(text.contains("5h     41%  resets 2026-12-04T19:00:00Z"));
        assert!(text.contains("7d   12.5%"));
        assert!(text.contains("Codex · file · as of 2026-12-04T14:01:55Z"));
        assert_eq!(usage_text(&json!({ "plans": [] })), "No plan usage is known (no local source has reported any).");
    }

    #[test]
    fn lab_prints_only_served_sections() {
        let lab = json!({
            "reachable": false, "asOf": "2026-12-04T17:10:00Z",
            "mail": { "unread": 3, "items": [{ "from": "Ada", "subject": "Re: run" }] },
            "jobs": { "items": [{ "name": "h-adress", "cluster": "otter", "state": "running", "elapsed": "01:02:03" }],
                      "clusters": [{ "cluster": "otter", "ok": true, "running": 3, "pending": 12 }] },
            "deadlines": { "items": [{ "title": "Report 2", "due": "2026-12-10", "dueLabel": "in 6 d" }] }
        });
        let text = lab_text(&lab);
        assert!(text.starts_with("Mission Control: unreachable · last as of 2026-12-04T17:10:00Z"));
        assert!(text.contains("mail: 3 unread"));
        assert!(text.contains("Ada — Re: run"));
        assert!(text.contains("jobs (1 cluster):"));
        assert!(text.contains("otter: 3 running · 12 pending · ok=true"));
        assert!(text.contains("h-adress · otter · running · 01:02:03"));
        assert!(text.contains("deadlines: 1 item"));
        assert!(!text.contains("calendar:"), "an absent section is not printed");
        assert!(lab_text(&json!({ "reachable": true })).contains("No section is served."));
    }

    #[test]
    fn rules_are_one_per_line_and_empty_is_said() {
        assert_eq!(rules_text(&json!([])), "No allow rules.");
        let rules = json!([{ "id": "rule-1", "harness": "claude", "tool": "Bash",
                             "match": "cargo test", "cwd": "/work/coucou",
                             "createdAt": "2026-12-04T10:12:00Z" }]);
        let text = rules_text(&rules);
        assert!(text.starts_with("rule-1\tclaude/Bash\t\"cargo test\""));
        assert!(text.contains("/work/coucou"));
    }

    #[test]
    fn a_transcript_reads_like_the_conversation() {
        let transcript = json!({
            "source": "transcript",
            "items": [
                { "kind": "user", "text": "Run the tests" },
                { "kind": "tool", "tool": "Bash", "text": "cargo test", "result": "ok",
                  "detail": ["test result: ok. 12 passed"] },
                { "kind": "assistant", "text": "All **green**." },
                { "kind": "question", "questions": [{ "header": "Pick", "question": "Which?" }], "answer": "A" },
                { "kind": "plan", "text": "1. do it" }
            ],
            "activity": { "kind": "working", "text": "Compacting…" },
            "status": { "provider": "Anthropic", "model": "claude", "contextPct": 27,
                        "quotaPct": 44, "quotaLabel": "7d" }
        });
        let text = transcript_text(&transcript);
        assert!(text.contains("you: Run the tests"));
        assert!(text.contains("tool Bash: cargo test [ok]"));
        assert!(text.contains("    test result: ok. 12 passed"));
        assert!(text.contains("agent: All **green**."));
        assert!(text.contains("question [Pick]: Which?"));
        assert!(text.contains("answer: A"));
        assert!(text.contains("plan: 1. do it"));
        assert!(text.contains("now: Compacting…"));
        assert!(text.contains("status: Anthropic · claude · context 27% · quota 44% (7d)"));
        assert!(transcript_text(&json!({ "source": "none" })).contains("No transcript"));
    }

    #[test]
    fn drop_and_helpers_are_short() {
        assert_eq!(selected_text(1), "1 file selected.");
        assert_eq!(selected_text(3), "3 files selected.");
        assert_eq!(one_line("  a\tb\nc  ", 10), "a b c");
        assert_eq!(truncate("abcdefgh", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(plural(1), "");
        assert_eq!(plural(0), "s");
    }
}
