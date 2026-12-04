.pragma library
// The chat's pure half: assembling a streamed answer, splitting it into plain
// text and code blocks, and ordering the model list. No HTML is ever built from
// model output; the QML draws plain text and monospace blocks only.
// Tested by kde/widget/tests/chat.test.mjs.

// ── The answer as blocks ─────────────────────────────────────────────────────

/**
 * Split model output into [{kind:"text"|"code", lang, text}].
 *
 * A fenced block starts at ``` and ends at the next ```; the first word after
 * the opening fence is its language. An unclosed fence is shown as code to the
 * end rather than mangled into prose.
 */
function splitBlocks(text) {
    var source = String(text === undefined || text === null ? "" : text);
    var blocks = [];
    var index = 0;
    while (index < source.length) {
        var fence = source.indexOf("```", index);
        if (fence < 0) {
            pushText(blocks, source.slice(index));
            break;
        }
        pushText(blocks, source.slice(index, fence));
        var after = fence + 3;
        var newline = source.indexOf("\n", after);
        if (newline < 0) {
            // "```python" and nothing else: an empty block, not prose.
            blocks.push({ kind: "code", lang: source.slice(after).trim().split(/\s+/)[0], text: "" });
            break;
        }
        var info = source.slice(after, newline).trim();
        var lang = info === "" ? "" : info.split(/\s+/)[0];
        var codeStart = newline + 1;
        var close = source.indexOf("```", codeStart);
        if (close < 0) {
            blocks.push({ kind: "code", lang: lang, text: trimFinalNewline(source.slice(codeStart)) });
            break;
        }
        blocks.push({ kind: "code", lang: lang, text: trimFinalNewline(source.slice(codeStart, close)) });
        index = close + 3;
        // The newline that ends the fence line belongs to the layout, not to
        // the next paragraph.
        if (source.charAt(index) === "\n")
            index += 1;
    }
    return blocks;
}

function trimFinalNewline(text) {
    return text.charAt(text.length - 1) === "\n" ? text.slice(0, -1) : text;
}

function pushText(blocks, text) {
    if (text === undefined || text === null)
        return;
    if (String(text).trim() === "")
        return;
    blocks.push({ kind: "text", lang: "", text: String(text) });
}

// ── Streaming ────────────────────────────────────────────────────────────────

/** Delta(turn, chunk): append to the assistant turn, leaving every other alone. */
function appendDelta(turns, turn, chunk) {
    var id = String(turn === undefined || turn === null ? "" : turn);
    var piece = chunk === undefined || chunk === null ? "" : String(chunk);
    return (turns || []).map(function (t) {
        if (!t || String(t.id) !== id)
            return t;
        var next = {};
        for (var key in t)
            if (Object.prototype.hasOwnProperty.call(t, key))
                next[key] = t[key];
        next.text = String(t.text || "") + piece;
        return next;
    });
}

/** Done(turn, json): the answer is complete (or was stopped), with its text. */
function completeTurn(turns, turn, payload) {
    var id = String(turn === undefined || turn === null ? "" : turn);
    var p = payload || {};
    return (turns || []).map(function (t) {
        if (!t || String(t.id) !== id)
            return t;
        var next = {};
        for (var key in t)
            if (Object.prototype.hasOwnProperty.call(t, key))
                next[key] = t[key];
        next.done = true;
        if (typeof p.text === "string")
            next.text = p.text;
        if (p.model !== undefined && p.model !== null && String(p.model) !== "")
            next.model = String(p.model);
        if (p.stopped === true)
            next.stopped = true;
        return next;
    });
}

/** Failed(turn, error): mark the turn so the view can show the reason. */
function failTurn(turns, turn, error) {
    var id = String(turn === undefined || turn === null ? "" : turn);
    return (turns || []).map(function (t) {
        if (!t || String(t.id) !== id)
            return t;
        var next = {};
        for (var key in t)
            if (Object.prototype.hasOwnProperty.call(t, key))
                next[key] = t[key];
        next.done = true;
        next.error = String(error === undefined || error === null ? "" : error);
        return next;
    });
}

function hasTurn(turns, turn) {
    var id = String(turn === undefined || turn === null ? "" : turn);
    var list = turns || [];
    for (var i = 0; i < list.length; i++)
        if (list[i] && String(list[i].id) === id)
            return true;
    return false;
}

/** The assistant turn still streaming, or ""; Stop needs its id. */
function streamingTurn(turns) {
    var list = turns || [];
    for (var i = list.length - 1; i >= 0; i--)
        if (list[i] && list[i].role === "assistant" && list[i].done === false)
            return String(list[i].id);
    return "";
}

/** The last answer, for the model line under the conversation. */
function lastAssistant(turns) {
    var list = turns || [];
    for (var i = list.length - 1; i >= 0; i--)
        if (list[i] && list[i].role === "assistant")
            return list[i];
    return null;
}

// ── Models ───────────────────────────────────────────────────────────────────

// Most useful first: the user's own plan, then local, then paid APIs.
var GROUP_ORDER = ["subscription", "harness", "api", "local", "other"];

/** The models grouped by kind, in a fixed order; a group with none is absent. */
function groupModels(models) {
    var by = {};
    (models || []).forEach(function (m) {
        if (!m || typeof m.id !== "string" || m.id === "")
            return;
        var kind = GROUP_ORDER.indexOf(String(m.kind)) >= 0 ? String(m.kind) : "other";
        if (!by[kind])
            by[kind] = [];
        by[kind].push(m);
    });
    return GROUP_ORDER.filter(function (kind) { return by[kind] !== undefined; })
        .map(function (kind) { return { group: kind, models: by[kind] }; });
}

/**
 * The picker as flat rows: a header per group, then its models. An unavailable
 * model stays in the list with its reason (the picker greys it out) instead of
 * disappearing, so the user learns why it is missing.
 */
function modelRows(models) {
    var rows = [];
    groupModels(models).forEach(function (group) {
        rows.push({ kind: "header", group: group.group, id: "", label: "",
                    available: true, why: "", current: false });
        group.models.forEach(function (m) {
            rows.push({
                kind: "model",
                group: group.group,
                id: String(m.id),
                label: String(m.label || m.id),
                available: m.available !== false,
                why: String(m.why || ""),
                current: m.current === true
            });
        });
    });
    return rows;
}

function currentModel(models) {
    var list = models || [];
    for (var i = 0; i < list.length; i++)
        if (list[i] && list[i].current === true && String(list[i].id) !== "")
            return String(list[i].id);
    for (var j = 0; j < list.length; j++)
        if (list[j] && list[j].available !== false && String(list[j].id) !== "")
            return String(list[j].id);
    return "";
}

function modelLabel(models, id) {
    var wanted = String(id === undefined || id === null ? "" : id);
    var list = models || [];
    for (var i = 0; i < list.length; i++)
        if (list[i] && String(list[i].id) === wanted)
            return String(list[i].label || list[i].id);
    return wanted;
}

// ── The input box ────────────────────────────────────────────────────────────

/**
 * One chat message: control characters out (a newline and a tab survive),
 * trimmed, capped. "" sends nothing.
 */
function cleanMessage(text) {
    var clean = String(text === undefined || text === null ? "" : text)
        .replace(/\r\n/g, "\n")
        .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, " ")
        .replace(/^\s+|\s+$/g, "");
    return clean === "" ? "" : clean.slice(0, 8000);
}

/**
 * Enter sends, Shift+Enter starts a new line. Keys are named so the QML's
 * Qt.Key_* numbers never reach this module.
 */
function enterAction(key, shift) {
    if (key !== "return" && key !== "enter")
        return "";
    return shift ? "newline" : "send";
}

// Harnesses the user asked not to be offered (still recognised when they run).
var HIDDEN = ["claude-omni", "gemini"];

/** The models to offer: without the hidden harnesses, and with Antigravity named alone. */
function shownModels(list) {
    return (list || []).filter(function (m) {
        return m && HIDDEN.indexOf(String(m.provider || String(m.id || "").split(":")[0])) < 0;
    }).map(function (m) {
        if (String(m.id) !== "google:subscription") return m;
        var copy = {};
        for (var k in m) copy[k] = m[k];
        copy.label = "Antigravity (your plan)";
        return copy;
    });
}

/** The harnesses to offer for a new session. */
function shownHarnesses(list) {
    return (list || []).filter(function (h) { return h && HIDDEN.indexOf(String(h.id || "")) < 0; });
}

/** Model names worth offering for a harness kind ("" is the harness's own default). */
function modelChoices(kind) {
    if (kind === "claude") return ["", "opus", "sonnet", "haiku"];
    return [""];
}

/** "3 min ago", "2 h ago", "5 d ago" from seconds since 1970. */
function since(updatedAt, nowMs) {
    var s = Math.max(0, Math.round(Number(nowMs) / 1000 - Number(updatedAt || 0)));
    if (s < 90) return "just now";
    if (s < 3600) return Math.round(s / 60) + " min ago";
    if (s < 86400) return Math.round(s / 3600) + " h ago";
    return Math.round(s / 86400) + " d ago";
}
