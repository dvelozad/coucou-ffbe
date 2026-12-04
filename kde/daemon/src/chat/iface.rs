//! `org.coucou.Chat1` (kde/dbus/org.coucou.Chat1.xml): a thin adapter.
//!
//! Each method either does the caller check the contract requires and hands the
//! work to [`super::Chat`], or reads. The rules — streaming order, one turn at
//! a time, persistence — live in `mod.rs`, so a call over the bus and a test
//! take the same path.

use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{interface, DBusError};

use super::{Chat, Failure, Signal};

/// The contract's errors (CONTRACT.md). The message goes to the caller; the
/// daemon's log never carries chat text, a path or a secret.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum BusError {
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
}

impl From<Failure> for BusError {
    fn from(error: Failure) -> Self {
        match error {
            Failure::NotFound(message) => BusError::NotFound(message),
            Failure::Invalid(message) => BusError::Invalid(message),
            Failure::Unavailable(message) => BusError::Unavailable(message),
        }
    }
}

pub struct Chat1 {
    app: Arc<Chat>,
}

impl Chat1 {
    pub(crate) fn new(app: Arc<Chat>) -> Self {
        Chat1 { app }
    }
}

#[interface(name = "org.coucou.Chat1")]
impl Chat1 {
    /// Every model the chat can use now: JSON array of ChatModel.
    #[zbus(name = "Models")]
    async fn models(&self) -> String {
        serde_json::to_string(&self.app.models().await).unwrap_or_else(|_| "[]".to_string())
    }

    /// What one provider can run (contract 1.8): a JSON array of
    /// [{ id, label, current }]. `provider` is a ChatModel's `provider` field;
    /// an unknown one is org.coucou.Error.NotFound.
    #[zbus(name = "ModelsOf")]
    async fn models_of(&self, provider: String) -> Result<String, BusError> {
        let rows = self.app.models_of(&provider).await?;
        Ok(serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string()))
    }

    /// The persona every provider is given (contract 1.8): the text itself,
    /// empty when the user set none.
    #[zbus(name = "Persona")]
    async fn persona(&self) -> String {
        self.app.persona()
    }

    /// Remember the persona. Caller-checked.
    #[zbus(name = "SetPersona")]
    async fn set_persona(
        &self,
        #[zbus(header)] header: Header<'_>,
        text: String,
    ) -> Result<(), BusError> {
        if !crate::caller::allowed(&header, "Chat1.SetPersona").await {
            return Err(BusError::Refused("only Coucou's own windows may set the chat persona".into()));
        }
        Ok(self.app.set_persona(&text)?)
    }

    /// Drop the last answer and answer the last question again (contract 1.8).
    /// Returns the new turn id; the answer streams like Send's. Caller-checked.
    #[zbus(name = "Regenerate")]
    async fn regenerate(
        &self,
        #[zbus(header)] header: Header<'_>,
        conversation: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Chat1.Regenerate").await {
            return Err(BusError::Refused("only Coucou's own windows may regenerate an answer".into()));
        }
        Ok(self.app.regenerate(&conversation).await?)
    }

    /// The saved conversations, newest first (contract 1.6):
    /// [{ id, title, turns, updatedAt }].
    #[zbus(name = "Conversations")]
    async fn conversations(&self) -> String {
        self.app.conversations()
    }

    /// The conversation so far: a ChatHistory. "" is the main one.
    #[zbus(name = "History")]
    async fn history(&self, conversation: String) -> Result<String, BusError> {
        Ok(self.app.history(&conversation)?)
    }

    /// One user turn. Returns the turn id at once; the answer streams as Delta,
    /// then Done or Failed. Caller-checked.
    #[zbus(name = "Send")]
    async fn send(
        &self,
        #[zbus(header)] header: Header<'_>,
        conversation: String,
        text: String,
        attachments: Vec<String>,
        model: String,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Chat1.Send").await {
            return Err(BusError::Refused("only Coucou's own windows may send chat messages".into()));
        }
        Ok(self.app.send(&conversation, text, attachments, &model).await?)
    }

    #[zbus(name = "Stop")]
    async fn stop(&self, turn: String) {
        self.app.stop(&turn).await;
    }

    /// Start a new conversation in place of this one. Caller-checked.
    #[zbus(name = "Reset")]
    async fn reset(
        &self,
        #[zbus(header)] header: Header<'_>,
        conversation: String,
    ) -> Result<(), BusError> {
        if !crate::caller::allowed(&header, "Chat1.Reset").await {
            return Err(BusError::Refused("only Coucou's own windows may reset a conversation".into()));
        }
        Ok(self.app.reset(&conversation).await?)
    }

    /// Remember the model choice. Caller-checked.
    #[zbus(name = "SetModel")]
    async fn set_model(
        &self,
        #[zbus(header)] header: Header<'_>,
        model: String,
    ) -> Result<(), BusError> {
        if !crate::caller::allowed(&header, "Chat1.SetModel").await {
            return Err(BusError::Refused("only Coucou's own windows may choose the chat model".into()));
        }
        Ok(self.app.set_model(&model)?)
    }

    #[zbus(signal, name = "Delta")]
    async fn delta(emitter: &SignalEmitter<'_>, turn: &str, text: &str) -> zbus::Result<()>;

    /// json: {turn, model, text, usage?}
    #[zbus(signal, name = "Done")]
    async fn done(emitter: &SignalEmitter<'_>, turn: &str, json: &str) -> zbus::Result<()>;

    #[zbus(signal, name = "Failed")]
    async fn failed(emitter: &SignalEmitter<'_>, turn: &str, error: &str) -> zbus::Result<()>;
}

pub(crate) async fn emit(emitter: &SignalEmitter<'_>, signal: &Signal) {
    let result = match signal {
        Signal::Delta { turn, text } => Chat1::delta(emitter, turn, text).await,
        Signal::Done { turn, json } => Chat1::done(emitter, turn, json).await,
        Signal::Failed { turn, error } => Chat1::failed(emitter, turn, error).await,
    };
    if let Err(error) = result {
        eprintln!("chat: a signal was not emitted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_matches_the_frozen_xml() {
        // The contract file is the source of truth; this fails if a method or
        // signal is renamed, dropped or served without being declared.
        let xml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dbus/org.coucou.Chat1.xml"),
        )
        .expect("the frozen contract");
        let iface = Chat1::new(super::super::test_chat());
        let mut introspected = String::new();
        zbus::object_server::Interface::introspect_to_writer(&iface, &mut introspected, 0);

        let contract = contract_members(&xml);
        for (kind, name) in &contract {
            let needle = format!("<{kind} name=\"{name}\"");
            assert!(
                introspected.contains(&needle),
                "{kind} {name} is in the contract but not served:\n{introspected}"
            );
        }
        for line in introspected.lines().map(str::trim) {
            for kind in ["method", "signal"] {
                if let Some(rest) = line.strip_prefix(&format!("<{kind} name=\"")) {
                    let name = rest.split('"').next().unwrap_or_default();
                    assert!(
                        contract.iter().any(|(k, n)| *k == kind && *n == name),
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
    fn the_errors_are_under_the_daemons_name() {
        use zbus::DBusError;
        assert_eq!(BusError::Invalid("x".into()).name().as_str(), "org.coucou.Error.Invalid");
        assert_eq!(BusError::Refused("x".into()).name().as_str(), "org.coucou.Error.Refused");
        assert_eq!(BusError::Unavailable("x".into()).name().as_str(), "org.coucou.Error.Unavailable");
        assert_eq!(BusError::from(Failure::NotFound("x".into())).name().as_str(), "org.coucou.Error.NotFound");
    }
}
