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
