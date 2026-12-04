//! The GitHub half of `org.coucou.Integrations1`: who is logged in, the pull
//! requests waiting for review, the user's own open pull requests with their
//! check state, and how many notifications are unread.
//!
//! Read-only, through the `gh` command line and nothing else (`gh api`,
//! `gh search prs`), at most one round every five minutes while a UI is looking
//! (see `mod.rs`). Nothing is written, nothing is posted, and no credential is
//! read by this code: `gh` uses its own login.
//!
//! Everything a command prints is untrusted plain text: `text` cleans and caps
//! every string, and a link survives only when it is `https://github.com/…`.
//! A list that could not be read is `null`, which is not the same as an empty
//! list: "GitHub answered and there is none" and "GitHub did not answer" must
//! not look alike on the page.

use std::time::SystemTime;

use serde_json::{json, Value};

use super::cmd::{Error, Output, Programs};
use super::text;

/// The brief's cap: a page, not an archive.
pub const LIMIT: usize = 30;

const PR_QUERY: &str = "query($q: String!) { search(query: $q, type: ISSUE, first: 30) { \
nodes { ... on PullRequest { repository { nameWithOwner } number title url updatedAt \
reviewDecision commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } } } }";

const MY_PRS: &str = "is:pr is:open author:@me sort:updated";

/// One round of reads. Always returns the contract's `github` section: a
/// section that could not be read says so and carries no invented number.
pub async fn read(programs: &Programs, now: SystemTime) -> Value {
    let as_of = text::rfc3339(now);
    // `gh api user` is the login and the answer to "is gh logged in" in one
    // call; a token that cannot read the account is not a GitHub section.
    let login = match programs.run("gh", &["api", "user", "--jq", ".login"]).await {
        Ok(output) if output.ok() => text::clean(&output.stdout, text::MAX_AUTHOR),
        Ok(output) => return unavailable(&account_why(&output.stderr), &as_of),
        Err(error) => return unavailable(&error_why(&error), &as_of),
    };
    if login.is_empty() {
        return unavailable("gh is not logged in", &as_of);
    }

    // Three independent reads, one round: the slow one sets the round's length.
    let query = format!("query={PR_QUERY}");
    let q = format!("q={MY_PRS}");
    let graphql = ["api", "graphql", "-f", query.as_str(), "-f", q.as_str()];
    let (review, mine, notifications) = tokio::join!(
        programs.run(
            "gh",
            &[
                "search",
                "prs",
                "--review-requested",
                "@me",
                "--state",
                "open",
                "--limit",
                "30",
                "--json",
                "repository,number,title,author,url,updatedAt",
            ],
        ),
        programs.run("gh", &graphql),
        programs.run("gh", &["api", "notifications?per_page=100"]),
    );

    let mut why = String::new();
    let review_requests = match list_of(review, review_row, "gh search prs", &mut why) {
        Some(rows) => Value::Array(rows),
        None => Value::Null,
    };
    let my_prs = match list_of(mine, pull_request_row, "gh api graphql", &mut why) {
        Some(rows) => Value::Array(rows),
        None => Value::Null,
    };
    let notifications = match notifications {
        Ok(output) if output.ok() => serde_json::from_str::<Value>(&output.stdout)
            .ok()
            .and_then(|value| value.as_array().map(|rows| rows.len()))
            .map(|count| json!(count)),
        _ => {
            if why.is_empty() {
                why = "gh api notifications failed".into();
            }
            None
        }
    };

    json!({
        "available": true,
        "why": why,
        "login": login,
        "reviewRequests": review_requests,
        "myPullRequests": my_prs,
        "notifications": notifications,
        "asOf": as_of,
    })
}

/// `{available: false, why, login: "", lists: null, notifications: null,
/// asOf}`: one shape for every way GitHub can be out of reach. `asOf` is when
/// the attempt was made, so a page can say how old the failure is.
fn unavailable(why: &str, as_of: &str) -> Value {
    json!({
        "available": false,
        "why": text::clean(why, text::MAX_WHY),
        "login": "",
        "reviewRequests": Value::Null,
        "myPullRequests": Value::Null,
        "notifications": Value::Null,
        "asOf": as_of,
    })
}

/// One list, capped and sorted newest first. `None` when the command failed or
/// answered something that is not a JSON array — never an empty list, which
/// would read as "there are none".
fn list_of<F>(answer: Result<Output, Error>, row: F, command: &str, why: &mut String) -> Option<Vec<Value>>
where
    F: Fn(&Value) -> Option<Value>,
{
    let output = match answer {
        Ok(output) if output.ok() => output,
        Ok(_) => {
            if why.is_empty() {
                *why = format!("{command} failed");
            }
            return None;
        }
        Err(error) => {
            if why.is_empty() {
                *why = error_why(&error);
            }
            return None;
        }
    };
    let Ok(value) = serde_json::from_str::<Value>(&output.stdout) else {
        if why.is_empty() {
            *why = format!("{command} answered something that is not JSON");
        }
        return None;
    };
    let nodes = if value.is_array() {
        value.as_array()
    } else {
        // GraphQL wraps the same rows in `data.search.nodes`; anything else is
        // not an answer this page can read.
        value
            .get("data")
            .and_then(|data| data.get("search"))
            .and_then(|search| search.get("nodes"))
            .and_then(Value::as_array)
    };
    let Some(nodes) = nodes else {
        if why.is_empty() {
            *why = format!("{command} answered something this page cannot read");
        }
        return None;
    };
    let mut rows: Vec<(String, Value)> = nodes.iter().filter_map(row).map(|row| {
        let key = row.get("updatedAt").and_then(Value::as_str).unwrap_or("").to_string();
        (key, row)
    }).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    Some(rows.into_iter().take(LIMIT).map(|(_, row)| row).collect())
}

/// A review request: `{repo, number, title, author, url, updatedAt}`.
fn review_row(node: &Value) -> Option<Value> {
    let number = node.get("number").and_then(Value::as_i64).filter(|n| *n > 0)?;
    let repo = repo_of(node)?;
    let author = node
        .get("author")
        .and_then(|author| author.get("login"))
        .map(|login| text::text(login, text::MAX_AUTHOR))
        .unwrap_or_default();
    Some(json!({
        "repo": repo,
        "number": number,
        "title": text::text(node.get("title").unwrap_or(&Value::Null), text::MAX_TITLE),
        "author": author,
        "url": text::github_link(node.get("url").unwrap_or(&Value::Null)),
        "updatedAt": text::text(node.get("updatedAt").unwrap_or(&Value::Null), text::MAX_STAMP),
    }))
}

/// One of the user's own pull requests: the same fields plus the check state and
/// the review decision.
fn pull_request_row(node: &Value) -> Option<Value> {
    let number = node.get("number").and_then(Value::as_i64).filter(|n| *n > 0)?;
    let repo = repo_of(node)?;
    let state = node
        .get("commits")
        .and_then(|commits| commits.get("nodes"))
        .and_then(Value::as_array)
        .and_then(|nodes| nodes.last())
        .and_then(|node| node.get("commit"))
        .and_then(|commit| commit.get("statusCheckRollup"))
        .and_then(|rollup| rollup.get("state"))
        .and_then(Value::as_str);
    Some(json!({
        "repo": repo,
        "number": number,
        "title": text::text(node.get("title").unwrap_or(&Value::Null), text::MAX_TITLE),
        "checks": check_state(state),
        "reviewDecision": review_decision(node.get("reviewDecision")),
        "url": text::github_link(node.get("url").unwrap_or(&Value::Null)),
        "updatedAt": text::text(node.get("updatedAt").unwrap_or(&Value::Null), text::MAX_STAMP),
    }))
}

/// "owner/repo" from either shape GitHub uses (`repository.nameWithOwner` in
/// GraphQL, the same in `gh search`). A row without one is skipped: a pull
/// request with no repository is not a row a person can act on.
fn repo_of(node: &Value) -> Option<String> {
    let repo = node
        .get("repository")
        .and_then(|repo| repo.get("nameWithOwner"))
        .and_then(Value::as_str)
        .map(|name| text::clean(name, text::MAX_REPO))?;
    if repo.is_empty() {
        None
    } else {
        Some(repo)
    }
}

/// `statusCheckRollup.state` as the contract's four words.
fn check_state(raw: Option<&str>) -> &'static str {
    match raw.map(str::to_ascii_uppercase).as_deref() {
        Some("SUCCESS") => "passing",
        Some("FAILURE") | Some("ERROR") => "failing",
        Some("PENDING") | Some("EXPECTED") => "pending",
        _ => "none",
    }
}

/// `reviewDecision` as a short word, "" when GitHub does not say.
fn review_decision(value: Option<&Value>) -> &'static str {
    match value.and_then(Value::as_str).map(str::to_ascii_uppercase).as_deref() {
        Some("APPROVED") => "approved",
        Some("CHANGES_REQUESTED") => "changes_requested",
        Some("REVIEW_REQUIRED") => "review_required",
        _ => "",
    }
}

/// Why `gh` could not run at all.
fn error_why(error: &Error) -> String {
    match error {
        Error::Missing => "gh is not installed".into(),
        Error::Timeout => "gh did not answer in time".into(),
        Error::Spawn(_) => "gh could not be started".into(),
    }
}

/// Why a `gh` command that ran did not answer: its own words tell "not logged
/// in" from "no network". The sentence stays ours: the tool's stderr can name a
/// token file and is never passed on.
fn account_why(stderr: &str) -> String {
    let said = stderr.to_ascii_lowercase();
    if ["gh auth login", "not logged", "authentication", "bad credentials", "gh_token"]
        .iter()
        .any(|needle| said.contains(needle))
    {
        "gh is not logged in".into()
    } else if ["could not resolve", "dial tcp", "network", "timed out", "timeout", "connection refused"]
        .iter()
        .any(|needle| said.contains(needle))
    {
        "GitHub did not answer".into()
    } else {
        "gh could not read your account".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_states_are_the_contracts_four() {
        assert_eq!(check_state(Some("SUCCESS")), "passing");
        assert_eq!(check_state(Some("FAILURE")), "failing");
        assert_eq!(check_state(Some("ERROR")), "failing");
        assert_eq!(check_state(Some("PENDING")), "pending");
        assert_eq!(check_state(Some("EXPECTED")), "pending");
        assert_eq!(check_state(Some("WHATEVER")), "none");
        assert_eq!(check_state(None), "none");
    }

    #[test]
    fn the_review_decision_is_a_word_or_nothing() {
        assert_eq!(review_decision(Some(&json!("APPROVED"))), "approved");
        assert_eq!(review_decision(Some(&json!("CHANGES_REQUESTED"))), "changes_requested");
        assert_eq!(review_decision(Some(&json!("REVIEW_REQUIRED"))), "review_required");
        assert_eq!(review_decision(Some(&Value::Null)), "");
        assert_eq!(review_decision(None), "");
    }

    #[test]
    fn a_row_without_a_repository_is_not_a_row() {
        let node = json!({ "number": 4, "title": "x", "repository": { "name": "coucou" } });
        assert!(review_row(&node).is_none());
        let node = json!({ "number": 0, "repository": { "nameWithOwner": "a/b" } });
        assert!(review_row(&node).is_none());
    }

    #[test]
    fn a_row_is_cleaned_and_capped() {
        let long = "t".repeat(1000);
        let node = json!({
            "number": 7,
            "title": format!("{long}\u{7}"),
            "author": { "login": "someone" },
            "url": "javascript:alert(1)",
            "updatedAt": "2026-12-04T09:00:00Z",
            "repository": { "nameWithOwner": "owner/repo" },
        });
        let row = review_row(&node).expect("a row");
        assert_eq!(row["title"].as_str().unwrap().chars().count(), text::MAX_TITLE);
        assert_eq!(row["url"], "", "a link that is not GitHub is dropped");
        assert_eq!(row["repo"], "owner/repo");
        assert_eq!(row["author"], "someone");
    }

    #[test]
    fn an_unavailable_section_has_every_key_and_no_number() {
        let section = unavailable("gh is not installed", "2026-12-04T09:00:00Z");
        let keys: Vec<&str> = section.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["available", "why", "login", "reviewRequests", "myPullRequests", "notifications", "asOf"]);
        assert_eq!(section["available"], false);
        assert!(section["notifications"].is_null());
        assert!(section["reviewRequests"].is_null());
        assert_eq!(section["asOf"], "2026-12-04T09:00:00Z");
    }
}
