// The Voice page's contract-2.0 calls: Vocabulary, AddWord, RemoveWord, Models,
// SetModel, Shortcut, PasteLast, Transcribe and SearchMeetings, plus the
// Transcribed signal (with the meeting record/stop calls Daemon.qml does not
// wrap). They live here rather than in Daemon.qml so the page owns all of them;
// the object is created by VoicePage and uses Daemon.call(), the same route
// every other page's calls take. Nothing here is logged but lengths, counts and
// error names: a term, a path and a transcript are the user's.
//
// The root is an Item, not the QtObject ChatExtras uses, because the
// Transcribed signal needs a DBus.SignalWatcher child; the page gives it no
// size and never shows it.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: extras

    property var daemon: null
    readonly property string service: "org.coucou.Daemon"
    readonly property string objectPath: "/org/coucou/Daemon"
    property bool listening: false

    signal failed(string where, string name, string message)
    signal transcribed(string job, string json)

    implicitWidth: 0
    implicitHeight: 0
    visible: false

    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    function plain(value) {
        if (value === undefined || value === null)
            return "";
        return value.value !== undefined ? String(value.value) : String(value);
    }

    function call(member, args, ok, where, err) {
        if (extras.daemon === null) {
            extras.failed(where, "Unavailable", "Coucou is not running.");
            return;
        }
        extras.daemon.call("org.coucou.Voice1", member, args || [], ok, function (name, message) {
            extras.note({ ev: "voice_extra_error", where: where, error: String(name || "?") });
            if (err) err(name, message);
            else extras.failed(where, name, message);
        });
    }

    /** A JSON array reply, or the error callback when it is not one. */
    function list(member, args, ok, where, err) {
        extras.call(member, args, function (json) {
            let rows = null;
            try {
                rows = JSON.parse(String(json));
            } catch (e) {
                rows = null;
            }
            if (!Array.isArray(rows)) {
                const said = "Coucou sent a list this page cannot read.";
                extras.note({ ev: "voice_extra_shape", where: where });
                if (err) err("Invalid", said);
                else extras.failed(where, "Invalid", said);
                return;
            }
            if (ok) ok(rows);
        }, where, err);
    }

    /** Every vocabulary term with its sounds-like spellings. */
    function vocabulary(ok, err) {
        extras.list("Vocabulary", [], function (rows) {
            extras.note({ ev: "vocabulary", count: rows.length });
            if (ok) ok(rows);
        }, "vocabulary", err);
    }

    function addWord(word, ok, err) {
        const term = String(word === undefined || word === null ? "" : word);
        extras.call("AddWord", [term], function (added) {
            extras.note({ ev: "word_added", termChars: term.length, added: added === true });
            if (ok) ok(added === true);
        }, "add_word", err);
    }

    function removeWord(word, ok, err) {
        const term = String(word === undefined || word === null ? "" : word);
        extras.call("RemoveWord", [term], function (removed) {
            extras.note({ ev: "word_removed", termChars: term.length, removed: removed === true });
            if (ok) ok(removed === true);
        }, "remove_word", err);
    }

    /** Hex's models, with whether each is installed. */
    function models(ok, err) {
        extras.list("Models", [], function (rows) {
            extras.note({ ev: "voice_models", count: rows.length });
            if (ok) ok(rows);
        }, "models", err);
    }

    function setModel(id, ok, err) {
        const model = String(id === undefined || id === null ? "" : id);
        extras.call("SetModel", [model], function (set) {
            extras.note({ ev: "voice_model", id: model, set: set === true });
            if (ok) ok(set === true);
        }, "set_model", err);
    }

    /** The dictation shortcut, read only; "" when Hex reports none. */
    function shortcut(ok, err) {
        extras.call("Shortcut", [], function (value) {
            const text = String(value === undefined || value === null ? "" : value);
            extras.note({ ev: "voice_shortcut", chars: text.length });
            if (ok) ok(text);
        }, "shortcut", err);
    }

    /** Paste Hex's last dictation at the focus. */
    function pasteLast(ok, err) {
        extras.call("PasteLast", [], function (pasted) {
            extras.note({ ev: "voice_paste_last", pasted: pasted === true });
            if (ok) ok(pasted === true);
        }, "paste_last", err);
    }

    /** Starts a file transcription; the text follows in `Transcribed`. */
    function transcribe(path, ok, err) {
        const file = String(path === undefined || path === null ? "" : path);
        extras.call("Transcribe", [file], function (job) {
            const id = String(job === undefined || job === null ? "" : job);
            extras.note({ ev: "transcribe", state: "running", pathChars: file.length,
                          job: id });
            if (ok) ok(id);
        }, "transcribe", err);
    }

    /** Hex's ranked meeting search. */
    function searchMeetings(query, ok, err) {
        const text = String(query === undefined || query === null ? "" : query);
        extras.list("SearchMeetings", [text], function (rows) {
            extras.note({ ev: "meeting_search", queryChars: text.length, count: rows.length });
            if (ok) ok(rows);
        }, "meeting_search", err);
    }

    /** Start a dictation where the page says its text goes ("" is the focus). */
    function startDictation(target, ok, err) {
        const where = String(target === undefined || target === null ? "" : target);
        extras.call("StartDictation", [where], function () {
            if (ok) ok(true);
        }, "start_dictation", err);
    }

    function recordMeeting(ok, err) {
        extras.call("RecordMeeting", [], function () {
            extras.note({ ev: "meeting", state: "recording" });
            if (ok) ok(true);
        }, "record_meeting", err);
    }

    function stopMeeting(ok, err) {
        extras.call("StopMeeting", [], function () {
            extras.note({ ev: "meeting", state: "stopped" });
            if (ok) ok(true);
        }, "stop_meeting", err);
    }

    // One watcher of its own: Watcher.qml is shared and does not declare a
    // `Transcribed` handler. It re-subscribes when the daemon comes back.
    DBus.SignalWatcher {
        id: signals
        service: extras.service
        path: extras.objectPath
        iface: "org.coucou.Voice1"
        enabled: extras.listening && extras.daemon !== null && extras.daemon.registered

        // The signal says how it went; the text is fetched by a checked call.
        property var dbusTranscribed: function (job, json) {
            const id = extras.plain(job);
            let state = null;
            try { state = JSON.parse(extras.plain(json)); } catch (e) { state = null; }
            if (!state || state.ok !== true) {
                extras.transcribed(id, extras.plain(json));
                return;
            }
            extras.call("Transcription", [id], function (full) {
                extras.transcribed(id, String(full === undefined || full === null ? "" : full));
            }, "transcription", function () { extras.transcribed(id, extras.plain(json)); });
        }
    }

    Component.onCompleted: extras.listening = true
}
