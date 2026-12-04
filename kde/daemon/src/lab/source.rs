//! What Mission Control serves, turned into the contract's sections.
//!
//! Everything here is untrusted: the dashboard is a service on this machine or
//! in the tailnet, not code in this repository. So every string has its control
//! characters removed, its whitespace runs collapsed and is capped (200
//! characters; ids, addresses and times tighter), every list is at most 40
//! items, and nothing is interpreted: the contract carries plain text and a UI
//! draws it as text, never as HTML or Markdown.
//!
//! A section the answer does not hold is `None` and stays out of the snapshot: a
//! dashboard without goals must not look like a dashboard with zero goals.

use serde_json::{json, Value};

/// A long subject, a pasted note: the most any one string may carry.
pub const MAX_TEXT: usize = 200;
/// A section's list: more than this is not a card, it is a page.
pub const MAX_ITEMS: usize = 40;
/// A cluster summary is three lines; a dashboard with more is not this farm.
pub const MAX_CLUSTERS: usize = 8;

/// One string from the dashboard, cleaned and capped at [`MAX_TEXT`].
pub fn text(value: &Value) -> String {
    text_capped(value, MAX_TEXT)
}

/// The same, for a field with a shape of its own (an id, an address, a date).
pub fn text_capped(value: &Value, max: usize) -> String {
    clip(&squeeze(&as_text(value)), max)
}

/// What a JSON scalar reads as. A string is itself; a number or a bool is its
/// own spelling (the dashboard's ids are numbers, the shape wants a string); an
/// object or an array is not text at all and becomes "".
fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

/// Control characters and whitespace runs out: a value with a newline or an ESC
/// in it must not lay out, colour or scroll anything.
fn squeeze(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_TEXT * 4));
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_control() || c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(c);
    }
    out
}

/// At most `max` characters; a cut string ends with an ellipsis, still within it.
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// A calendar time in the contract's shape: the day the agenda row names plus
/// the "HH:MM" the event names. Only those two shapes are joined; anything else
/// is passed through cleaned, never guessed.
pub fn at(day: &str, time: &Value) -> String {
    let day = day.trim();
    let time = text_capped(time, 32);
    if date_like(day) && clock_like(&time) {
        format!("{day}T{time}")
    } else if time.is_empty() {
        day.to_string()
    } else {
        time
    }
}

fn date_like(text: &str) -> bool {
    text.len() == 10
        && text.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

fn clock_like(text: &str) -> bool {
    text.len() == 5
        && text.chars().enumerate().all(|(i, c)| if i == 2 { c == ':' } else { c.is_ascii_digit() })
}

// ── Mail ─────────────────────────────────────────────────────────────────────

/// Rows from `GET /api/mail`: the mailbox the dedicated endpoint serves, newest
/// first as it sent them.
pub fn mail_items(payload: &Value) -> Option<Vec<Value>> {
    let items = payload.get("items")?.as_array()?;
    Some(
        items
            .iter()
            .take(MAX_ITEMS)
            .map(|message| {
                json!({
                    "from": text(&message["from"]),
                    "subject": text(&message["subject"]),
                    "at": text_capped(&message["date"], 64),
                    "id": text_capped(&message["id"], 64),
                    "account": text_capped(&message["account"], 64),
                })
            })
            // A row with neither a sender nor a subject has nothing to show.
            .filter(|message| message["from"] != "" || message["subject"] != "")
            .collect(),
    )
}

/// The dashboard's own unread count for the inbox, from `/api/state`.
pub fn mail_unread(state: &Value) -> Option<u32> {
    let count = state.pointer("/mail/unread")?.as_u64()?;
    Some(count.min(u32::MAX as u64) as u32)
}

/// Unread among the rows themselves, for when `/api/mail` answered and
/// `/api/state` did not.
pub fn unread_in(payload: &Value) -> Option<u32> {
    let items = payload.get("items")?.as_array()?;
    Some(items.iter().filter(|message| message.get("is_read").and_then(Value::as_bool) == Some(false)).count() as u32)
}

/// The condensed rows `/api/state` carries. They have no ISO time, so `at` is
/// empty and the dashboard's own label travels in `when`; used only when
/// `/api/mail` could not be read.
pub fn state_mail_items(state: &Value) -> Option<Vec<Value>> {
    let items = state.pointer("/mail/items")?.as_array()?;
    Some(
        items
            .iter()
            .take(MAX_ITEMS)
            .map(|message| {
                json!({
                    "from": text(&message["from"]),
                    "subject": text(&message["subject"]),
                    "at": "",
                    "when": text_capped(&message["when"], 40),
                    "id": text_capped(&message["id"], 64),
                    "account": text_capped(&message["account"], 64),
                })
            })
            .filter(|message| message["from"] != "" || message["subject"] != "")
            .collect(),
    )
}

// ── Calendar ─────────────────────────────────────────────────────────────────

/// Mission Control's agenda days, flattened into events the widget can list.
pub fn calendar(state: &Value) -> Option<Value> {
    let days = state.get("agenda")?.as_array()?;
    let mut items = Vec::new();
    'days: for day in days {
        let key = text_capped(&day["key"], 32);
        for event in day.get("events").and_then(Value::as_array).into_iter().flatten() {
            if items.len() == MAX_ITEMS {
                break 'days;
            }
            items.push(json!({
                "title": text(&event["title"]),
                "start": at(&key, &event["start"]),
                "end": at(&key, &event["end"]),
                "where": text(&event["location"]),
                "allDay": event.get("all_day").and_then(Value::as_bool).unwrap_or(false),
            }));
        }
    }
    Some(json!({ "items": items }))
}

// ── Cluster jobs ─────────────────────────────────────────────────────────────

/// Every cluster's jobs, flattened, plus the per-cluster counts the dashboard
/// puts beside them (the Plasma Today card shows those, not the rows).
///
/// The dashboard lists dozens of jobs and the cap is 40, so the rows a user acts
/// on come first: running, pending, failed, then the rest (cancelled and
/// finished), each keeping the dashboard's own order.
pub fn jobs(state: &Value) -> Option<Value> {
    let clusters = state.get("jobs")?.as_array()?;
    let mut items = Vec::new();
    let mut summary = Vec::new();
    for cluster in clusters {
        let name = text(&cluster["cluster"]);
        summary.push(json!({
            "cluster": name,
            "ok": cluster.get("ok").and_then(Value::as_bool),
            "running": count(&cluster["running"]),
            "pending": count(&cluster["pending"]),
            "failed": count(&cluster["failed"]),
        }));
        for job in cluster.get("jobs").and_then(Value::as_array).into_iter().flatten() {
            items.push(json!({
                "cluster": name,
                "name": text(&job["name"]),
                "state": text_capped(&job["state"], 32).to_lowercase(),
                "id": text_capped(&job["id"], 64),
                // The dashboard reports how long a job has been there, not since
                // when: the start time is left empty rather than made up.
                "since": "",
                "elapsed": text_capped(&job["elapsed"], 32),
            }));
        }
    }
    items.sort_by_key(|job| rank(job["state"].as_str().unwrap_or_default()));
    items.truncate(MAX_ITEMS);
    summary.truncate(MAX_CLUSTERS);
    Some(json!({ "items": items, "clusters": summary }))
}

/// A count the dashboard wrote, or nothing when it did not: 0 would be a claim.
fn count(value: &Value) -> Option<u32> {
    value.as_u64().map(|n| n.min(u32::MAX as u64) as u32)
}

fn rank(state: &str) -> u8 {
    match state {
        "running" => 0,
        "pending" => 1,
        "failed" => 2,
        _ => 3,
    }
}

// ── Goals ────────────────────────────────────────────────────────────────────

/// The dashboard's goals (`/api/state`, `telos.goals`). It gives a percentage,
/// not a count, so `done`/`total` are that percentage out of 100; the two free
/// texts saying what is done and what the target is travel beside them.
pub fn goals(state: &Value) -> Option<Value> {
    let goals = state.pointer("/telos/goals")?.as_array()?;
    let items: Vec<Value> = goals
        .iter()
        .take(MAX_ITEMS)
        .map(|goal| {
            json!({
                "title": text(&goal["title"]),
                "done": goal.get("progress").and_then(Value::as_i64).map(|pct| pct.clamp(0, 100)),
                "total": 100,
                "current": text(&goal["current"]),
                "ideal": text(&goal["ideal"]),
            })
        })
        .collect();
    Some(json!({ "items": items }))
}

// ── Deadlines ────────────────────────────────────────────────────────────────

/// The dashboard's deadlines: the same list the Plasma Today card shows.
pub fn deadlines(state: &Value) -> Option<Value> {
    let list = state.get("deadlines")?.as_array()?;
    let items: Vec<Value> = list
        .iter()
        .take(MAX_ITEMS)
        .map(|deadline| {
            json!({
                "title": text(&deadline["title"]),
                "due": text_capped(&deadline["due"], 32),
                "dueLabel": text_capped(&deadline["due_label"], 64),
                // Days can be negative (overdue); a wild value is a bad one.
                "daysLeft": deadline.get("days_left").and_then(Value::as_i64).map(|days| days.clamp(-3650, 3650)),
                "project": text(&deadline["project"]),
            })
        })
        .collect();
    Some(json!({ "items": items }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(n: usize) -> String {
        "a".repeat(n)
    }

    #[test]
    fn text_is_cleaned_capped_and_never_markup() {
        assert_eq!(text(&json!("  two\n\n  lines\t")), "two lines");
        assert_eq!(text(&json!("bad\u{7}\u{1b}[31mred")), "bad [31mred");
        let cut = text(&json!(long(5000)));
        assert_eq!(cut.chars().count(), MAX_TEXT);
        assert!(cut.ends_with('…'));
        assert_eq!(text(&json!(42)), "42");
        assert_eq!(text(&json!({ "nested": "no" })), "");
        assert_eq!(text(&Value::Null), "");
        assert_eq!(text(&json!("a\u{00a0}b")), "a b", "a non-breaking space is a space");
    }

    #[test]
    fn a_calendar_time_is_the_day_plus_the_clock_and_nothing_guessed() {
        assert_eq!(at("2026-12-04", &json!("09:00")), "2026-12-04T09:00");
        assert_eq!(at("2026-12-04", &json!("09:00:00")), "09:00:00", "another shape passes through");
        assert_eq!(at("2026-12-04", &json!("")), "2026-12-04");
        assert_eq!(at("", &json!("09:00")), "09:00");
        assert_eq!(at("today", &json!("09:00")), "09:00");
    }

    #[test]
    fn calendar_events_are_flattened_in_order() {
        let state = json!({ "agenda": [
            { "key": "2026-12-04", "label": "Today", "events": [
                { "title": "Stand-up", "start": "09:00", "end": "09:15", "location": "Room 1", "all_day": false },
                { "title": "All day thing", "start": "00:00", "end": "23:59", "location": "", "all_day": true } ] },
            { "key": "2026-12-05", "label": "Tomorrow", "events": [
                { "title": "Review", "start": "14:00", "end": "15:00", "location": "" } ] } ] });
        let items = calendar(&state).unwrap();
        let items = items["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["title"], "Stand-up");
        assert_eq!(items[0]["start"], "2026-12-04T09:00");
        assert_eq!(items[0]["where"], "Room 1");
        assert_eq!(items[0]["allDay"], false);
        assert_eq!(items[1]["allDay"], true);
        assert_eq!(items[2]["start"], "2026-12-05T14:00");
        assert_eq!(items[2]["end"], "2026-12-05T15:00");
    }

    #[test]
    fn jobs_are_flattened_active_first_and_capped() {
        let mut jobs = Vec::new();
        for i in 0..30 {
            jobs.push(json!({ "id": 100 + i, "name": "p", "state": "PENDING", "elapsed": "00:10:00" }));
        }
        for i in 0..20 {
            jobs.push(json!({ "id": 200 + i, "name": "r", "state": "RUNNING", "elapsed": "01:00:00" }));
        }
        for i in 0..10 {
            jobs.push(json!({ "id": 300 + i, "name": "c", "state": "CANCELLED", "elapsed": "02:00:00" }));
        }
        let state = json!({ "jobs": [
            { "cluster": "otter", "ok": true, "running": 20, "pending": 30, "failed": 0, "jobs": jobs },
            { "cluster": "raven", "ok": false, "jobs": [] } ] });
        let section = jobs_of(&state);
        let items = section["items"].as_array().unwrap();
        assert_eq!(items.len(), MAX_ITEMS);
        // All 20 running jobs survive the cap even though 30 pending came first.
        assert_eq!(items.iter().filter(|job| job["state"] == "running").count(), 20);
        assert_eq!(items[0]["cluster"], "otter");
        assert_eq!(items[0]["id"], "200");
        assert_eq!(items[0]["since"], "");
        assert_eq!(items[0]["elapsed"], "01:00:00");
        assert_eq!(items.last().unwrap()["state"], "pending");
        let clusters = section["clusters"].as_array().unwrap();
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0]["cluster"], "otter");
        assert_eq!(clusters[0]["ok"], true);
        assert_eq!(clusters[0]["running"], 20);
        assert_eq!(clusters[0]["pending"], 30);
        assert_eq!(clusters[0]["failed"], 0);
        assert_eq!(clusters[1]["ok"], false);
        assert_eq!(clusters[1]["running"], Value::Null, "a count the dashboard did not give is not 0");
    }

    /// `jobs` shadows the module's own `jobs` only locally; this keeps the test
    /// readable.
    fn jobs_of(state: &Value) -> Value {
        super::jobs(state).unwrap()
    }

    #[test]
    fn goals_are_their_own_percentage_out_of_a_hundred() {
        let state = json!({ "telos": { "focus": "x", "goals": [
            { "title": "A", "current": "half", "ideal": "done", "progress": 55 },
            { "title": "B", "current": "none", "ideal": "all", "progress": 140 },
            { "title": "C", "current": "", "ideal": "" } ] } });
        let items = goals(&state).unwrap();
        let items = items["items"].as_array().unwrap();
        assert_eq!(items[0]["done"], 55);
        assert_eq!(items[0]["total"], 100);
        assert_eq!(items[0]["current"], "half");
        assert_eq!(items[1]["done"], 100, "a percentage above 100 is written 100");
        assert_eq!(items[2]["done"], Value::Null, "no percentage is not 0 %");
    }

    #[test]
    fn deadlines_keep_negative_days_and_no_invented_ones() {
        let state = json!({ "deadlines": [
            { "title": "Report", "due": "2026-12-01", "due_label": "2 d overdue", "days_left": -2, "project": "P" },
            { "title": "No date", "due": "", "due_label": "", "project": "" } ] });
        let items = deadlines(&state).unwrap();
        let items = items["items"].as_array().unwrap();
        assert_eq!(items[0]["daysLeft"], -2);
        assert_eq!(items[0]["dueLabel"], "2 d overdue");
        assert_eq!(items[1]["daysLeft"], Value::Null);
    }

    #[test]
    fn mail_rows_come_from_the_dedicated_endpoint_or_from_state() {
        let mail = json!({ "items": [
            { "id": 7, "account": "work", "subject": "Hi", "from": "A <a@example.org>", "date": "2026-12-04T09:00:00+00:00", "is_read": false },
            { "id": 8, "account": "work", "subject": "Old", "from": "B <b@example.org>", "date": "2026-12-03T09:00:00+00:00", "is_read": true },
            { "id": 9, "account": "work", "subject": "", "from": "" } ] });
        let items = mail_items(&mail).unwrap();
        assert_eq!(items.len(), 2, "a row with neither sender nor subject is dropped");
        assert_eq!(items[0]["id"], "7");
        assert_eq!(items[0]["at"], "2026-12-04T09:00:00+00:00");
        assert_eq!(unread_in(&mail), Some(1));

        let state = json!({
            "mail": { "unread": 3, "items": [ { "id": 7, "account": "work", "subject": "Hi", "from": "A <a@example.org>", "when": "09:00" } ] } });
        assert_eq!(mail_unread(&state), Some(3));
        let items = state_mail_items(&state).unwrap();
        assert_eq!(items[0]["at"], "");
        assert_eq!(items[0]["when"], "09:00");
    }

    #[test]
    fn a_section_that_is_not_served_is_none() {
        let state = json!({ "agenda": "not a list", "mail": {}, "jobs": null, "telos": {}, "deadlines": {} });
        assert!(calendar(&state).is_none());
        assert!(jobs(&state).is_none());
        assert!(goals(&state).is_none());
        assert!(deadlines(&state).is_none());
        assert_eq!(mail_unread(&state), None);
        assert!(mail_items(&json!({})).is_none());
        assert!(state_mail_items(&state).is_none());
        assert!(unread_in(&json!({})).is_none());
    }

    #[test]
    fn every_list_keeps_at_most_forty_items() {
        let days: Vec<Value> = (0..50)
            .map(|i| json!({ "key": "2026-12-04", "events": [ { "title": format!("e{i}"), "start": "09:00", "end": "10:00" } ] }))
            .collect();
        assert_eq!(calendar(&json!({ "agenda": days })).unwrap()["items"].as_array().unwrap().len(), MAX_ITEMS);
        let many: Vec<Value> = (0..100).map(|i| json!({ "title": format!("d{i}") })).collect();
        assert_eq!(deadlines(&json!({ "deadlines": many })).unwrap()["items"].as_array().unwrap().len(), MAX_ITEMS);
        let rows: Vec<Value> = (0..100).map(|i| json!({ "id": i, "subject": "s", "from": "f" })).collect();
        assert_eq!(mail_items(&json!({ "items": rows })).unwrap().len(), MAX_ITEMS);
    }
}
