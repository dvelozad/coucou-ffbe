//! Turning history events into numbers, and a week into a few plain facts.
//!
//! Everything here is a pure function over events and a [`Window`]: the local
//! day and week boundaries were decided before, and tests can pin them. A
//! range asks for the same object every time, so a UI draws one shape.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::clock::{self, LocalDate, Window};
use super::history::Event;

/// Sessions (finishes), errors, time, approvals by outcome, questions.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub sessions: u64,
    pub errors: u64,
    pub worked_seconds: u64,
    pub hours_worked: f64,
    pub approvals: Approvals,
    pub questions: u64,
}

/// Every outcome `Resolved` can carry for a permission request.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approvals {
    pub allow: u64,
    pub deny: u64,
    pub rule: u64,
    pub terminal: u64,
    pub expired: u64,
    pub gone: u64,
}

impl Approvals {
    fn add(&mut self, outcome: &str) {
        match outcome {
            "allow" => self.allow += 1,
            "deny" => self.deny += 1,
            "rule" => self.rule += 1,
            "terminal" => self.terminal += 1,
            "expired" => self.expired += 1,
            "gone" => self.gone += 1,
            _ => {}
        }
    }

    pub fn total(&self) -> u64 {
        self.allow + self.deny + self.rule + self.terminal + self.expired + self.gone
    }

    /// A rule allowed the request; a click on Allow did the same.
    pub fn allowed(&self) -> u64 {
        self.allow + self.rule
    }

    /// Resolved away from a click: the terminal, expiry, or the agent leaving.
    pub fn unattended(&self) -> u64 {
        self.terminal + self.expired + self.gone
    }

    pub fn denied(&self) -> u64 {
        self.deny
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkRow {
    pub sessions: u64,
    pub errors: u64,
    pub worked_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessRow {
    pub harness: String,
    #[serde(flatten)]
    pub work: WorkRow,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineRow {
    pub machine: String,
    /// The machine's own label, from the registry's machines; the id when unknown.
    pub label: String,
    #[serde(flatten)]
    pub work: WorkRow,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRow {
    pub project: String,
    #[serde(flatten)]
    pub work: WorkRow,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayRow {
    pub date: String,
    pub sessions: u64,
    pub errors: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Longest {
    pub seconds: u64,
    pub harness: String,
    pub machine: String,
    pub project: String,
}

/// One range's answer: the contract's `Stats` object.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub range: String,
    pub from: String,
    pub to: String,
    pub totals: Totals,
    pub by_harness: Vec<HarnessRow>,
    pub by_machine: Vec<MachineRow>,
    pub by_project: Vec<ProjectRow>,
    pub by_day: Vec<DayRow>,
    pub busiest_hour: Option<u32>,
    pub longest_session: Option<Longest>,
}

impl Summary {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// The two or three plain sentences `Week` adds. Fixed templates and
    /// numbers only; an empty week says so and nothing else.
    pub fn facts(&self) -> Vec<String> {
        let approvals = self.totals.approvals.total();
        if self.totals.sessions == 0 && approvals == 0 && self.totals.questions == 0 {
            return vec!["No activity this week.".to_string()];
        }
        let mut facts = Vec::new();
        if let Some(top) = self.by_machine.first() {
            facts.push(format!("Most of the work was on {}", top.label));
        }
        if approvals > 0 {
            let a = &self.totals.approvals;
            let count = if approvals == 1 { "1 approval".to_string() } else { format!("{approvals} approvals") };
            facts.push(if a.denied() == 0 && a.unattended() == 0 {
                format!("{count}, all allowed")
            } else if a.allowed() == 0 && a.denied() == 0 {
                format!("{count}, all in the terminal")
            } else {
                let mut text = format!("{count}, {} allowed", a.allowed());
                if a.denied() > 0 {
                    text.push_str(&format!(", {} denied", a.denied()));
                }
                if a.unattended() > 0 {
                    text.push_str(&format!(", {} in the terminal", a.unattended()));
                }
                text
            });
        }
        if self.totals.sessions > 0 {
            let n = self.totals.sessions;
            let sessions = if n == 1 { "1 session".to_string() } else { format!("{n} sessions") };
            facts.push(if self.totals.worked_seconds < 60 {
                sessions
            } else {
                format!("{sessions}, {} with agents", format_duration(self.totals.worked_seconds))
            });
        }
        facts.truncate(3);
        facts
    }
}

/// "48 min", "6 h 48 min", "2 h".
pub fn format_duration(seconds: u64) -> String {
    let minutes = (seconds + 30) / 60;
    if minutes < 60 {
        return format!("{minutes} min");
    }
    let hours = minutes / 60;
    let rest = minutes % 60;
    if rest == 0 {
        format!("{hours} h")
    } else {
        format!("{hours} h {rest} min")
    }
}

/// One range of events, as the contract's Stats object.
///
/// `first_day` is where the bar chart starts for `all` (the earliest event's
/// local day); every other range starts at its own first day. `to_date` is the
/// last day the range covers.
pub fn summarize(events: &[Event], window: &Window, range: &str, first_day: Option<LocalDate>, machines: &[(String, String)]) -> Summary {
    let mut totals = Totals::default();
    let mut harnesses: BTreeMap<String, WorkRow> = BTreeMap::new();
    let mut machines_by_id: BTreeMap<String, WorkRow> = BTreeMap::new();
    let mut projects: BTreeMap<String, WorkRow> = BTreeMap::new();
    let mut days: HashMap<String, (u64, u64)> = HashMap::new();
    let mut hours: HashMap<u32, u64> = HashMap::new();
    let mut longest: Option<(u64, &Event)> = None;

    for event in events.iter().filter(|event| event.at >= window.from && event.at < window.to) {
        match event.kind.as_str() {
            "finish" | "error" => {
                let seconds = event.duration_secs.unwrap_or(0).max(0) as u64;
                let error = event.kind == "error";
                if error {
                    totals.errors += 1;
                } else {
                    totals.sessions += 1;
                }
                totals.worked_seconds += seconds;
                if let Some(day) = clock::local(event.at) {
                    let entry = days.entry(clock::date_key(day)).or_default();
                    if error {
                        entry.1 += 1;
                    } else {
                        entry.0 += 1;
                    }
                }
                if let Some(hour) = clock::local_hour(event.at) {
                    *hours.entry(hour).or_default() += 1;
                }
                let row = |map: &mut BTreeMap<String, WorkRow>, key: &str| {
                    let row = map.entry(key.to_string()).or_insert_with(WorkRow::default);
                    if error {
                        row.errors += 1;
                    } else {
                        row.sessions += 1;
                    }
                    row.worked_seconds += seconds;
                };
                if let Some(key) = event.harness.as_deref() {
                    row(&mut harnesses, key);
                }
                if let Some(key) = event.machine.as_deref() {
                    row(&mut machines_by_id, key);
                }
                if let Some(key) = event.project.as_deref() {
                    row(&mut projects, key);
                }
                if longest.as_ref().map_or(true, |(best, _)| seconds > *best) {
                    longest = Some((seconds, event));
                }
            }
            "decision" => totals.approvals.add(event.outcome.as_deref().unwrap_or_default()),
            // Only an answered question is recorded, but a file may hold any.
            "question" if event.outcome.as_deref() == Some("answered") => totals.questions += 1,
            _ => {}
        }
    }
    totals.hours_worked = ((totals.worked_seconds as f64 / 360.0).round()) / 10.0;

    let by_harness = sorted_harnesses(harnesses);
    let by_machine = sorted_machines(machines_by_id, machines);
    let by_project = sorted_projects(projects);
    let by_day = day_rows(&days, first_day.unwrap_or(window.from_date), window.to_date);
    let busiest_hour = hours.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|(hour, _)| hour);
    let longest_session = longest.map(|(seconds, event)| Longest {
        seconds,
        harness: event.harness.clone().unwrap_or_default(),
        machine: event.machine.clone().unwrap_or_default(),
        project: event.project.clone().unwrap_or_default(),
    });

    Summary {
        range: range.to_string(),
        from: clock::date_key(first_day.unwrap_or(window.from_date)),
        to: clock::date_key(window.to_date),
        totals,
        by_harness,
        by_machine,
        by_project,
        by_day,
        busiest_hour,
        longest_session,
    }
}

fn sorted_work(rows: BTreeMap<String, WorkRow>) -> Vec<(String, WorkRow)> {
    let mut rows: Vec<(String, WorkRow)> = rows.into_iter().collect();
    rows.sort_by(|a, b| b.1.sessions.cmp(&a.1.sessions).then_with(|| a.0.cmp(&b.0)));
    rows
}

fn sorted_harnesses(rows: BTreeMap<String, WorkRow>) -> Vec<HarnessRow> {
    sorted_work(rows).into_iter().map(|(harness, work)| HarnessRow { harness, work }).collect()
}

fn sorted_machines(rows: BTreeMap<String, WorkRow>, machines: &[(String, String)]) -> Vec<MachineRow> {
    sorted_work(rows)
        .into_iter()
        .map(|(machine, work)| {
            let label = machines
                .iter()
                .find(|(id, _)| *id == machine)
                .map(|(_, label)| label.clone())
                .unwrap_or_else(|| machine.clone());
            MachineRow { machine, label, work }
        })
        .collect()
}

fn sorted_projects(rows: BTreeMap<String, WorkRow>) -> Vec<ProjectRow> {
    sorted_work(rows).into_iter().map(|(project, work)| ProjectRow { project, work }).collect()
}

/// Every local day from `first` through `to`, zeros included, for the chart.
fn day_rows(days: &HashMap<String, (u64, u64)>, first: LocalDate, to: LocalDate) -> Vec<DayRow> {
    let mut rows = Vec::new();
    if clock::date_key(first) > clock::date_key(to) {
        return rows;
    }
    let mut day = first;
    // A range can only be this long if the clock or the file is wrong.
    for _ in 0..(366 * 20) {
        let key = clock::date_key(day);
        let (sessions, errors) = days.get(&key).copied().unwrap_or((0, 0));
        rows.push(DayRow { date: key, sessions, errors });
        if (day.year, day.month, day.day) == (to.year, to.month, to.day) {
            break;
        }
        let Some(next) = clock::add_days(day, 1) else { break };
        day = next;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: u32) -> LocalDate {
        // Only used for chart bounds; the weekday is not read by the summary.
        LocalDate { year: 2026, month: 12, day, wday: 2 }
    }

    fn event(kind: &str, at: i64) -> Event {
        Event {
            kind: kind.into(),
            at,
            harness: Some("claude".into()),
            machine: Some("local".into()),
            project: Some("coucou".into()),
            duration_secs: None,
            outcome: None,
        }
    }

    fn finish(at: i64, seconds: i64) -> Event {
        Event { duration_secs: Some(seconds), ..event("finish", at) }
    }

    fn decision(at: i64, outcome: &str) -> Event {
        Event { outcome: Some(outcome.into()), ..event("decision", at) }
    }

    fn window() -> Window {
        Window { from: 0, to: 1_000, from_date: day(1), to_date: day(3) }
    }

    #[test]
    fn totals_and_rows_come_from_the_events_in_the_window() {
        let events = vec![
            finish(100, 3_600),
            Event { harness: Some("codex".into()), ..finish(200, 1_800) },
            Event { kind: "error".into(), ..finish(300, 600) },
            decision(400, "allow"),
            decision(500, "deny"),
            decision(600, "rule"),
            decision(700, "terminal"),
            Event { kind: "question".into(), outcome: Some("answered".into()), ..event("question", 800) },
            // Outside the window: not any of these numbers.
            finish(2_000, 9_999),
        ];
        let summary = summarize(
            &events,
            &window(),
            "week",
            None,
            &[("local".into(), "This computer".into())],
        );
        assert_eq!(summary.totals.sessions, 2);
        assert_eq!(summary.totals.errors, 1);
        assert_eq!(summary.totals.worked_seconds, 6_000);
        assert_eq!(summary.totals.hours_worked, 1.7);
        assert_eq!(summary.totals.approvals.allow, 1);
        assert_eq!(summary.totals.approvals.deny, 1);
        assert_eq!(summary.totals.approvals.rule, 1);
        assert_eq!(summary.totals.approvals.terminal, 1);
        assert_eq!(summary.totals.questions, 1);
        // Sessions first; the machine carries its label.
        assert_eq!(summary.by_harness[0].harness, "claude");
        assert_eq!(summary.by_harness[0].work.sessions, 1, "the error is not a finish");
        assert_eq!(summary.by_harness[0].work.errors, 1);
        assert_eq!(summary.by_machine[0].label, "This computer");
        assert_eq!(summary.by_project[0].project, "coucou");
        assert_eq!(summary.longest_session.as_ref().map(|l| l.seconds), Some(3_600));
        assert_eq!(summary.from, "2026-12-01");
        assert_eq!(summary.to, "2026-12-03");
    }

    #[test]
    fn the_chart_has_a_row_per_day_even_when_nothing_happened() {
        let summary = summarize(&[], &window(), "week", None, &[]);
        assert_eq!(summary.by_day.len(), 3);
        assert_eq!(summary.by_day[0].date, "2026-12-01");
        assert_eq!(summary.by_day[0].sessions, 0);
        assert_eq!(summary.totals.hours_worked, 0.0);
        assert!(summary.busiest_hour.is_none());
        assert!(summary.longest_session.is_none());
        assert!(summary.by_harness.is_empty());
    }

    #[test]
    fn the_busiest_hour_is_the_earliest_of_a_tie() {
        let start = clock::local_epoch(2026, 12, 4, 0, 0).expect("local midnight");
        let window = Window {
            from: start,
            to: start + 86_400,
            from_date: clock::local(start).expect("a date"),
            to_date: clock::local(start).expect("a date"),
        };
        // Two sessions at 09:00 and two at 10:00: the hour is the earliest.
        let at_nine = clock::local_epoch(2026, 12, 4, 9, 0).expect("09:00");
        let at_ten = clock::local_epoch(2026, 12, 4, 10, 0).expect("10:00");
        let events = vec![finish(at_nine, 10), finish(at_nine + 60, 10), finish(at_ten, 10), finish(at_ten + 60, 10)];
        let summary = summarize(&events, &window, "today", None, &[]);
        assert_eq!(summary.busiest_hour, Some(9));
    }

    #[test]
    fn facts_are_plain_templates_with_numbers() {
        let mut summary = summarize(&[], &window(), "week", None, &[]);
        assert_eq!(summary.facts(), ["No activity this week."]);

        let events = vec![
            finish(100, 3_600),
            finish(110, 3_600),
            decision(120, "allow"),
            decision(130, "rule"),
        ];
        summary = summarize(&events, &window(), "week", None, &[("local".into(), "PCKR258".into())]);
        assert_eq!(
            summary.facts(),
            [
                "Most of the work was on PCKR258",
                "2 approvals, all allowed",
                "2 sessions, 2 h with agents",
            ]
        );

        // Denials and the terminal are named when there are some.
        let mixed = vec![finish(100, 60), decision(110, "allow"), decision(120, "deny"), decision(130, "terminal")];
        let summary = summarize(&mixed, &window(), "week", None, &[("local".into(), "This computer".into())]);
        assert_eq!(
            summary.facts(),
            [
                "Most of the work was on This computer",
                "3 approvals, 1 allowed, 1 denied, 1 in the terminal",
                "1 session, 1 min with agents",
            ]
        );
    }

    #[test]
    fn durations_are_short_and_readable() {
        assert_eq!(format_duration(0), "0 min");
        assert_eq!(format_duration(59), "1 min");
        assert_eq!(format_duration(2_700), "45 min");
        assert_eq!(format_duration(3_600), "1 h");
        assert_eq!(format_duration(24_480), "6 h 48 min");
    }
}
