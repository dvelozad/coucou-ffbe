.pragma library
// The voice page's pure half: where a dictation goes, and what Hex's state
// reads as. Text never passes through here. Tested by voice.test.mjs.

/** The target StartDictation takes, from the page the user is looking at. */
function targetFor(page, sessionId) {
    if (page === "chat")
        return "chat";
    var id = String(sessionId === undefined || sessionId === null ? "" : sessionId);
    if (page === "detail" && id !== "")
        return "session:" + id;
    return "";
}

/** The mic is only offered where its text has somewhere to land. */
function canDictate(page, sessionId) {
    return targetFor(page, sessionId) !== "";
}

/** What StartDictation's target is, in words the widget can translate. */
function targetKind(target) {
    var text = String(target === undefined || target === null ? "" : target);
    if (text === "chat")
        return "chat";
    if (text.indexOf("session:") === 0)
        return "session";
    return "focus";
}

function hexRunning(status) {
    return !!status && String(status.hex || "") === "running";
}

/** idle | recording | transcribing, defaulting to idle. */
function stateOf(status) {
    var state = status ? String(status.state || "") : "";
    return state === "recording" || state === "transcribing" ? state : "idle";
}

/** A stable key for one dictation in the history list. */
function dictationKey(entry) {
    var e = entry || {};
    return String(e.at || "") + "|" + String(e.app || "") + "|" + String(e.chars || "");
}

function dictationRow(entry) {
    var e = entry || {};
    return {
        key: dictationKey(e),
        at: String(e.at || ""),
        app: String(e.app || ""),
        chars: Number(e.chars) || 0,
        words: Number(e.words) || 0
    };
}

function meetingRow(meeting) {
    var m = meeting || {};
    return {
        id: String(m.id || ""),
        title: String(m.title || ""),
        startedAt: String(m.startedAt || ""),
        minutes: Number(m.minutes) || 0
    };
}

function meetingLength(meeting) {
    var minutes = Number(meeting && meeting.minutes);
    if (!isFinite(minutes) || minutes <= 0)
        return "";
    if (minutes < 60)
        return minutes + " min";
    return (Math.floor(minutes / 60) + " h "
        + (minutes % 60 === 0 ? "" : (minutes % 60) + " min")).trim();
}

/** A recording's elapsed time as m:ss (h:mm:ss after an hour). */
function elapsedClock(seconds) {
    var total = Math.max(0, Math.floor(Number(seconds) || 0));
    var hours = Math.floor(total / 3600);
    var minutes = Math.floor((total % 3600) / 60);
    var rest = total % 60;
    var tail = (rest < 10 ? "0" : "") + rest;
    if (hours > 0)
        return hours + ":" + (minutes < 10 ? "0" : "") + minutes + ":" + tail;
    return minutes + ":" + tail;
}

// ── Contract 2.0: words, models, the shortcut, transcribed files ─────────────

/** The extensions Hex's transcribe reads; the daemon enforces the same list. */
var MEDIA_EXTENSIONS = ["wav", "m4a", "mp4", "mov", "caf", "aiff", "aif",
    "mp3", "flac", "ogg", "oga", "opus", "webm"];

/** "" when AddWord would accept it, else why not (mirrors the daemon). */
function wordCheck(word) {
    var value = String(word === undefined || word === null ? "" : word).trim();
    if (value === "")
        return "empty";
    if (value.charAt(0) === "-")
        return "dash";
    if (Array.from(value).length > 200)
        return "long";
    for (var i = 0; i < value.length; i++) {
        var code = value.charCodeAt(i);
        if (code < 32 || code === 127)
            return "control";
    }
    return "";
}

/** Vocabulary() rows, trimmed, without empty or duplicate terms. */
function vocabularyRows(entries) {
    var rows = [];
    var seen = {};
    (entries || []).forEach(function (entry) {
        if (!entry || typeof entry !== "object")
            return;
        var term = String(entry.term || "").trim();
        if (term === "")
            return;
        var key = term.toLowerCase();
        if (seen[key] === true)
            return;
        seen[key] = true;
        var sounds = Array.isArray(entry.soundsLike) ? entry.soundsLike : [];
        rows.push({
            term: term,
            soundsLike: sounds.map(function (s) { return String(s).trim(); })
                .filter(function (s) { return s !== ""; })
        });
    });
    return rows;
}

/** Models() rows: what can be chosen, and what is chosen now. */
function modelRows(models) {
    return (models || []).filter(function (model) {
        return model && typeof model === "object" && String(model.id || "") !== "";
    }).map(function (model) {
        return {
            id: String(model.id),
            label: String(model.name || model.id),
            languages: Array.isArray(model.languages) ? model.languages.map(String) : [],
            size: String(model.size || ""),
            installed: model.installed === true,
            selected: model.selected === true
        };
    });
}

/** Shortcut()'s answer, else the one Status last carried, else "". */
function shortcutOf(shortcut, status) {
    var direct = String(shortcut === undefined || shortcut === null ? "" : shortcut).trim();
    if (direct !== "")
        return direct;
    return status ? String(status.shortcut || "").trim() : "";
}

/** Whether a picked path is one Hex can transcribe (the daemon checks again). */
function fileLooksAudio(path) {
    var name = String(path === undefined || path === null ? "" : path).toLowerCase();
    var dot = name.lastIndexOf(".");
    if (dot < 0)
        return false;
    return MEDIA_EXTENSIONS.indexOf(name.slice(dot + 1)) >= 0;
}

/** A Transcribed payload: the text only when the job succeeded. */
function transcriptionResult(json) {
    var data = null;
    try {
        data = JSON.parse(String(json));
    } catch (e) {
        data = null;
    }
    var ok = !!(data && data.ok === true);
    var text = ok && typeof data.text === "string" ? data.text : "";
    var error = data && data.error !== undefined && data.error !== null
        ? String(data.error) : "";
    return {
        ok: ok,
        chars: ok ? (Number(data.chars) || Array.from(text).length) : 0,
        text: text,
        error: ok ? "" : (error || "invalid")
    };
}
