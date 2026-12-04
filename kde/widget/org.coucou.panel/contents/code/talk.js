// The session page's conversation: small pure helpers for how an item reads.
.pragma library

/** A colour role for a tool's dot: running | ok | error. */
function dot(item) {
    var r = String((item && item.result) || "");
    return r === "error" ? "error" : r === "running" ? "running" : "ok";
}

/** "+3 lines" under a tool's result, or "". */
function moreText(item) {
    var n = Number((item && item.more) || 0);
    return n > 0 ? "… +" + n + (n === 1 ? " line" : " lines") : "";
}

/** A result line's role, so diffs and failures read at a glance. */
function lineRole(line) {
    var t = String(line || "");
    if (/^\+(?!\+)/.test(t)) return "added";
    if (/^-(?!-)/.test(t)) return "removed";
    if (/\b(error|failed|fatal|panicked|traceback)\b/i.test(t)) return "bad";
    if (/\b(ok|passed|success|done)\b/i.test(t)) return "good";
    return "plain";
}

/** Whether an item starts a new turn (more room above it). */
function opens(items, index) {
    if (index <= 0) return false;
    var a = String(items[index - 1].kind), b = String(items[index].kind);
    return b === "user" || (a === "user") || (a === "tool" && b === "assistant");
}

/** "3 files  +12 −3" from a session's diffs, or "". */
function diffLine(diffs) {
    var list = diffs || [];
    if (!list.length) return "";
    var a = 0, r = 0;
    list.forEach(function (d) { a += Number(d.added || 0); r += Number(d.removed || 0); });
    return list.length + (list.length === 1 ? " file" : " files") + "  +" + a + " −" + r;
}

/** Text made safe inside styled text. */
function escape(text) {
    return String(text || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/**
 * A harness's status lines as chips: [{ label, value, tone, mono }].
 * tone: plain | warn | bad.
 */
function chips(status, contextPct) {
    var s = status || {}, out = [];
    if (s.model) out.push({ label: s.provider ? String(s.provider) : "model", value: String(s.model), tone: "plain", mono: true });
    var ctx = Number(contextPct);
    if (ctx >= 0)
        out.push({ label: "context", value: Math.round(ctx) + "%" + (s.contextOf ? " of " + s.contextOf : ""),
                   tone: ctx >= 85 ? "bad" : ctx >= 65 ? "warn" : "plain", mono: true });
    if (s.quotaPct !== undefined)
        out.push({ label: String(s.quotaLabel || "quota"), value: Math.round(Number(s.quotaPct)) + "%",
                   tone: Number(s.quotaPct) >= 90 ? "bad" : Number(s.quotaPct) >= 75 ? "warn" : "plain", mono: true });
    if (s.cost) out.push({ label: "session", value: String(s.cost), tone: "plain", mono: true });
    if (s.mode) out.push({ label: "mode", value: String(s.mode), tone: /bypass/i.test(String(s.mode)) ? "warn" : "plain", mono: false });
    if (Number(s.agents) > 0) out.push({ label: "agents", value: String(s.agents), tone: "plain", mono: true });
    if (Number(s.shells) > 0) out.push({ label: "shells", value: String(s.shells), tone: "plain", mono: true });
    return out;
}

/**
 * A task list for showing: what is being done first, then what is left, then
 * a few of the finished ones; `hidden` counts the finished ones left out.
 */
function taskRows(tasks, doneShown) {
    var items = (tasks && tasks.items) || [];
    var pick = function (status) { return items.filter(function (t) { return t.status === status; }); };
    var done = pick("done"), keep = Math.max(0, Number(doneShown) || 0);
    var rows = pick("active").concat(pick("pending"), done.slice(0, keep));
    return { rows: rows, hidden: Math.max(0, done.length - keep) + Number((tasks && tasks.more) || 0) };
}

/** 0..1 of a task list finished. */
function taskProgress(tasks) {
    var total = Number((tasks && tasks.total) || 0);
    return total > 0 ? Math.max(0, Math.min(1, Number(tasks.done || 0) / total)) : 0;
}

/** "+12 −3" for an edit's diff, "new file · 40 lines" for a file written. */
function diffNote(diff) {
    if (!diff) return "";
    if (diff.created) return "new file · " + Number(diff.added || 0) + (Number(diff.added) === 1 ? " line" : " lines");
    return "+" + Number(diff.added || 0) + " −" + Number(diff.removed || 0);
}
