//! `org.coucou.Voice1` (kde/dbus/org.coucou.Voice1.xml): a thin adapter over
//! [`Voice`]. The caller check is the contract's (CONTRACT.md, "Caller check"),
//! and only the two methods the XML marks caller-checked carry it: starting a
//! dictation (which will paste or type into a program) and filing a transcript
//! into a project (which writes outside the daemon's own folders).

use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{interface, DBusError};

use super::{Failure as Inner, Voice};

/// The contract's errors (CONTRACT.md). The message is for the caller; a
/// transcript never appears in one.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.coucou.Error")]
pub enum BusError {
    NotFound(String),
    Refused(String),
    Invalid(String),
    Unavailable(String),
    Stale(String),
}

impl From<Inner> for BusError {
    fn from(error: Inner) -> Self {
        match error {
            Inner::NotFound(message) => BusError::NotFound(message),
            Inner::Refused(message) => BusError::Refused(message),
            Inner::Invalid(message) => BusError::Invalid(message),
            Inner::Unavailable(message) => BusError::Unavailable(message),
            Inner::Stale(message) => BusError::Stale(message),
        }
    }
}

pub struct Voice1 {
    voice: Arc<Voice>,
}

impl Voice1 {
    pub(super) fn new(voice: Arc<Voice>) -> Self {
        Voice1 { voice }
    }
}

#[interface(name = "org.coucou.Voice1")]
impl Voice1 {
    /// A VoiceStatus (JSON). Safe: it carries states, counts and the model
    /// name, never a transcript.
    #[zbus(name = "Status")]
    async fn status(&self) -> String {
        self.voice.status().await
    }

    /// Starts a dictation to `""` (Hex pastes at the focus), `chat`, or
    /// `session:<id>` (typed into that session's pane, not submitted).
    #[zbus(name = "StartDictation")]
    async fn start_dictation(
        &self,
        target: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), BusError> {
        if !crate::caller::allowed(&header, "Voice1.StartDictation").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice
            .start_dictation(&target)
            .await
            .map_err(Into::into)
    }

    /// Stops and delivers to the target given at start. A VoiceResult (JSON).
    #[zbus(name = "StopDictation")]
    async fn stop_dictation(&self) -> String {
        self.voice.stop_dictation().await
    }

    #[zbus(name = "CancelDictation")]
    async fn cancel_dictation(&self) -> Result<(), BusError> {
        self.voice.cancel_dictation().await.map_err(Into::into)
    }

    /// Hex's retained dictations as a JSON array of `{at, app, chars, words}`,
    /// with `text` only when `withText` is true.
    #[zbus(name = "History")]
    async fn history(
        &self,
        query: String,
        limit: u32,
        with_text: bool,
    ) -> Result<String, BusError> {
        self.voice
            .history(&query, limit, with_text)
            .await
            .map_err(Into::into)
    }

    /// Hex's meetings as a JSON array of `{id, title, startedAt, minutes}`.
    #[zbus(name = "Meetings")]
    async fn meetings(&self, query: String, limit: u32) -> Result<String, BusError> {
        self.voice.meetings(&query, limit).await.map_err(Into::into)
    }

    #[zbus(name = "RecordMeeting")]
    async fn record_meeting(&self) -> Result<(), BusError> {
        self.voice.record_meeting().await.map_err(Into::into)
    }

    #[zbus(name = "StopMeeting")]
    async fn stop_meeting(&self) -> Result<(), BusError> {
        self.voice.stop_meeting().await.map_err(Into::into)
    }

    /// Exports the transcript as Markdown and files it through
    /// `Storage1.FileTo`. Caller-checked: it writes outside the daemon's folders.
    #[zbus(name = "MeetingToProject")]
    async fn meeting_to_project(
        &self,
        meeting: String,
        project: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Voice1.MeetingToProject").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice
            .meeting_to_project(&meeting, &project)
            .await
            .map_err(Into::into)
    }

    /// Opens Hex's own window at a pane (`""` for its default).
    #[zbus(name = "OpenHex")]
    async fn open_hex(&self, pane: String) -> Result<(), BusError> {
        self.voice.open_hex(&pane).await.map_err(Into::into)
    }

    /// Hex's state changed: a VoiceStatus (JSON). Never carries text.
    #[zbus(signal, name = "StateChanged")]
    pub(crate) async fn state_changed(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
}
