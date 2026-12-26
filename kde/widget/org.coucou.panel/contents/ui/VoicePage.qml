// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Voice: everything Hex can do on one page, in the order it is asked for.
// First whether Hex is listening and where the text goes, with the button that
// starts and stops it and the shortcut; then the dictations Hex kept (copy a
// line, paste the last one); Meetings (record, list, search, send one to a
// project); a file to transcribe, with its text and a Copy button; and the two
// settings, Words (Hex's vocabulary) and the model.
//
// The 2.0 calls live in VoiceExtras, which talks through Daemon.call: this page
// keeps only what it shows. Dictation text and transcribed text are the user's:
// they are shown when asked for, copied on a click, and never logged.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import QtQuick.Dialogs as Dialogs
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/voice.js" as Voice
import "../code/logic.js" as Logic
import "../code/drop.js" as Drop

Item {
    id: voice

    property var daemon: null
    // The popup passes these to every page. Nothing on this page moves, so
    // they are held and not read.
    property bool playing: true
    property string animationLevel: "full"

    // The spacing scale (4, 8, 12, 16), the divider and the size of the
    // monospace figures, as on Home.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)

    // Where the next dictation's text goes: "" is Hex's own paste at the focus.
    property string target: ""
    // recent dictations: the text is fetched only when one is opened or copied.
    property var expanded: ({})
    property string copyAfter: ""
    property bool copied: false
    // Vocabulary: the terms Hex knows, the draft, and the term whose removal
    // has been asked once.
    property var words: []
    property bool wordsLoaded: false
    property string wordDraft: ""
    property string removing: ""
    // Model: Hex's list, and the one a click is switching to.
    property var models: []
    property bool modelsLoaded: false
    property string choosingModel: ""
    // The dictation shortcut, from Shortcut() with Status as the fallback.
    property string shortcut: ""
    // "unknown" | "ok" | "absent": a daemon without the 2.0 methods hides the
    // sections that cannot work rather than showing three broken ones.
    property string extrasState: "unknown"
    // Meetings: Hex's ranked search, as opposed to the plain list Meetings().
    property string meetingQuery: ""
    property var meetingResults: []
    property bool searched: false
    property bool searching: false
    property int projectIndex: 0
    // A picked file and its job's result.
    property string transcribePath: ""
    property string transcribeJob: ""
    property bool transcribing: false
    property string transcribedText: ""
    property string transcribedError: ""
    property int transcribedChars: 0
    property bool pasted: false
    // The page's own sentence for a failed call; the daemon's own error is the
    // `voiceError` band the data layer already holds.
    property string pageError: ""

    signal back()

    readonly property var status: daemon !== null ? daemon.voiceStatus : ({})
    readonly property var meetings: daemon !== null ? daemon.meetings : []
    readonly property var dictations: daemon !== null ? daemon.dictations : []
    readonly property var projects: (daemon !== null ? daemon.storageProjects : []).filter(
        function (p) { return p && String(p.id || "") !== ""; })
    readonly property bool hexRunning: Voice.hexRunning(voice.status)
    readonly property string phase: Voice.stateOf(voice.status)
    readonly property string meetingState: String(
        voice.status.meeting ? voice.status.meeting.state || "idle" : "idle")
    readonly property bool meetingBusy: voice.meetingState !== "idle"
    readonly property bool meetingRecording: voice.meetingState === "recording"
    readonly property var shownMeetings: voice.searched ? voice.meetingResults : voice.meetings
    readonly property string meetingLine: {
        const meeting = voice.status.meeting || {};
        const state = String(meeting.state || "idle");
        if (state === "idle")
            return i18n("No meeting is recording.");
        const parts = [];
        if (String(meeting.title || "") !== "")
            parts.push(String(meeting.title));
        parts.push(state);
        if (meeting.elapsedSeconds !== null && meeting.elapsedSeconds !== undefined)
            parts.push(Voice.elapsedClock(meeting.elapsedSeconds));
        return parts.join(", ");
    }
    // The page is as tall as what it shows, like NewSessionPage.
    readonly property real wantedHeight: body.implicitHeight + Kirigami.Units.largeSpacing * 2

    function note(fields) {
        if (voice.daemon !== null)
            voice.daemon.note(fields);
    }

    function failed(where, name, message) {
        const error = String(name === undefined || name === null ? "" : name);
        if (voice.daemon !== null
                && (voice.daemon.isUnknownInterface(name, message)
                    || error.indexOf("UnknownMethod") >= 0)) {
            voice.extrasState = "absent";
            return;
        }
        voice.pageError = String(message || name || "");
        voice.note({ ev: "voice_page_error", where: where, error: String(name || "?") });
    }

    // ── Recent ───────────────────────────────────────────────────────────────

    function toggle(entry) {
        const key = String(entry.key || "");
        const next = {};
        for (const k in voice.expanded)
            next[k] = voice.expanded[k];
        const opening = next[key] !== true;
        next[key] = opening;
        voice.expanded = next;
        if (opening && voice.daemon !== null && voice.daemon.dictationText[key] === undefined)
            voice.daemon.voiceHistory(true);
    }

    function textFor(entry) {
        if (voice.daemon === null)
            return "";
        const text = voice.daemon.dictationText[String(entry.key || "")];
        return text === undefined ? "" : String(text);
    }

    function copyText(text) {
        clipboard.text = String(text === undefined || text === null ? "" : text);
        clipboard.selectAll();
        clipboard.copy();
        voice.copied = true;
        copiedTimer.restart();
    }

    /** Copy a line: read its text first when only counts are held. */
    function copyEntry(entry) {
        const text = voice.textFor(entry);
        if (text !== "") {
            voice.copyText(text);
            return;
        }
        voice.copyAfter = String(entry.key || "");
        if (voice.expanded[voice.copyAfter] !== true)
            voice.toggle(entry);
    }

    function afterTextLoaded() {
        if (voice.copyAfter === "" || voice.daemon === null)
            return;
        const text = voice.daemon.dictationText[voice.copyAfter];
        if (text === undefined || String(text) === "")
            return;
        voice.copyText(String(text));
        voice.copyAfter = "";
    }

    function pasteLast() {
        voice.pageError = "";
        extras.pasteLast(function () {
            voice.pasted = true;
            pastedTimer.restart();
        }, function (name, message) {
            voice.failed("paste_last", name, message);
        });
    }

    // ── Dictation ────────────────────────────────────────────────────────────

    function dictate() {
        if (voice.daemon === null)
            return;
        if (voice.phase === "recording") {
            voice.daemon.stopDictation();
            return;
        }
        if (voice.phase !== "idle" || !voice.hexRunning)
            return;
        voice.pageError = "";
        extras.startDictation(voice.target, function () {
            voice.note({ ev: "dictation", state: "recording",
                         target: Voice.targetKind(voice.target) });
            if (voice.daemon !== null)
                voice.daemon.loadVoice();
        }, function (name, message) {
            voice.failed("start_dictation", name, message);
        });
    }

    // Whether Hex is listening, in one or two words.
    function stateText() {
        if (voice.phase === "recording")
            return i18n("Listening");
        if (voice.phase === "transcribing")
            return i18n("Transcribing…");
        return i18n("Not listening");
    }

    // What the one button does: it stops a recording, else it starts one
    // (and waits, greyed, while Hex is transcribing).
    function actionText() {
        return voice.phase === "recording" ? i18n("Stop") : i18n("Start dictation");
    }

    // The state dot's token: recording, working on it, or at rest.
    function stateToken() {
        if (voice.phase === "recording")
            return "negative";
        if (voice.phase === "transcribing")
            return "neutral";
        return "disabled";
    }

    function stateNote() {
        if (voice.phase === "recording")
            return i18n("Hex is recording; stopping pastes or types the text.");
        if (voice.phase === "transcribing")
            return i18n("Hex is turning the recording into text.");
        return voice.target === "chat"
            ? i18n("The text becomes a chat turn.")
            : i18n("Hex pastes the text at the cursor when you stop.");
    }

    // ── Words ────────────────────────────────────────────────────────────────

    function wordProblem() {
        const check = Voice.wordCheck(voice.wordDraft);
        if (check === "empty")
            return "";
        if (check === "dash")
            return i18n("A word cannot start with a dash.");
        if (check === "long")
            return i18n("That word is too long (200 characters at most).");
        if (check === "control")
            return i18n("A word cannot contain a line break or a control character.");
        return "";
    }

    function reloadWords() {
        extras.vocabulary(function (entries) {
            voice.words = Voice.vocabularyRows(entries);
            voice.wordsLoaded = true;
        }, function (name, message) {
            voice.wordsLoaded = true;
            voice.failed("vocabulary", name, message);
        });
    }

    function addWord() {
        if (Voice.wordCheck(voice.wordDraft) !== "")
            return;
        const term = voice.wordDraft.trim();
        voice.pageError = "";
        extras.addWord(term, function () {
            voice.wordDraft = "";
            wordField.text = "";
            voice.reloadWords();
        }, function (name, message) {
            voice.failed("add_word", name, message);
        });
    }

    function removeWord(term) {
        if (voice.removing !== term) {
            voice.removing = term;
            return;
        }
        voice.removing = "";
        voice.pageError = "";
        extras.removeWord(term, function () {
            voice.reloadWords();
        }, function (name, message) {
            voice.failed("remove_word", name, message);
        });
    }

    // ── Models ───────────────────────────────────────────────────────────────

    function reloadModels() {
        extras.models(function (rows) {
            voice.models = Voice.modelRows(rows);
            voice.modelsLoaded = true;
        }, function (name, message) {
            voice.modelsLoaded = true;
            voice.failed("models", name, message);
        });
    }

    function chooseModel(id) {
        if (voice.choosingModel !== "" || voice.phase !== "idle" || voice.daemon === null)
            return;
        voice.choosingModel = String(id);
        voice.pageError = "";
        extras.setModel(String(id), function () {
            voice.choosingModel = "";
            voice.daemon.loadVoice();
            voice.reloadModels();
        }, function (name, message) {
            voice.choosingModel = "";
            voice.failed("set_model", name, message);
        });
    }

    function reloadShortcut() {
        extras.shortcut(function (text) {
            voice.shortcut = Voice.shortcutOf(text, voice.status);
        }, function () {
            voice.shortcut = Voice.shortcutOf("", voice.status);
        });
    }

    // ── Meetings ─────────────────────────────────────────────────────────────

    function recordMeeting() {
        voice.pageError = "";
        extras.recordMeeting(function () {
            if (voice.daemon !== null)
                voice.daemon.loadVoice();
        }, function (name, message) {
            voice.failed("record_meeting", name, message);
        });
    }

    function stopMeeting() {
        voice.pageError = "";
        extras.stopMeeting(function () {
            if (voice.daemon !== null)
                voice.daemon.loadVoice();
        }, function (name, message) {
            voice.failed("stop_meeting", name, message);
        });
    }

    function searchMeetings(text) {
        const query = String(text === undefined ? meetingSearchField.text : text).trim();
        if (query === "" || voice.searching)
            return;
        voice.searching = true;
        voice.pageError = "";
        extras.searchMeetings(query, function (rows) {
            voice.searching = false;
            voice.meetingResults = rows.map(Voice.meetingRow);
            voice.searched = true;
        }, function (name, message) {
            voice.searching = false;
            voice.failed("meeting_search", name, message);
        });
    }

    function clearSearch() {
        meetingSearchField.text = "";
        voice.meetingQuery = "";
        voice.meetingResults = [];
        voice.searched = false;
    }

    function saveMeeting(meetingId) {
        if (voice.daemon === null || voice.projects.length === 0)
            return;
        const at = Math.max(0, Math.min(projectIndex, voice.projects.length - 1));
        voice.daemon.meetingToProject(String(meetingId),
                                      String(voice.projects[at].id));
    }

    // ── Transcribe a file ────────────────────────────────────────────────────

    function pickTranscribeFile(url) {
        const path = Drop.pathFromUrl(url);
        if (path === "")
            return;
        if (!Voice.fileLooksAudio(path)) {
            voice.transcribedText = "";
            voice.transcribedError = "not-media";
            return;
        }
        voice.transcribePath = path;
        voice.startTranscribe();
    }

    function startTranscribe() {
        const path = voice.transcribePath;
        if (path === "" || voice.transcribing)
            return;
        voice.pageError = "";
        voice.transcribedText = "";
        voice.transcribedError = "";
        voice.transcribedChars = 0;
        voice.transcribeJob = "";
        voice.transcribing = true;
        extras.transcribe(path, function (job) {
            voice.transcribeJob = String(job || "");
        }, function (name, message) {
            voice.transcribing = false;
            voice.transcribedError = String(message || name || "invalid");
            voice.failed("transcribe", name, message);
        });
    }

    function onTranscribed(job, json) {
        // Another surface's job is not this page's result. A job that failed
        // instantly can signal before its method reply has named it, so a
        // signal while this page is waiting and has no id yet is taken as ours.
        if (voice.transcribeJob === "") {
            if (!voice.transcribing)
                return;
            voice.transcribeJob = String(job);
        } else if (String(job) !== voice.transcribeJob) {
            return;
        }
        const result = Voice.transcriptionResult(json);
        voice.transcribing = false;
        voice.transcribedText = result.text;
        voice.transcribedChars = result.chars;
        voice.transcribedError = result.ok ? "" : result.error;
        voice.note({ ev: "transcribe", state: "done", ok: result.ok,
                     chars: result.chars });
    }

    function transcribeError(code) {
        const name = String(code === undefined || code === null ? "" : code);
        if (name === "")
            return "";
        if (name === "not-media")
            return i18n("That file is not audio or video Hex can read.");
        if (name === "no-speech")
            return i18n("No speech was heard in that file.");
        if (name === "hex-timeout")
            return i18n("Hex took longer than 30 minutes, so the job was stopped.");
        if (name === "hex-missing")
            return i18n("Hex is not installed on this computer.");
        if (name === "hex-io")
            return i18n("Hex could not read that file.");
        // A bus error's sentence is the daemon's own and is safe to show.
        if (name.indexOf(" ") >= 0)
            return name;
        return i18n("Hex could not transcribe it: %1", name);
    }

    // ── The page's own bus and clipboard ─────────────────────────────────────

    VoiceExtras {
        id: extras
        daemon: voice.daemon
    }

    Connections {
        target: extras
        function onTranscribed(job, json) { voice.onTranscribed(job, json) }
        function onFailed(where, name, message) { voice.failed(where, name, message) }
    }

    Connections {
        target: voice.daemon
        function onDictationTextChanged() { voice.afterTextLoaded() }
    }

    // Copying needs a TextEdit to own the selection; it is never shown.
    TextEdit {
        id: clipboard
        visible: false
        width: 1
        height: 1
    }

    Timer {
        id: copiedTimer
        interval: 1800
        onTriggered: voice.copied = false
    }

    Timer {
        id: pastedTimer
        interval: 2200
        onTriggered: voice.pasted = false
    }

    // A UI that asked within 30 s keeps the daemon's fast poll; this keeps it
    // asking while the page is on screen, so a shortcut dictation shows at once.
    Timer {
        interval: 20000
        repeat: true
        running: voice.visible && voice.daemon !== null && voice.daemon.registered
        onTriggered: {
            if (voice.daemon !== null)
                voice.daemon.loadVoice();
        }
    }

    Dialogs.FileDialog {
        id: transcriber
        title: i18n("Choose an audio or video file")
        fileMode: Dialogs.FileDialog.OpenFile
        nameFilters: [
            i18n("Audio and video (%1)", "*.wav *.m4a *.mp4 *.mov *.caf *.aiff *.aif *.mp3 *.flac *.ogg *.oga *.opus *.webm"),
            i18n("All files (%1)", "*")
        ]
        onAccepted: voice.pickTranscribeFile(selectedFile)
    }

    Component.onCompleted: {
        if (voice.daemon !== null) {
            voice.daemon.loadVoice();
            voice.reloadWords();
            voice.reloadModels();
            voice.reloadShortcut();
        }
    }

    // ── The pieces the page is made of ───────────────────────────────────────

    // The line between two rows or two parts.
    component Divider: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: voice.line
    }

    component Quiet: Text {
        color: Kirigami.Theme.textColor
        opacity: 0.6
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
    }

    // A part's name, under a line that sets it apart from the part above.
    component Part: ColumnLayout {
        id: part
        property string title: ""
        Layout.fillWidth: true
        Layout.topMargin: voice.s4
        spacing: 0

        Divider {}
        Text {
            Layout.fillWidth: true
            Layout.topMargin: voice.s3
            Layout.bottomMargin: voice.s1
            Layout.leftMargin: voice.s1
            text: part.title
            color: Kirigami.Theme.textColor
            font.family: Kirigami.Theme.defaultFont.family
            font.pointSize: Kirigami.Theme.defaultFont.pointSize
            font.weight: Font.DemiBold
            elide: Text.ElideRight
            textFormat: Text.PlainText
        }
    }

    // A sentence that explains a part, or says it is empty.
    component Said: Quiet {
        Layout.fillWidth: true
        Layout.leftMargin: voice.s1
        Layout.rightMargin: voice.s1
        Layout.bottomMargin: voice.s2
        wrapMode: Text.Wrap
    }

    // The name of an input, above it.
    component FieldName: Quiet {
        Layout.fillWidth: true
        Layout.leftMargin: voice.s1
        Layout.topMargin: voice.s1
        Layout.bottomMargin: voice.s1
        elide: Text.ElideRight
    }

    Controls.ScrollView {
        id: scroll
        anchors.fill: parent
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
        // The page is as wide as the view and no wider: it scrolls one way.
        contentWidth: availableWidth

        ColumnLayout {
            id: body
            width: scroll.availableWidth
            spacing: 0

            // ── The page's name, the way back, and Hex's own settings ────────
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2.25)
                spacing: voice.s1

                PlasmaComponents.ToolButton {
                    icon.name: "go-previous"
                    text: i18n("Back")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: voice.back()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
                Text {
                    Layout.fillWidth: true
                    text: i18n("Voice")
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.15
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                PlasmaComponents.Button {
                    text: i18n("Open Hex settings")
                    icon.name: "configure"
                    enabled: voice.daemon !== null && voice.daemon.voiceAvailable
                    onClicked: voice.daemon.openHex()
                }
            }
            Divider {}

            PlasmaComponents.Label {
                Layout.fillWidth: true
                Layout.topMargin: voice.s3
                Layout.leftMargin: voice.s1
                visible: voice.daemon !== null && !voice.daemon.voiceAvailable
                text: i18n("This Coucou does not have voice yet.")
                opacity: 0.6
                wrapMode: Text.Wrap
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: voice.s2
                visible: voice.daemon !== null && voice.daemon.voiceAvailable
                         && !voice.hexRunning
                kind: "warning"
                text: i18n("Hex is not running, so dictation is unavailable.")
                actionText: i18n("Open Hex")
                onActionTriggered: {
                    if (voice.daemon !== null)
                        voice.daemon.openHex();
                }
            }

            // ── Dictation: is it listening, and where does the text go ───────
            Surface {
                id: dictateBox
                readonly property bool recording: voice.phase === "recording"
                readonly property bool live: voice.hexRunning && voice.phase !== "transcribing"
                Layout.fillWidth: true
                Layout.topMargin: voice.s3
                implicitHeight: dictateColumn.implicitHeight + voice.s3 * 2

                ColumnLayout {
                    id: dictateColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: voice.s3
                    spacing: voice.s2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: voice.s2

                        StateDot {
                            token: voice.stateToken()
                            Layout.alignment: Qt.AlignVCenter
                        }
                        Text {
                            Layout.fillWidth: true
                            text: voice.stateText()
                            color: dictateBox.recording ? Kirigami.Theme.negativeTextColor
                                                        : Kirigami.Theme.textColor
                            opacity: voice.phase === "idle" ? 0.8 : 1
                            font.family: Kirigami.Theme.defaultFont.family
                            font.pointSize: Kirigami.Theme.defaultFont.pointSize
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        PlasmaComponents.Button {
                            visible: dictateBox.recording
                            text: i18n("Cancel")
                            icon.name: "dialog-cancel"
                            onClicked: {
                                if (voice.daemon !== null)
                                    voice.daemon.cancelDictation();
                            }
                        }
                        CardButton {
                            id: dictateButton
                            text: voice.actionText()
                            kind: "primary"
                            enabled: dictateBox.live || dictateBox.recording
                            onTapped: voice.dictate()
                            HoverHandler {
                                cursorShape: dictateButton.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                            }
                            Accessible.role: Accessible.Button
                            Accessible.name: dictateButton.text
                            Accessible.description: voice.stateText()
                            Accessible.onPressAction: {
                                if (dictateButton.enabled)
                                    voice.dictate();
                            }
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        text: voice.stateNote()
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        wrapMode: Text.Wrap
                    }

                    Divider { Layout.topMargin: voice.s1 }

                    // Where the text goes: one of two, chosen while Hex is idle.
                    Quiet {
                        Layout.fillWidth: true
                        text: i18n("The text goes")
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: voice.s1

                        CardButton {
                            id: toCursor
                            readonly property bool on: voice.target === ""
                            text: i18n("At the cursor")
                            kind: toCursor.on ? "selected" : "normal"
                            enabled: voice.phase === "idle"
                            onTapped: voice.target = ""
                            Accessible.role: Accessible.RadioButton
                            Accessible.name: toCursor.text
                            Accessible.checked: toCursor.on
                            Accessible.onPressAction: if (toCursor.enabled) voice.target = ""
                        }
                        CardButton {
                            id: toChat
                            readonly property bool on: voice.target === "chat"
                            text: i18n("To the chat")
                            kind: toChat.on ? "selected" : "normal"
                            enabled: voice.phase === "idle"
                            onTapped: voice.target = "chat"
                            Accessible.role: Accessible.RadioButton
                            Accessible.name: toChat.text
                            Accessible.checked: toChat.on
                            Accessible.onPressAction: if (toChat.enabled) voice.target = "chat"
                        }
                    }

                    // The shortcut that starts a dictation from anywhere.
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: voice.s1
                        spacing: voice.s2

                        Quiet {
                            Layout.fillWidth: voice.shortcut === ""
                            text: voice.shortcut !== ""
                                  ? i18n("Shortcut")
                                  : i18n("Hex does not report its dictation shortcut here.")
                            wrapMode: Text.Wrap
                        }
                        Text {
                            Layout.fillWidth: true
                            visible: voice.shortcut !== ""
                            text: voice.shortcut
                            color: Kirigami.Theme.textColor
                            font.family: "monospace"
                            font.pixelSize: voice.monoSize
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                    }
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                Layout.topMargin: voice.s2
                Layout.leftMargin: voice.s1
                visible: voice.daemon !== null && voice.daemon.voiceError !== ""
                text: voice.daemon !== null ? String(voice.daemon.voiceError) : ""
                color: Kirigami.Theme.negativeTextColor
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: voice.s2
                visible: voice.pageError !== ""
                kind: "error"
                text: voice.pageError
            }

            // ── Recent dictations ───────────────────────────────────────────
            Part { title: i18n("Recent dictations") }

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                spacing: voice.s2

                PlasmaComponents.Button {
                    text: i18n("Paste last at the cursor")
                    icon.name: "edit-paste"
                    enabled: voice.daemon !== null && voice.hexRunning
                             && voice.phase === "idle" && voice.extrasState !== "absent"
                    onClicked: voice.pasteLast()
                }
                // Said for a moment after the click that did it.
                Text {
                    visible: voice.pasted
                    text: i18n("Pasted")
                    color: Kirigami.Theme.positiveTextColor
                    font: Kirigami.Theme.smallFont
                }
                Text {
                    visible: voice.copied
                    text: i18n("Copied")
                    color: Kirigami.Theme.positiveTextColor
                    font: Kirigami.Theme.smallFont
                }
                Item { Layout.fillWidth: true }
            }

            Said {
                visible: voice.dictations.length === 0
                text: i18n("No dictations yet")
            }

            Repeater {
                model: voice.dictations

                ColumnLayout {
                    id: dictation
                    required property var modelData
                    readonly property bool shown: voice.expanded[String(dictation.modelData.key || "")] === true
                    Layout.fillWidth: true
                    spacing: 0

                    Divider {}
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: voice.s1
                        Layout.bottomMargin: voice.s1
                        Layout.leftMargin: voice.s1
                        spacing: voice.s2

                        Text {
                            Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 4.5)
                            text: Logic.agoText(String(dictation.modelData.at || ""), Date.now())
                            color: Kirigami.Theme.textColor
                            opacity: 0.6
                            font.family: "monospace"
                            font.pixelSize: voice.monoSize
                        }
                        Text {
                            id: appName
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: String(dictation.modelData.app || "")
                            color: Kirigami.Theme.textColor
                            font: Kirigami.Theme.defaultFont
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                        Quiet {
                            Layout.fillWidth: !appName.visible
                            text: i18n("%1 words", Number(dictation.modelData.words) || 0)
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "edit-copy"
                            text: i18n("Copy")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            onClicked: voice.copyEntry(dictation.modelData)
                            PlasmaComponents.ToolTip.text: text
                            PlasmaComponents.ToolTip.visible: hovered
                            PlasmaComponents.ToolTip.delay: 500
                        }
                        PlasmaComponents.Button {
                            // One width for both words, so the row does not shift.
                            Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 5)
                            text: dictation.shown ? i18n("Hide text") : i18n("Show text")
                            onClicked: voice.toggle(dictation.modelData)
                        }
                    }

                    // The dictated words, shown only when asked for.
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.bottomMargin: voice.s2
                        visible: dictation.shown
                        implicitHeight: textColumn.implicitHeight + voice.s2 * 2
                        radius: 6
                        color: Kirigami.Theme.alternateBackgroundColor
                        border.width: 1
                        border.color: voice.line

                        ColumnLayout {
                            id: textColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: voice.s2
                            spacing: 0

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: voice.textFor(dictation.modelData)
                                visible: text !== ""
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                visible: voice.textFor(dictation.modelData) === ""
                                text: i18n("No text kept for this dictation")
                                opacity: 0.6
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }
            }

            // ── Meetings ───────────────────────────────────────────────────
            Part { title: i18n("Meetings") }

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                spacing: voice.s2

                PlasmaComponents.Button {
                    text: voice.meetingRecording ? i18n("Stop the meeting")
                                                 : i18n("Record a meeting")
                    icon.name: voice.meetingRecording ? "media-playback-stop" : "media-record"
                    enabled: voice.hexRunning
                             && (voice.meetingRecording || !voice.meetingBusy)
                    onClicked: voice.meetingRecording ? voice.stopMeeting() : voice.recordMeeting()
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: voice.meetingLine
                    opacity: voice.meetingBusy ? 1 : 0.6
                    color: voice.meetingRecording ? Kirigami.Theme.negativeTextColor
                                                  : Kirigami.Theme.textColor
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                }
            }

            FieldName { text: i18n("Search the transcripts") }
            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                spacing: voice.s2

                PlasmaComponents.TextField {
                    id: meetingSearchField
                    Layout.fillWidth: true
                    Accessible.name: i18n("Search the transcripts")
                    onTextChanged: voice.meetingQuery = text
                    onAccepted: voice.searchMeetings()
                }
                PlasmaComponents.Button {
                    text: i18n("Search")
                    icon.name: "edit-find"
                    enabled: voice.meetingQuery.trim() !== "" && !voice.searching
                             && voice.extrasState !== "absent"
                    onClicked: voice.searchMeetings()
                }
                PlasmaComponents.Button {
                    visible: voice.searched
                    text: i18n("Clear")
                    onClicked: voice.clearSearch()
                }
            }

            Said {
                visible: voice.searching
                text: i18n("Searching Hex's transcripts…")
            }

            FieldName {
                visible: projectBox.visible
                text: i18n("Project a meeting is sent to")
            }
            PlasmaComponents.ComboBox {
                id: projectBox
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                visible: voice.shownMeetings.length > 0 && voice.projects.length > 0
                model: voice.projects
                textRole: "label"
                currentIndex: voice.projectIndex
                onCurrentIndexChanged: voice.projectIndex = currentIndex
                Accessible.name: i18n("Project a meeting is sent to")
            }

            Said {
                visible: voice.shownMeetings.length === 0
                text: voice.searched ? i18n("No meeting matches that search.")
                                     : i18n("No recorded meetings")
            }

            Repeater {
                model: voice.shownMeetings

                ColumnLayout {
                    id: meeting
                    required property var modelData
                    readonly property string ago: Logic.agoText(String(meeting.modelData.startedAt || ""),
                                                                 Date.now())
                    readonly property string length: Voice.meetingLength(meeting.modelData)
                    Layout.fillWidth: true
                    spacing: 0

                    Divider {}
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: voice.s2
                        Layout.bottomMargin: voice.s2
                        Layout.leftMargin: voice.s1
                        spacing: voice.s2

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            Text {
                                Layout.fillWidth: true
                                text: String(meeting.modelData.title || "")
                                color: Kirigami.Theme.textColor
                                font.family: Kirigami.Theme.defaultFont.family
                                font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                                textFormat: Text.PlainText
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                visible: meeting.ago !== "" || meeting.length !== ""
                                spacing: voice.s2

                                Quiet {
                                    visible: meeting.ago !== ""
                                    text: meeting.ago
                                }
                                Quiet {
                                    visible: meeting.length !== ""
                                    text: meeting.length
                                }
                                Item { Layout.fillWidth: true }
                            }
                        }

                        PlasmaComponents.Button {
                            text: i18n("Send to project")
                            enabled: voice.projects.length > 0
                            onClicked: voice.saveMeeting(String(meeting.modelData.id || ""))
                        }
                    }
                }
            }

            // ── Transcribe a file ──────────────────────────────────────────
            Part {
                title: i18n("Transcribe a file")
                visible: voice.extrasState !== "absent"
            }
            Said {
                visible: voice.extrasState !== "absent"
                text: i18n("Audio or video. Nothing is pasted or saved to History.")
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                visible: voice.extrasState !== "absent"
                spacing: voice.s2

                PlasmaComponents.Button {
                    text: i18n("Choose a file…")
                    icon.name: "document-open"
                    enabled: !voice.transcribing
                    onClicked: transcriber.open()
                }
                Text {
                    Layout.fillWidth: true
                    text: voice.transcribePath !== "" ? Drop.basename(voice.transcribePath) : ""
                    color: Kirigami.Theme.textColor
                    opacity: 0.8
                    font.family: "monospace"
                    font.pixelSize: voice.monoSize
                    elide: Text.ElideMiddle
                    textFormat: Text.PlainText
                }
                PlasmaComponents.Button {
                    visible: voice.transcribePath !== "" && !voice.transcribing
                             && voice.transcribedText === ""
                    text: i18n("Transcribe")
                    enabled: true
                    onClicked: voice.startTranscribe()
                }
            }
            Said {
                visible: voice.transcribing
                text: i18n("Hex is transcribing the file…")
            }
            Notice {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                visible: voice.transcribedError !== ""
                kind: "error"
                text: voice.transcribeError(voice.transcribedError)
            }
            Surface {
                Layout.fillWidth: true
                Layout.bottomMargin: voice.s2
                visible: voice.transcribedText !== ""
                implicitHeight: resultColumn.implicitHeight + voice.s2 * 2

                ColumnLayout {
                    id: resultColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: voice.s2
                    spacing: voice.s2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: voice.s2
                        Quiet {
                            Layout.fillWidth: true
                            text: i18n("%1 characters, not saved to History",
                                       voice.transcribedChars)
                            wrapMode: Text.Wrap
                        }
                        PlasmaComponents.Button {
                            text: i18n("Copy")
                            icon.name: "edit-copy"
                            onClicked: voice.copyText(voice.transcribedText)
                        }
                    }
                    TextEdit {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.max(contentHeight, font.pixelSize * 1.4)
                        text: voice.transcribedText
                        readOnly: true
                        selectByMouse: true
                        activeFocusOnPress: false
                        wrapMode: TextEdit.Wrap
                        textFormat: TextEdit.PlainText
                        color: Kirigami.Theme.textColor
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.76)
                        selectionColor: Kirigami.Theme.highlightColor
                        selectedTextColor: Kirigami.Theme.highlightedTextColor
                    }
                }
            }

            // ── Words ──────────────────────────────────────────────────────
            Part {
                title: i18n("Words")
                visible: voice.extrasState !== "absent"
            }
            Said {
                visible: voice.extrasState !== "absent"
                text: i18n("Names Hex should know: people, products, projects. It hears them better once they are here.")
            }
            Said {
                visible: voice.extrasState !== "absent" && !voice.wordsLoaded
                text: i18n("Reading the words…")
            }
            Said {
                visible: voice.extrasState !== "absent" && voice.wordsLoaded
                         && voice.words.length === 0
                text: i18n("No words yet. Add a name below.")
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: voice.extrasState !== "absent"
                spacing: 0

                Repeater {
                    model: voice.words

                    ColumnLayout {
                        id: word
                        required property var modelData
                        readonly property bool sure: voice.removing === word.modelData.term
                        Layout.fillWidth: true
                        spacing: 0

                        Divider {}
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: voice.s1
                            Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2)
                            spacing: voice.s2

                            Text {
                                Layout.fillWidth: true
                                Layout.maximumWidth: implicitWidth + 1
                                text: word.modelData.term
                                color: Kirigami.Theme.textColor
                                font: Kirigami.Theme.defaultFont
                                elide: Text.ElideRight
                                textFormat: Text.PlainText
                            }
                            Quiet {
                                Layout.fillWidth: true
                                visible: word.modelData.soundsLike.length > 0
                                text: word.modelData.soundsLike.join(", ")
                                elide: Text.ElideRight
                            }
                            Item {
                                Layout.fillWidth: true
                                visible: word.modelData.soundsLike.length === 0
                            }
                            // One click asks, the second removes.
                            PlasmaComponents.ToolButton {
                                visible: !word.sure
                                icon.name: "edit-delete"
                                text: i18n("Remove")
                                display: PlasmaComponents.AbstractButton.IconOnly
                                onClicked: voice.removeWord(word.modelData.term)
                                PlasmaComponents.ToolTip.text: text
                                PlasmaComponents.ToolTip.visible: hovered
                                PlasmaComponents.ToolTip.delay: 500
                            }
                            PlasmaComponents.Button {
                                visible: word.sure
                                text: i18n("Remove?")
                                onClicked: voice.removeWord(word.modelData.term)
                            }
                        }
                    }
                }
                Divider { visible: voice.words.length > 0 }
            }
            FieldName {
                visible: voice.extrasState !== "absent"
                Layout.topMargin: voice.s2
                text: i18n("A name Hex should know")
            }
            RowLayout {
                Layout.fillWidth: true
                visible: voice.extrasState !== "absent"
                spacing: voice.s2

                PlasmaComponents.TextField {
                    id: wordField
                    Layout.fillWidth: true
                    Accessible.name: i18n("A name Hex should know")
                    onTextChanged: voice.wordDraft = text
                    onAccepted: voice.addWord()
                }
                PlasmaComponents.Button {
                    text: i18n("Add")
                    icon.name: "list-add"
                    enabled: Voice.wordCheck(voice.wordDraft) === ""
                    onClicked: voice.addWord()
                }
            }
            PlasmaComponents.Label {
                Layout.fillWidth: true
                Layout.topMargin: voice.s1
                Layout.leftMargin: voice.s1
                visible: voice.extrasState !== "absent" && voice.wordProblem() !== ""
                text: voice.wordProblem()
                color: Kirigami.Theme.negativeTextColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }

            // ── Model ──────────────────────────────────────────────────────
            Part {
                title: i18n("Model")
                visible: voice.extrasState !== "absent"
            }
            Said {
                visible: voice.extrasState !== "absent"
                text: i18n("The model Hex transcribes with. Only installed models can be chosen; Hex installs the others in its own window.")
            }
            Said {
                visible: voice.extrasState !== "absent" && !voice.modelsLoaded
                text: i18n("Reading the models…")
            }
            Said {
                visible: voice.extrasState !== "absent" && voice.modelsLoaded
                         && voice.models.length === 0
                text: i18n("No models listed.")
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: voice.extrasState !== "absent"
                spacing: 0

                Repeater {
                    model: voice.models

                    ColumnLayout {
                        id: choice
                        required property var modelData
                        readonly property bool switching: voice.choosingModel === choice.modelData.id
                        readonly property bool usable: choice.modelData.installed && voice.phase === "idle"
                                                       && voice.choosingModel === ""
                        Layout.fillWidth: true
                        spacing: 0

                        Divider {}
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: voice.s1
                            Layout.rightMargin: voice.s1
                            Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2)
                            spacing: voice.s2

                            Text {
                                Layout.fillWidth: true
                                text: choice.modelData.label
                                color: Kirigami.Theme.textColor
                                opacity: choice.modelData.installed ? 1 : 0.6
                                font.family: Kirigami.Theme.defaultFont.family
                                font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                font.weight: choice.modelData.selected ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                textFormat: Text.PlainText
                            }
                            Text {
                                visible: choice.modelData.installed && choice.modelData.size !== ""
                                text: choice.modelData.size
                                color: Kirigami.Theme.textColor
                                opacity: 0.6
                                font.family: "monospace"
                                font.pixelSize: voice.monoSize
                                textFormat: Text.PlainText
                            }
                            // How it stands, in a column of its own: not
                            // installed, being switched to, in use, or a
                            // button that switches to it.
                            Item {
                                Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 5)
                                Layout.fillHeight: true

                                Quiet {
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: !choice.modelData.installed
                                    text: i18n("not installed")
                                }
                                Quiet {
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: choice.switching
                                    text: i18n("switching…")
                                }
                                Text {
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: choice.modelData.selected && !choice.switching
                                    text: i18n("In use")
                                    color: Kirigami.Theme.textColor
                                    font: Kirigami.Theme.smallFont
                                }
                                PlasmaComponents.Button {
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: choice.modelData.installed && !choice.modelData.selected
                                             && !choice.switching
                                    text: i18n("Use")
                                    enabled: choice.usable
                                    onClicked: voice.chooseModel(choice.modelData.id)
                                    Accessible.name: i18n("Use %1", choice.modelData.label)
                                }
                            }
                        }
                    }
                }
                Divider { visible: voice.models.length > 0 }
            }

            Item { Layout.preferredHeight: voice.s2 }
        }
    }
}
