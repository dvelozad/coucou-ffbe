.pragma library
// The widget's pure half: grouping, the card queue, the click guard and the
// sprite placement. Everything here is testable without a bus or a screen
// (kde/widget/tests/logic.test.mjs). The QML files only read the results.

// ── Contract ─────────────────────────────────────────────────────────────────

/** A UI refuses a contract it does not know (CONTRACT.md, version 1.0). */
function acceptsContract(version) {
    var major = parseInt(String(version === undefined ? "" : version).split(".")[0], 10);
    return major === 1;
}

/**
 * Whether a D-Bus error means "this daemon does not have that interface".
 *
 * CONTRACT.md names org.freedesktop.DBus.Error.UnknownInterface for a 1.1
 * interface a daemon does not serve yet, but GDBus (and therefore the mock)
 * answers UnknownMethod whose message says "No such interface" when the object
 * exists without it. Both mean the same thing to a UI: hide that part.
 */
function interfaceMissing(errorName, message) {
    var name = String(errorName === undefined || errorName === null ? "" : errorName);
    if (name.indexOf("UnknownInterface") >= 0)
        return true;
    return name.indexOf("UnknownMethod") >= 0
        && /no such interface/i.test(String(message === undefined || message === null ? "" : message));
}

// ── Sessions ─────────────────────────────────────────────────────────────────

/** A session that left (state "gone") is not listed. */
function visibleSessions(sessions) {
    return (sessions || []).filter(function (s) { return s && s.state !== "gone"; });
}

function sessionById(sessions, id) {
    var list = visibleSessions(sessions);
    for (var i = 0; i < list.length; i++) if (list[i].id === id) return list[i];
    return null;
}

/** Machines, then workspaces, then sessions: one flat list for a ListView. */
function flattenTree(snapshot) {
    var groups = groupMachines(snapshot);
    var rows = [];
    groups.forEach(function (machine) {
        rows.push({ key: "m:" + machine.id, kind: "machine", machine: machine });
        machine.workspaces.forEach(function (workspace) {
            rows.push({ key: "w:" + machine.id + "/" + workspace.id, kind: "workspace",
                        machine: machine, workspace: workspace });
            workspace.sessions.forEach(function (session) {
                rows.push({ key: "s:" + session.id, kind: "session", session: session });
            });
        });
    });
    return rows;
}

/**
 * Machines are sorted local first, then reachable, then the rest; inside a
 * machine the workspaces keep herdr's order and unknown workspace ids follow;
 * inside a workspace the sessions that need a person come first.
 */
function groupMachines(snapshot) {
    var list = visibleSessions(snapshot && snapshot.sessions);
    var known = ((snapshot && snapshot.machines) || []).slice();
    var byMachine = {};
    list.forEach(function (s) {
        var id = String(s.machine || "local");
        if (!byMachine[id]) byMachine[id] = [];
        byMachine[id].push(s);
    });
    var machines = known.slice();
    Object.keys(byMachine).forEach(function (id) {
        var found = false;
        for (var i = 0; i < known.length; i++) if (known[i].id === id) found = true;
        if (!found) machines.push({ id: id, label: id, reachable: true, remote: true, workspaces: [] });
    });
    machines.sort(machineOrder);
    return machines.filter(function (m) { return byMachine[m.id] !== undefined; })
        .map(function (m) {
            return {
                id: m.id,
                label: String(m.label || m.id),
                reachable: m.reachable !== false,
                remote: !!m.remote,
                lastSeen: String(m.lastSeen || ""),
                workspaces: groupWorkspaces(m, byMachine[m.id])
            };
        });
}

function machineOrder(a, b) {
    if (a.id === "local" && b.id !== "local") return -1;
    if (b.id === "local" && a.id !== "local") return 1;
    var ar = a.reachable !== false, br = b.reachable !== false;
    if (ar !== br) return ar ? -1 : 1;
    return String(a.label || a.id).localeCompare(String(b.label || b.id));
}

function groupWorkspaces(machine, sessions) {
    var order = ((machine && machine.workspaces) || []).map(function (w) { return String(w.id); });
    var byWorkspace = {}, labels = {}, focused = {}, tabs = {};
    ((machine && machine.workspaces) || []).forEach(function (w) {
        tabs[String(w.id)] = w.tabs || [];
        labels[String(w.id)] = String(w.label || w.id);
        focused[String(w.id)] = !!w.focused;
    });
    sessions.forEach(function (s) {
        var id = String((s.pane && s.pane.workspace) || "");
        if (!byWorkspace[id]) byWorkspace[id] = [];
        byWorkspace[id].push(s);
    });
    var ids = order.filter(function (id) { return byWorkspace[id] !== undefined; });
    Object.keys(byWorkspace).forEach(function (id) {
        if (order.indexOf(id) < 0) ids.push(id);
    });
    return ids.map(function (id) {
        return {
            id: id,
            label: id === "" ? "Other" : (labels[id] || id),
            focused: !!focused[id],
            // herdr's tabs of this space, in its order: [{ id, label }].
            tabs: tabs[id] || [],
            sessions: sortSessions(byWorkspace[id])
        };
    });
}

function sortSessions(sessions) {
    return (sessions || []).slice().sort(function (a, b) {
        var ra = stateOrder(a.state), rb = stateOrder(b.state);
        if (ra !== rb) return ra - rb;
        return String(a.title || "").localeCompare(String(b.title || ""));
    });
}

function stateOrder(state) {
    if (state === "blocked") return 0;
    if (state === "error") return 1;
    if (state === "working") return 2;
    if (state === "done") return 3;
    return 4;
}

/** What the panel says: waiting first, else the session count. */
function summary(sessions, requests) {
    var out = { total: 0, waiting: 0, working: 0, done: 0, error: 0, unseen: 0 };
    visibleSessions(sessions).forEach(function (s) {
        out.total += 1;
        if (s.state === "blocked") out.waiting += 1;
        else if (s.state === "working") out.working += 1;
        else if (s.state === "error") { out.error += 1; out.waiting += 1; }
        else if (s.state === "done") {
            out.done += 1;
            if (!s.seen) out.unseen += 1;
        }
    });
    out.pending = (requests || []).length;
    out.waiting += out.pending;
    return out;
}

/** "waiting", "sessions" or "none": the QML chooses the wording. */
function panelMode(summary_) {
    if (!summary_ || summary_.total === 0) return "none";
    return summary_.waiting > 0 ? "waiting" : "sessions";
}

function panelCount(summary_) {
    if (!summary_) return 0;
    return summary_.waiting > 0 ? summary_.waiting : summary_.total;
}

/** The most urgent state of the whole portfolio, in the companion's words. */
function overallState(sessions, pendingCount) {
    var list = visibleSessions(sessions);
    if (pendingCount > 0) return "blocked";
    var seen = { blocked: 0, error: 0, working: 0, done: 0, unseen: 0 };
    list.forEach(function (s) {
        if (s.state === "blocked") seen.blocked += 1;
        else if (s.state === "error") seen.error += 1;
        else if (s.state === "working") seen.working += 1;
        else if (s.state === "done") { seen.done += 1; if (!s.seen) seen.unseen += 1; }
    });
    if (seen.blocked > 0) return "blocked";
    if (seen.error > 0) return "error";
    if (seen.working > 0) return "working";
    if (seen.unseen > 0) return "done";
    return "idle";
}

/** The companion's mood for a state; "" means "act the state's own animation". */
function moodFor(state, asleep) {
    if (asleep) return "sleep";
    if (state === "blocked") return "alert";
    if (state === "error") return "annoyed";
    if (state === "done") return "happy";
    return "";
}

/** A dot colour name the QML maps to a Kirigami theme colour. */
function dotFor(state, asleep) {
    if (asleep) return "disabled";
    if (state === "blocked" || state === "error") return "negative";
    if (state === "working") return "positive";
    return "neutral";
}

var IDLE_SLEEP_MS = 10 * 60 * 1000;

/** Asleep after ten minutes with nothing to report. */
function isAsleep(lastActivityMs, nowMs) {
    if (!lastActivityMs) return false;
    return (Number(nowMs) - Number(lastActivityMs)) >= IDLE_SLEEP_MS;
}

/** The last thing a session did, for its row. */
function lastStep(session) {
    var steps = (session && session.steps) || [];
    for (var i = steps.length - 1; i >= 0; i--) {
        var text = String((steps[i] && steps[i].text) || "");
        if (text !== "") return text;
    }
    return "";
}

/** "just now", "12 min", "3 h", "2 d"; "" when the date is not readable. */
function agoText(iso, nowMs) {
    var t = Date.parse(String(iso || ""));
    if (isNaN(t)) return "";
    var seconds = Math.max(0, Math.round((Number(nowMs) - t) / 1000));
    if (seconds < 60) return "just now";
    var minutes = Math.round(seconds / 60);
    if (minutes < 60) return minutes + " min ago";
    var hours = Math.round(minutes / 60);
    if (hours < 48) return hours + " h ago";
    return Math.round(hours / 24) + " d ago";
}

// ── The approval queue ───────────────────────────────────────────────────────

/** Oldest first: the card on top is the request that waited longest. */
function sortRequests(requests) {
    return (requests || []).filter(function (r) { return r && typeof r.id === "string"; })
        .slice()
        .sort(function (a, b) {
            var ca = String(a.createdAt || ""), cb = String(b.createdAt || "");
            if (ca !== cb) return ca < cb ? -1 : 1;
            return String(a.id).localeCompare(String(b.id));
        });
}

function requestById(requests, id) {
    var list = requests || [];
    for (var i = 0; i < list.length; i++) if (list[i].id === id) return list[i];
    return null;
}

/** Index in the queue, 0-based, or -1. */
function queueIndex(requests, id) {
    var list = requests || [];
    for (var i = 0; i < list.length; i++) if (list[i].id === id) return i;
    return -1;
}

var CLICK_GUARD_MS = 600;

/** A decision is allowed only this long after the card appeared. */
function clickAllowed(nowMs, shownAtMs) {
    if (!shownAtMs) return false;
    return (Number(nowMs) - Number(shownAtMs)) >= CLICK_GUARD_MS;
}

/** ClickEvidence, exactly the shape CONTRACT.md logs. */
function clickEvidence(nowMs, shownAtMs, x, y, pointer) {
    var name = pointer === "touch" || pointer === "pen" || pointer === "keyboard" ? pointer : "mouse";
    var since = shownAtMs ? Math.max(0, Math.round(Number(nowMs) - Number(shownAtMs))) : 0;
    return JSON.stringify({
        surface: "widget",
        pointer: name,
        msSinceShown: since,
        x: Math.round(Number(x) || 0),
        y: Math.round(Number(y) || 0)
    });
}

/** Qt's PointerDevice enum (TapHandler point.pointerType) as the contract's word. */
function pointerName(type) {
    if (type === 2) return "touch";
    if (type === 4) return "pen";
    return "mouse";
}

/** The question's options, as the card lists them. */
function optionsOf(question) {
    return ((question && question.options) || []).map(function (o) {
        return { label: String(o.label || ""), description: String(o.description || "") };
    }).filter(function (o) { return o.label !== ""; });
}

/** One answer per question: {question text: chosen label}; "" while incomplete. */
function answersJson(questions, picks) {
    var out = {};
    var list = questions || [];
    for (var i = 0; i < list.length; i++) {
        var q = String((list[i] && list[i].question) || "");
        var pick = picks ? picks[q] : undefined;
        var label = Array.isArray(pick) ? pick.join(", ") : String(pick === undefined ? "" : pick);
        if (q === "" || label === "") return "";
        out[q] = label;
    }
    return list.length === 0 ? "" : JSON.stringify(out);
}

// ── Launch ───────────────────────────────────────────────────────────────────

/** LaunchRequest JSON, or "" when the form is not ready (CONTRACT.md). */
function launchRequest(fields) {
    var f = fields || {};
    var harness = String(f.harness || "");
    var machine = String(f.machine || "");
    var cwd = String(f.cwd || "");
    var prompt = String(f.prompt || "").trim();
    if (harness === "" || machine === "") return "";
    if (cwd === "" || cwd.charAt(0) !== "/") return "";
    if (prompt === "") return "";
    return JSON.stringify({
        harness: harness,
        machine: machine,
        project: f.project ? String(f.project) : null,
        cwd: cwd,
        workspace: f.workspace ? String(f.workspace) : null,
        worktree: null,
        model: f.model ? String(f.model).slice(0, 100) : null,
        prompt: prompt.slice(0, 8000),
        name: null
    });
}

/** A reply box line: control characters out, capped; "" sends nothing. */
function replyText(text) {
    var clean = String(text === undefined || text === null ? "" : text)
        .replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, " ")
        .replace(/^\s+|\s+$/g, "");
    return clean === "" ? "" : clean.slice(0, 2000);
}

var ANSWER_KEYS = ["up", "down", "left", "right", "enter", "esc", "tab",
                   "y", "n", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

function keyAllowed(key) {
    return ANSWER_KEYS.indexOf(String(key)) >= 0;
}

// ── Sprites (same rules as linux/plasma/org.coucou.lab/contents/code/lab.js) ─

/** Which animation a state loops; only poses that stay in place come first. */
function animFor(state, animations) {
    var wanted = state === "blocked" ? ["standby", "magic_standby", "magic_atk"]
               : state === "working" ? ["magic_standby", "magic_atk", "standby"]
               : state === "done" ? ["win"] : [];
    for (var i = 0; i < wanted.length; i++)
        if (animations && animations[wanted[i]]) return wanted[i];
    return "idle";
}

/** Where frame `i` sits in its sheet. Sheets with `cols` are grids. */
function frameOrigin(anim, i) {
    var cols = anim.cols || anim.count;
    var n = ((i % anim.count) + anim.count) % anim.count;
    return { x: (n % cols) * anim.frameW, y: Math.floor(n / cols) * anim.frameH };
}

/** How long frame `i` stays up, from the sheet's own 60-per-second ticks. */
function frameMs(anim, i) {
    if (!anim) return 250;
    var frame = Math.abs(Number(i) || 0);
    if (anim.delays && anim.delays.length === anim.count)
        return Math.max(16, Math.round(anim.delays[frame % anim.count] * 1000 / 60));
    return Math.round(1000 / Math.max(1, anim.fps || 4));
}

/** The sheet each reaction plays, in order of preference, and what it throws. */
var MOODS = {
    greet:   { sheets: ["win", "standby"], ms: 1900, particle: "" },
    happy:   { sheets: ["win", "standby"], ms: 2600, particle: "star" },
    love:    { sheets: ["win"], ms: 2200, particle: "heart" },
    alert:   { sheets: ["jump", "magic_standby"], ms: 1400, particle: "alert" },
    annoyed: { sheets: ["standby", "move"], ms: 800, particle: "sweat" },
    dizzy:   { sheets: ["dying", "dead"], ms: 3300, particle: "spark" },
    gulp:    { sheets: ["magic_standby", "standby"], ms: 900, particle: "spark" },
    sleep:   { sheets: ["dead", "dying"], ms: 0, particle: "z" }
};

function moodSheet(mood, animations) {
    var m = MOODS[mood];
    if (!m || !animations) return "";
    for (var i = 0; i < m.sheets.length; i++) if (animations[m.sheets[i]]) return m.sheets[i];
    return "";
}

/**
 * Where a frame goes in a box, at the idle frame's scale, so the character
 * never changes size: any other frame's feet land on the idle frame's.
 */
function framePlace(anim, idle, boxW, boxH) {
    var zoom = Math.min(boxH / idle.frameH, boxW / idle.frameW);
    var x = (boxW - idle.frameW * zoom) / 2, y = boxH - idle.frameH * zoom;
    if (anim.anchor && idle.anchor) {
        x += (idle.anchor[0] - anim.anchor[0]) * zoom;
        y += (idle.anchor[1] - anim.anchor[1]) * zoom;
    } else {
        x += (idle.frameW - anim.frameW) * zoom / 2;
        y += (idle.frameH - anim.frameH) * zoom;
    }
    return { x: x, y: y, zoom: zoom };
}

/** framePlace for a tiny box: sized by the character, not the whole frame. */
function iconPlace(anim, idle, boxW, boxH) {
    if (!idle.charH || !anim.anchor || !idle.anchor) return framePlace(anim, idle, boxW, boxH);
    var zoom = boxH * 1.15 / idle.charH;
    return { x: boxW / 2 - anim.anchor[0] * zoom, y: boxH * 0.96 - anim.anchor[1] * zoom, zoom: zoom };
}

/** The three slaps in 1.7 s that make the companion dizzy (the original's). */
function slap(times, nowMs) {
    var kept = (times || []).filter(function (t) { return nowMs - t < 1700; });
    kept.push(nowMs);
    return kept.length >= 3 ? { times: [], dizzy: true } : { times: kept, dizzy: false };
}

// ── Sounds ───────────────────────────────────────────────────────────────────

/** The original Coucou sound for each event. */
var SOUNDS = { request: "approval", done: "finish", error: "error", send: "send" };

// ── The drawer ───────────────────────────────────────────────────────────────

/**
 * Which side of the screen a drawer opened from `edge` belongs on: "left" or
 * "right" for an edge or corner on that side, "" for the top, the bottom or no
 * edge at all (the drawer then stays where it was).
 */
function drawerSide(edge) {
    var text = String(edge === undefined || edge === null ? "" : edge);
    if (text === "left" || text === "top-left" || text === "bottom-left") return "left";
    if (text === "right" || text === "top-right" || text === "bottom-right") return "right";
    return "";
}
