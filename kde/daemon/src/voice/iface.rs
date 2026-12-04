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

    /// Every vocabulary term with its "sounds like" spellings.
    #[zbus(name = "Vocabulary")]
    async fn vocabulary(&self) -> Result<String, BusError> {
        self.voice.vocabulary().await.map_err(Into::into)
    }

    /// Adds a term. Caller-checked: it changes the user's Hex vocabulary.
    #[zbus(name = "AddWord")]
    async fn add_word(
        &self,
        word: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Voice1.AddWord").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.add_word(&word).await.map_err(Into::into)
    }

    /// Removes a term and its spellings. Caller-checked, like every write.
    #[zbus(name = "RemoveWord")]
    async fn remove_word(
        &self,
        word: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Voice1.RemoveWord").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.remove_word(&word).await.map_err(Into::into)
    }

    /// Hex's transcription models, with whether each is installed.
    #[zbus(name = "Models")]
    async fn models(&self) -> Result<String, BusError> {
        self.voice.models().await.map_err(Into::into)
    }

    /// Switches the dictation model. Caller-checked.
    #[zbus(name = "SetModel")]
    async fn set_model(
        &self,
        id: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Voice1.SetModel").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.set_model(&id).await.map_err(Into::into)
    }

    /// The dictation shortcut as Hex has it bound; "" when Hex cannot say.
    #[zbus(name = "Shortcut")]
    async fn shortcut(&self) -> String {
        self.voice.shortcut().await
    }

    /// Pastes Hex's last dictation at the focus. Caller-checked.
    #[zbus(name = "PasteLast")]
    async fn paste_last(&self, #[zbus(header)] header: Header<'_>) -> Result<bool, BusError> {
        if !crate::caller::allowed(&header, "Voice1.PasteLast").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.paste_last().await.map_err(Into::into)
    }

    /// Starts a file transcription and answers its job id. The text follows in
    /// `Transcribed`. Caller-checked: it reads a file and runs a model.
    #[zbus(name = "Transcribe")]
    async fn transcribe(
        &self,
        path: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Voice1.Transcribe").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.transcribe(&path).await.map_err(Into::into)
    }

    /// The text of a finished transcription (the signal carries none, so that
    /// only a Coucou UI reads it). Caller-checked.
    #[zbus(name = "Transcription")]
    async fn transcription(&self, job: String, #[zbus(header)] header: Header<'_>) -> Result<String, BusError> {
        if !crate::caller::allowed(&header, "Voice1.Transcription").await {
            return Err(BusError::Refused("caller is not a Coucou UI".into()));
        }
        self.voice.transcription(&job).map_err(Into::into)
    }

    /// Hex's ranked meeting search: the same rows as `Meetings`, in its order.
    #[zbus(name = "SearchMeetings")]
    async fn search_meetings(&self, query: String) -> Result<String, BusError> {
        self.voice.search_meetings(&query).await.map_err(Into::into)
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

    /// A requested transcription finished: `{ ok, chars, text, error }`. The
    /// text is present because the user picked the file; it is never logged.
    #[zbus(signal, name = "Transcribed")]
    pub(crate) async fn transcribed(
        emitter: &SignalEmitter<'_>,
        job: &str,
        json: &str,
    ) -> zbus::Result<()>;
}
