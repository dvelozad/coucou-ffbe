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

// ── Models inside a provider (contract 1.8) ──────────────────────────────────

/** "claude-code:opus" → "claude-code"; an id without a colon is its provider. */
function providerOf(id) {
    var text = String(id === undefined || id === null ? "" : id);
    var at = text.indexOf(":");
    return at < 0 ? text : text.slice(0, at);
}

/**
 * The provider field of the model `id` in a Models list, because the id prefix
 * is not always it (a local server's model is `local:ollama` while its provider
 * is `ollama`, and ModelsOf takes the provider field). Falls back to the prefix.
 */
function providerFor(models, id) {
    var wanted = String(id === undefined || id === null ? "" : id);
    var list = models || [];
    for (var i = 0; i < list.length; i++) {
        if (list[i] && String(list[i].id) === wanted) {
            var provider = String(list[i].provider || "");
            if (provider !== "") return provider;
        }
    }
    return providerOf(wanted);
}

/**
 * The picker with a second level: the same grouped provider rows, and under
 * the provider row whose id is `expandedId`, the models Chat1.ModelsOf listed.
 * `info` maps a provider to { items: array|null, error: string } (null items is
 * "still reading"); `labels` maps a model id to the name ModelsOf gave it, so a
 * chosen submodel shows as "Opus" even when Models appends a catalogue row for
 * it labelled with the id. A "Persona…" row is always last.
 */
function extendedModelRows(models, expandedId, info, labels) {
    var byProvider = info || {};
    var extra = labels || {};
    var open = String(expandedId === undefined || expandedId === null ? "" : expandedId);
    var rows = [];
    groupModels(models).forEach(function (group) {
        rows.push({ kind: "header", group: group.group, id: "", provider: "",
                    label: "", available: true, why: "", current: false, expanded: false });
        group.models.forEach(function (m) {
            var id = String(m.id);
            var provider = String(m.provider || providerOf(id));
            rows.push({
                kind: "model",
                group: group.group,
                id: id,
                provider: provider,
                label: String(extra[id] || m.label || id),
                available: m.available !== false,
                why: String(m.why || ""),
                current: m.current === true,
                expanded: id === open
            });
            if (id !== open)
                return;
            var entry = byProvider[provider];
            if (entry === undefined || entry === null || entry.items === null
                    || entry.items === undefined) {
                rows.push({ kind: "sub-loading", group: group.group, id: "", provider: provider,
                            label: "", available: false, why: "", current: false, expanded: false });
            } else if (String(entry.error === undefined || entry.error === null ? "" : entry.error) !== "") {
                rows.push({ kind: "sub-error", group: group.group, id: "", provider: provider,
                            label: "", available: false, why: "", current: false, expanded: false });
            } else if (!Array.isArray(entry.items) || entry.items.length === 0) {
                rows.push({ kind: "sub-empty", group: group.group, id: "", provider: provider,
                            label: "", available: false, why: "", current: false, expanded: false });
            } else {
                entry.items.forEach(function (sub) {
                    rows.push({
                        kind: "submodel",
                        group: group.group,
                        id: String(sub.id === undefined || sub.id === null ? "" : sub.id),
                        provider: provider,
                        label: String(sub.label || sub.id || ""),
                        // The provider's own availability covers its models.
                        available: m.available !== false,
                        why: String(m.why || ""),
                        current: sub.current === true,
                        expanded: false
                    });
                });
            }
        });
    });
    rows.push({ kind: "persona", group: "", id: "", provider: "", label: "",
                available: true, why: "", current: false, expanded: false });
    return rows;
}

// ── The persona (contract 1.8) ───────────────────────────────────────────────

/**
 * The text the daemon would keep: a line break and a tab survive, every other
 * control character is dropped, surrounding whitespace is trimmed, and the
 * result is at most 2000 characters. "" clears the persona.
 */
function cleanPersona(text) {
    var clean = String(text === undefined || text === null ? "" : text)
        .replace(/\r\n?/g, "\n")
        .replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "")
        .replace(/^\s+|\s+$/g, "");
    var chars = Array.from(clean);
    return chars.length > 2000 ? chars.slice(0, 2000).join("") : clean;
}

/** What a failed ModelsOf/Regenerate/Persona call means, in words. */
function errorText(name, message) {
    var said = String(message === undefined || message === null ? "" : message).trim();
    switch (String(name || "")) {
    case "org.coucou.Error.Unavailable":
        return said !== "" ? said : "An answer is still being written; stop it first.";
    case "org.coucou.Error.Invalid":
        return said !== "" ? said : "The chat cannot do that with this conversation.";
    case "org.coucou.Error.NotFound":
        return said !== "" ? said : "The daemon does not know that provider.";
    default:
        return said !== "" ? said
            : "The chat could not do that (" + (String(name || "") || "no error name") + ").";
    }
}
