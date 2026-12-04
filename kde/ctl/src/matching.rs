//! Choosing which sessions a KRunner query offers, and in which order. Pure so
//! the ranking is tested without KRunner or a bus (kde/ctl/src/matching.rs).
//!
//! The runner's job is one action: open (focus) a session. A query searches the
//! session's title, project and harness; the word `coucou` on its own lists the
//! sessions waiting for the user first, and `coucou <text>` searches `<text>`
//! with the waiting ones still ahead. Nothing here answers an approval: a
//! blocked-on-approval session is a session to open, not a card.

use std::collections::HashMap;

use serde_json::Value;

/// How many results KRunner is given. More is noise.
pub const MAX_MATCHES: usize = 8;
/// KRunner's type numbers: an exact match ranks above a possible one.
const TYPE_EXACT: i32 = 100;
const TYPE_POSSIBLE: i32 = 70;
/// One line of match text, so a title cannot wrap the list.
const MAX_TEXT: usize = 140;
/// The application icon installed by the other KDE pieces.
const ICON: &str = "fr.louisraille.coucou";

/// What a runner match is drawn from: one session, flattened.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub project: String,
    pub harness: String,
    pub harness_label: String,
    pub machine_label: String,
    pub state: String,
    pub blocked: bool,
    pub last_activity: String,
}

/// One KRunner result before it is put on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchRow {
    /// The session id, handed back to `Run` unchanged.
    pub id: String,
    /// "Open <title> (<harness>, <machine>)".
    pub text: String,
    pub icon: String,
    pub kind: i32,
    pub relevance: f64,
}

/// The sessions in a SessionsSnapshot, with their machine's label.
pub fn candidates(snapshot: &Value) -> Vec<Candidate> {
    let machines: HashMap<&str, &str> = snapshot
        .get("machines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|machine| Some((machine.get("id")?.as_str()?, machine.get("label")?.as_str()?)))
        .collect();
    snapshot
        .get("sessions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|session| {
            let id = session.get("id")?.as_str()?.to_string();
            if id.is_empty() {
                return None;
            }
            let machine = session.get("machine").and_then(Value::as_str).unwrap_or_default();
            let harness = session.get("harness").and_then(Value::as_str).unwrap_or_default();
            let harness_label = session
                .get("harnessLabel")
                .and_then(Value::as_str)
                .filter(|label| !label.is_empty())
                .unwrap_or(harness);
            let title = session.get("title").and_then(Value::as_str).unwrap_or_default();
            let project = session.get("project").and_then(Value::as_str).unwrap_or_default();
            let state = session.get("state").and_then(Value::as_str).unwrap_or_default();
            Some(Candidate {
                id,
                title: if title.is_empty() { project.to_string() } else { title.to_string() },
                project: project.to_string(),
                harness: harness.to_string(),
                harness_label: harness_label.to_string(),
                machine_label: machines.get(machine).copied().unwrap_or(machine).to_string(),
                state: state.to_string(),
                blocked: state == "blocked",
                last_activity: session.get("lastActivity").and_then(Value::as_str).unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// The matches for `query`, best first, at most [`MAX_MATCHES`].
pub fn rank(query: &str, candidates: &[Candidate]) -> Vec<MatchRow> {
    let query = normalize(query);
    if query.is_empty() {
        return Vec::new();
    }
    let (list_mode, search) = split_coucou(&query);
    if list_mode && search.is_empty() {
        let mut rows: Vec<&Candidate> = candidates.iter().collect();
        rows.sort_by(|a, b| {
            b.blocked
                .cmp(&a.blocked)
                .then_with(|| b.last_activity.cmp(&a.last_activity))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
        return rows
            .into_iter()
            .take(MAX_MATCHES)
            .map(|candidate| row(candidate, if candidate.blocked { TYPE_EXACT } else { TYPE_POSSIBLE }, if candidate.blocked { 1.0 } else { 0.4 }))
            .collect();
    }
    if search.chars().count() < 2 {
        return Vec::new();
    }
    let tokens: Vec<&str> = search.split_whitespace().collect();
    let mut scored: Vec<(i32, &Candidate)> = candidates
        .iter()
        .filter_map(|candidate| {
            let score = score(candidate, &search, &tokens);
            (score > 0).then_some((score + if candidate.blocked { 5 } else { 0 }, candidate))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.blocked.cmp(&a.1.blocked))
            .then_with(|| b.1.last_activity.cmp(&a.1.last_activity))
            .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    scored
        .into_iter()
        .take(MAX_MATCHES)
        .map(|(score, candidate)| {
            let kind = if score >= TYPE_EXACT { TYPE_EXACT } else { TYPE_POSSIBLE };
            row(candidate, kind, (score.clamp(0, 105) as f64) / 105.0)
        })
        .collect()
}

/// The one-line text of a match.
pub fn match_text(candidate: &Candidate) -> String {
    let title = if candidate.title.is_empty() { "session" } else { &candidate.title };
    let harness = if candidate.harness_label.is_empty() { dash(&candidate.harness) } else { &candidate.harness_label };
    let machine = if candidate.machine_label.is_empty() { "unknown" } else { &candidate.machine_label };
    one_line(&format!("Open {title} ({harness}, {machine})"), MAX_TEXT)
}

fn row(candidate: &Candidate, kind: i32, relevance: f64) -> MatchRow {
    MatchRow {
        id: candidate.id.clone(),
        text: match_text(candidate),
        icon: ICON.to_string(),
        kind,
        relevance: relevance.clamp(0.0, 1.0),
    }
}

/// Lower-case, whitespace-collapsed query.
fn normalize(query: &str) -> String {
    query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `coucou` alone lists; `coucou <text>` searches `<text>`; any other query is
/// a search as it is.
fn split_coucou(query: &str) -> (bool, String) {
    match query.split_once(' ') {
        Some(("coucou", rest)) => (true, rest.trim().to_string()),
        None if query == "coucou" => (true, String::new()),
        _ => (false, query.to_string()),
    }
}

/// The best field's score; a query whose words are all somewhere in the
/// session still matches, weakly.
fn score(candidate: &Candidate, query: &str, tokens: &[&str]) -> i32 {
    let fields = [
        candidate.title.as_str(),
        candidate.project.as_str(),
        candidate.harness.as_str(),
        candidate.harness_label.as_str(),
    ];
    let mut best = 0;
    for field in fields {
        best = best.max(field_score(field, query));
    }
    if best == 0 {
        let joined = fields.join(" ").to_lowercase();
        if !tokens.is_empty() && tokens.iter().all(|token| joined.contains(token)) {
            best = 30;
        }
    }
    best
}

fn field_score(field: &str, query: &str) -> i32 {
    let field = field.to_lowercase();
    if field.is_empty() {
        return 0;
    }
    if field == query {
        100
    } else if field.starts_with(query) {
        80
    } else if field.split_whitespace().any(|word| word.starts_with(query)) {
        70
    } else if field.contains(query) {
        50
    } else {
        0
    }
}

fn dash(value: &str) -> &str {
    if value.is_empty() {
        "-"
    } else {
        value
    }
}

/// Control characters and runs of whitespace become one space; at most `max`.
fn one_line(raw: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in raw.chars() {
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || c == ' ' || c == '\t' {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn candidate(id: &str, title: &str, project: &str, harness: &str, state: &str) -> Candidate {
        Candidate {
            id: id.into(),
            title: title.into(),
            project: project.into(),
            harness: harness.into(),
            harness_label: match harness {
                "claude" => "Claude Code".into(),
                "codex" => "Codex".into(),
                other => other.into(),
            },
            machine_label: "This computer".into(),
            state: state.into(),
            blocked: state == "blocked",
            last_activity: "2026-12-04T19:29:00Z".into(),
        }
    }

    fn at(mut candidate: Candidate, second: u32) -> Candidate {
        candidate.last_activity = format!("2026-12-04T19:29:{second:02}Z");
        candidate
    }

    fn fixture() -> Vec<Candidate> {
        vec![
            at(candidate("a", "Port the island", "coucou", "claude", "working"), 10),
            at(candidate("b", "Fix cards", "coucou", "claude", "blocked"), 50),
            at(candidate("c", "Thesis tail", "thesis", "codex", "done"), 30),
            at(candidate("d", "Run 4412", "vecs", "codex", "blocked"), 20),
            at(candidate("e", "Read docs", "coucou", "claude", "idle"), 40),
        ]
    }

    #[test]
    fn an_empty_query_offers_nothing() {
        assert!(rank("", &fixture()).is_empty());
        assert!(rank("   ", &fixture()).is_empty());
        assert!(rank("x", &fixture()).is_empty(), "a one-letter search is noise");
    }

    #[test]
    fn coucou_alone_lists_the_waiting_sessions_first() {
        let rows = rank("coucou", &fixture());
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].id, "b");
        assert_eq!(rows[1].id, "d", "both blocked; the later activity first");
        assert!(rows[2..].iter().all(|row| row.id != "b" && row.id != "d"));
        assert!(rows[0].text.starts_with("Open Fix cards (Claude Code, This computer)"));
    }

    #[test]
    fn a_title_project_or_harness_matches_case_insensitively() {
        assert_eq!(rank("thesis", &fixture())[0].id, "c");
        assert_eq!(rank("THESIS", &fixture())[0].id, "c");
        assert_eq!(rank("Fix", &fixture())[0].id, "b");
        let codex = rank("codex", &fixture());
        assert_eq!(codex.len(), 2);
        assert!(codex.iter().all(|row| ["c", "d"].contains(&row.id.as_str())));
    }

    #[test]
    fn an_exact_title_beats_a_prefix_which_beats_a_substring() {
        let candidates = vec![
            candidate("sub", "A quick fix, cards later", "p", "claude", "idle"),
            candidate("prefix", "Fix cards tomorrow", "p", "claude", "idle"),
            candidate("exact", "Fix cards", "p", "claude", "idle"),
        ];
        let ids: Vec<String> = rank("fix cards", &candidates).into_iter().map(|row| row.id).collect();
        assert_eq!(ids, ["exact", "prefix", "sub"]);
    }

    #[test]
    fn coucou_with_words_searches_them_and_still_prefers_the_waiting() {
        let rows = rank("coucou fix", &fixture());
        assert!(!rows.is_empty());
        assert_eq!(rows[0].id, "b");
        assert!(rank("coucou codex", &fixture()).iter().all(|row| ["c", "d"].contains(&row.id.as_str())));
    }

    #[test]
    fn a_query_that_matches_nothing_and_a_long_list_are_bounded() {
        assert!(rank("zzzz", &fixture()).is_empty());
        let many: Vec<Candidate> = (0..20)
            .map(|i| candidate(&format!("s{i:02}"), &format!("Task {i}"), "coucou", "claude", "idle"))
            .collect();
        assert_eq!(rank("task", &many).len(), MAX_MATCHES);
    }

    #[test]
    fn match_text_is_one_line_and_falls_back_gracefully() {
        let mut candidate = candidate("a", "one\ntwo\tthree", "", "claude", "working");
        assert_eq!(match_text(&candidate), "Open one two three (Claude Code, This computer)");
        candidate.title.clear();
        candidate.harness_label.clear();
        candidate.machine_label.clear();
        candidate.harness = "custom".into();
        assert_eq!(match_text(&candidate), "Open session (custom, unknown)");
        let long = "x".repeat(300);
        assert!(one_line(&long, 20).chars().count() <= 20);
    }

    #[test]
    fn candidates_read_a_sessions_snapshot_and_its_machine_labels() {
        let snapshot = json!({
            "machines": [{ "id": "local", "label": "This computer" },
                         { "id": "pckr258", "label": "PCKR258" }],
            "sessions": [
                { "id": "local/claude/a", "machine": "local", "harness": "claude",
                  "harnessLabel": "Claude Code", "title": "Port", "project": "coucou",
                  "state": "working", "lastActivity": "2026-12-04T19:00:00Z" },
                { "id": "pckr258/codex/b", "machine": "pckr258", "harness": "codex",
                  "title": "", "project": "thesis", "state": "blocked" },
                { "id": "" }
            ]
        });
        let list = candidates(&snapshot);
        assert_eq!(list.len(), 2, "a session without an id is not a candidate");
        assert_eq!(list[0].machine_label, "This computer");
        assert_eq!(list[1].machine_label, "PCKR258");
        assert_eq!(list[1].title, "thesis", "the project is the title when there is none");
        assert!(list[1].blocked);
    }
}
