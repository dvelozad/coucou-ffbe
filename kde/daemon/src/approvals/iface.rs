//! `org.coucou.Approvals1` (kde/dbus/org.coucou.Approvals1.xml): a thin adapter.
//!
//! Every method here does two things only: run the caller check the contract asks
//! for, and hand the work to [`Approvals`]. The rules live in `queue.rs`, so a
//! decision made over the bus and one made by a test take the same path.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use zbus::interface;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use super::one_line;
use super::Approvals;

pub struct Approvals1 {
    app: Arc<Approvals>,
}

impl Approvals1 {
    pub(crate) fn new(app: Arc<Approvals>) -> Self {
        Self { app }
    }
}

#[interface(name = "org.coucou.Approvals1")]
impl Approvals1 {
    /// Requests waiting now: a JSON array of Request.
    #[zbus(name = "Pending")]
    async fn pending(&self) -> String {
        self.app.pending_json().await
    }

    #[zbus(name = "RegisterPresenter")]
    async fn register_presenter(&self, surface: String, #[zbus(header)] header: Header<'_>) -> String {
        // Only a UI may hold a presenter token: without one nothing can be
        // shown or decided. A refused caller gets an empty token, which every
        // later call rejects.
        if !crate::caller::allowed(&header, "Approvals1.RegisterPresenter").await {
            return String::new();
        }
        self.app.register(&surface).await
    }

    #[zbus(name = "Heartbeat")]
    async fn heartbeat(&self, token: String) {
        self.app.heartbeat(&token).await;
    }

    #[zbus(name = "UnregisterPresenter")]
    async fn unregister_presenter(&self, token: String) {
        self.app.unregister(&token).await;
    }

    #[zbus(name = "Shown")]
    async fn shown(&self, token: String, request: String) {
        if !self.app.shown(&token, &request).await {
            eprintln!(
                "approvals: Shown refused id={} (no live presenter, unknown request, or past 800 ms)",
                one_line(&request, 32)
            );
        }
    }

    #[zbus(name = "Decide")]
    async fn decide(
        &self,
        #[zbus(header)] header: Header<'_>,
        token: String,
        request: String,
        decision: String,
        evidence: String,
    ) -> bool {
        if !crate::caller::allowed(&header, "Approvals1").await {
            refuse(&header, "Decide", &request, "caller");
            return false;
        }
        let seen = Evidence::parse(&evidence);
        match self.app.decide(&token, &request, &decision).await {
            Some(delay) => {
                log_decision(&header, &request, one_line(decision.trim(), 8), &seen, delay);
                true
            }
            // A refusal is logged without the command: the reason is enough to
            // trace a wrong decision, and the command is the user's business.
            None => {
                refuse(&header, "Decide", &request, "token, state, or under 600 ms");
                false
            }
        }
    }

    #[zbus(name = "Answer")]
    async fn answer(
        &self,
        #[zbus(header)] header: Header<'_>,
        token: String,
        request: String,
        answers: String,
        evidence: String,
    ) -> bool {
        if !crate::caller::allowed(&header, "Approvals1").await {
            refuse(&header, "Answer", &request, "caller");
            return false;
        }
        let parsed = match serde_json::from_str::<Value>(&answers) {
            Ok(v) if v.is_object() => v,
            _ => {
                refuse(&header, "Answer", &request, "answers is not a JSON object");
                return false;
            }
        };
        let seen = Evidence::parse(&evidence);
        match self.app.answer(&token, &request, &parsed).await {
            Some(delay) => {
                log_decision(&header, &request, "answered".to_string(), &seen, delay);
                true
            }
            None => {
                refuse(&header, "Answer", &request, "token, kind, state, or under 600 ms");
                false
            }
        }
    }

    /// DecideAlways: allow this request with a click and record a rule for exactly
    /// this request (CONTRACT.md 1.6). The reply is always JSON:
    /// `{"allowed": bool, "rule": Rule|null, "why": string}`; allowed is true even
    /// when no rule could be made, because the click still allowed the request.
    #[zbus(name = "DecideAlways")]
    async fn decide_always(
        &self,
        #[zbus(header)] header: Header<'_>,
        token: String,
        request: String,
        evidence: String,
    ) -> String {
        if !crate::caller::allowed(&header, "Approvals1").await {
            refuse(&header, "DecideAlways", &request, "caller");
            return refused_reply("caller");
        }
        let seen = Evidence::parse(&evidence);
        let outcome = self.app.decide_always(&token, &request).await;
        if outcome.allowed {
            log_always(&header, &request, &outcome, &seen);
        } else {
            // The why comes from the queue and says nothing about the command.
            refuse(&header, "DecideAlways", &request, &outcome.why);
        }
        outcome.json()
    }

    /// AnswerText: a question's "Other…" — the text the user typed, as the
    /// answers map for the request's one question (CONTRACT.md 1.6). The text is
    /// never logged.
    #[zbus(name = "AnswerText")]
    async fn answer_text(
        &self,
        #[zbus(header)] header: Header<'_>,
        token: String,
        request: String,
        text: String,
        evidence: String,
    ) -> bool {
        if !crate::caller::allowed(&header, "Approvals1").await {
            refuse(&header, "AnswerText", &request, "caller");
            return false;
        }
        let seen = Evidence::parse(&evidence);
        match self.app.answer_text(&token, &request, &text).await {
            Some(delay) => {
                log_decision(&header, &request, "answered-text".to_string(), &seen, delay);
                true
            }
            None => {
                refuse(
                    &header,
                    "AnswerText",
                    &request,
                    "token, kind, one question, state, or under 600 ms",
                );
                false
            }
        }
    }

    /// The recorded allow rules, a JSON array of Rule. Read-only, like Pending:
    /// every surface may show what is allowed.
    #[zbus(name = "Rules")]
    async fn rules(&self) -> String {
        self.app.rules_json()
    }

    /// RemoveRule: forget one rule. Caller-checked, because it changes what is
    /// allowed without a card.
    #[zbus(name = "RemoveRule")]
    async fn remove_rule(&self, #[zbus(header)] header: Header<'_>, id: String) -> bool {
        if !crate::caller::allowed(&header, "Approvals1.RemoveRule").await {
            refuse(&header, "RemoveRule", &id, "caller");
            return false;
        }
        let removed = self.app.remove_rule(&id);
        eprintln!(
            "approvals: RemoveRule id={} removed={removed} caller={}",
            one_line(&id, 32),
            header.sender().map(|s| s.as_str()).unwrap_or("?")
        );
        removed
    }

    #[zbus(name = "HandBack")]
    async fn hand_back(&self, token: String, request: String) {
        if !self.app.hand_back(&token, &request).await {
            eprintln!("approvals: HandBack refused id={} (no presenter or card not shown)", one_line(&request, 32));
        }
    }

    /// A surface that can show cards: `Requested(json)`.
    #[zbus(signal, name = "Requested")]
    async fn requested(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

    /// outcome: allow | deny | answered | terminal | expired | gone.
    #[zbus(signal, name = "Resolved")]
    async fn resolved(emitter: &SignalEmitter<'_>, request: &str, outcome: &str, by: &str) -> zbus::Result<()>;
}

pub(crate) async fn emit_requested(emitter: &SignalEmitter<'_>, json: &str) {
    if let Err(err) = Approvals1::requested(emitter, json).await {
        eprintln!("approvals: Requested not emitted: {err}");
    }
}

pub(crate) async fn emit_resolved(emitter: &SignalEmitter<'_>, request: &str, outcome: &str, by: &str) {
    if let Err(err) = Approvals1::resolved(emitter, request, outcome, by).await {
        eprintln!("approvals: Resolved not emitted: {err}");
    }
}

/// CONTRACT.md, "Caller check": `Decide`, `DecideAlways`, `Answer`,
/// `AnswerText` and `RemoveRule` act on an agent or on what it may run, so only
/// Coucou's own UI binaries may call them. The check itself (pid → `/proc/<pid>/exe`
/// against the allow-list, never an interpreter) lives in `crate::caller`; every
/// call is logged with its sender, and decisions with their click evidence.

fn refuse(header: &Header<'_>, method: &str, request: &str, why: &str) {
    eprintln!(
        "approvals: refused {method} id={} caller={} why={why}",
        one_line(request, 32),
        header.sender().map(|s| s.as_str()).unwrap_or("?")
    );
}

/// The reply `DecideAlways` gives when nothing was allowed. A JSON object in
/// every case, so a UI has one shape to read.
fn refused_reply(why: &str) -> String {
    serde_json::json!({ "allowed": false, "rule": null, "why": why }).to_string()
}

/// One line per "always" decision: the rule it made (or why not), the surface,
/// the pointer and the delay the daemon measured. The command is not logged.
fn log_always(header: &Header<'_>, request: &str, outcome: &super::AlwaysResult, evidence: &Evidence) {
    eprintln!(
        "approvals: decision id={} outcome=allow+rule rule={} why={} surface={} pointer={} delay={}ms caller={}",
        one_line(request, 32),
        outcome.rule.as_ref().map(|r| one_line(&r.id, 32)).unwrap_or_else(|| "-".to_string()),
        one_line(&outcome.why, 60),
        evidence.surface.as_deref().unwrap_or("?"),
        evidence.pointer,
        outcome.delay.unwrap_or_default().as_millis(),
        header.sender().map(|s| s.as_str()).unwrap_or("?"),
    );
}

/// The click evidence: logged, never acted on (CONTRACT.md, ClickEvidence).
#[derive(Debug, Default)]
struct Evidence {
    surface: Option<String>,
    pointer: String,
    ms_since_shown: Option<u64>,
}

impl Evidence {
    fn parse(raw: &str) -> Self {
        // Evidence arrives from the bus: bound it before parsing.
        if raw.len() > 4096 {
            return Evidence { pointer: "?".into(), ..Evidence::default() };
        }
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            return Evidence { pointer: "?".into(), ..Evidence::default() };
        };
        let Some(map) = value.as_object() else {
            return Evidence { pointer: "?".into(), ..Evidence::default() };
        };
        let pointer = match map.get("pointer").and_then(Value::as_str) {
            Some(p @ ("mouse" | "touch" | "pen" | "keyboard")) => p.to_string(),
            _ => "?".to_string(),
        };
        Evidence {
            surface: map.get("surface").and_then(Value::as_str).map(|s| one_line(s, 32)).filter(|s| !s.is_empty()),
            pointer,
            ms_since_shown: map.get("msSinceShown").and_then(Value::as_u64),
        }
    }
}

/// One line per decision: request, outcome, surface, pointer, and the delay the
/// daemon measured itself (the evidence's own number is recorded too, since a
/// surface and the daemon disagreeing is exactly what the log is for).
fn log_decision(header: &Header<'_>, request: &str, outcome: String, evidence: &Evidence, delay: Duration) {
    eprintln!(
        "approvals: decision id={} outcome={} surface={} pointer={} delay={}ms evidence_ms={} caller={}",
        one_line(request, 32),
        one_line(&outcome, 16),
        evidence.surface.as_deref().unwrap_or("?"),
        evidence.pointer,
        delay.as_millis(),
        evidence.ms_since_shown.map(|ms| ms.to_string()).unwrap_or_else(|| "?".into()),
        header.sender().map(|s| s.as_str()).unwrap_or("?"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth; this test fails if a method
        // or signal is renamed, dropped or never declared.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Approvals1.xml"),
        )
        .expect("the frozen contract");
        let app = Arc::new(Approvals::new(Arc::new(crate::registry::Registry::default()), Default::default()));
        let iface = Approvals1::new(app);
        let mut introspected = String::new();
        zbus::object_server::Interface::introspect_to_writer(&iface, &mut introspected, 0);
        for (kind, name) in contract_members(&xml) {
            let needle = format!("<{kind} name=\"{name}\"");
            assert!(
                introspected.contains(&needle),
                "{kind} {name} is in the contract but not served:\n{introspected}"
            );
        }
        // And nothing extra: every served method and signal is in the contract.
        for line in introspected.lines().map(str::trim) {
            for kind in ["method", "signal"] {
                if let Some(rest) = line.strip_prefix(&format!("<{kind} name=\"")) {
                    let name = rest.split('"').next().unwrap_or_default();
                    assert!(
                        contract_members(&xml).iter().any(|(k, n)| *k == kind && *n == name),
                        "served but not in the contract: {kind} {name}"
                    );
                }
            }
        }
    }

    /// `(method|signal, name)` from the contract XML, without a parser dependency.
    fn contract_members(xml: &str) -> Vec<(&'static str, String)> {
        let mut members = Vec::new();
        for kind in ["method", "signal"] {
            let marker = format!("<{kind} name=\"");
            let mut rest = xml;
            while let Some(at) = rest.find(&marker) {
                rest = &rest[at + marker.len()..];
                if let Some(end) = rest.find('"') {
                    let static_kind = if kind == "method" { "method" } else { "signal" };
                    members.push((static_kind, rest[..end].to_string()));
                }
            }
        }
        members
    }

    #[test]
    fn evidence_is_parsed_defensively() {
        let e = Evidence::parse(r#"{"surface":"widget\nX","pointer":"mouse","msSinceShown":1840,"x":412,"y":88}"#);
        assert_eq!(e.surface.as_deref(), Some("widget X"));
        assert_eq!(e.pointer, "mouse");
        assert_eq!(e.ms_since_shown, Some(1840));

        for bad in ["", "not json", "[]", r#"{"pointer":"laser"}"#] {
            let e = Evidence::parse(bad);
            assert_eq!(e.pointer, "?", "{bad:?}");
            assert!(e.surface.is_none());
        }
        assert!(Evidence::parse(&"x".repeat(5000)).surface.is_none());
    }
}
