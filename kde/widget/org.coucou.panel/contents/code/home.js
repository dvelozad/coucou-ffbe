// Home's shape: the flat rows the daemon layer keeps, regrouped into machines
// and workspaces for cards, and the few words above them. Pure functions.
.pragma library

/** [{ machine, workspaces: [{ workspace, sessions: [] }], count }] from the flat rows. */
function machines(rows) {
    var out = [], machine = null, workspace = null;
    (rows || []).forEach(function (row) {
        if (row.kind === "machine") {
            machine = { machine: row.machine, workspaces: [], count: 0 };
            workspace = null;
            out.push(machine);
        } else if (row.kind === "workspace" && machine) {
            workspace = { workspace: row.workspace, sessions: [] };
            machine.workspaces.push(workspace);
        } else if (row.kind === "session" && workspace) {
            workspace.sessions.push(row.session);
            machine.count += 1;
        }
    });
    // A workspace with nobody in it says nothing.
    out.forEach(function (m) {
        m.workspaces = m.workspaces.filter(function (w) { return w.sessions.length > 0; });
    });
    return out.filter(function (m) { return m.count > 0 || m.machine.reachable === false; });
}

var URGENCY = { blocked: 0, error: 1, working: 2, done: 3, idle: 4, gone: 5 };

/**
 * Who stands on the stage: this machine's sessions first, the ones that need a
 * person in front, at most `limit`.
 */
function cast(sessions, limit) {
    var list = (sessions || []).filter(function (s) { return s && s.state !== "gone"; });
    list.sort(function (a, b) {
        var la = a.machine === "local" ? 0 : 1, lb = b.machine === "local" ? 0 : 1;
        if (la !== lb) return la - lb;
        var ua = a.state === "done" && a.seen === false ? 2.5 : (URGENCY[a.state] === undefined ? 4 : URGENCY[a.state]);
        var ub = b.state === "done" && b.seen === false ? 2.5 : (URGENCY[b.state] === undefined ? 4 : URGENCY[b.state]);
        if (ua !== ub) return ua - ub;
        return String(a.id) < String(b.id) ? -1 : 1;
    });
    return list.slice(0, limit);
}

function greeting(hour) {
    if (hour < 5) return "Still up";
    if (hour < 12) return "Good morning";
    if (hour < 18) return "Good afternoon";
    return "Good evening";
}

/** "2 waiting for you · 3 working · 44 sessions". */
function statusLine(summary) {
    if (!summary || !summary.total) return "No sessions yet";
    var parts = [];
    if (summary.waiting > 0) parts.push(summary.waiting + " waiting for you");
    if (summary.working > 0) parts.push(summary.working + " working");
    if (summary.unseen > 0) parts.push(summary.unseen + " finished");
    parts.push(summary.total + (summary.total === 1 ? " session" : " sessions"));
    return parts.join(" · ");
}

/** "remote · 12 sessions" / "5 sessions". */
function machineNote(group) {
    var n = group.count + (group.count === 1 ? " session" : " sessions");
    return group.machine.remote ? "remote · " + n : n;
}

/** One machine's sessions as a single list, the urgent first, each with its workspace's label. */
function battles(group) {
    var out = [];
    ((group && group.workspaces) || []).forEach(function (w) {
        w.sessions.forEach(function (s) { out.push({ session: s, workspace: String(w.workspace.label || "") }); });
    });
    function rank(s) {
        if (s.state === "done" && s.seen === false) return 2.5;
        return URGENCY[s.state] === undefined ? 4 : URGENCY[s.state];
    }
    out.sort(function (a, b) {
        var ra = rank(a.session), rb = rank(b.session);
        if (ra !== rb) return ra - rb;
        return String(a.session.id) < String(b.session.id) ? -1 : 1;
    });
    return out;
}

/** How many of a machine's sessions are in a fight, and how many wait for a person. */
function machineCounts(group) {
    var live = 0, waiting = 0;
    ((group && group.workspaces) || []).forEach(function (w) {
        w.sessions.forEach(function (s) {
            if (s.state === "working") live += 1;
            if (s.state === "blocked" || s.state === "error") waiting += 1;
        });
    });
    return { live: live, waiting: waiting, total: group ? group.count : 0 };
}

/**
 * One machine as herdr lays it out: its spaces, their tabs, the sessions in
 * each. A flat list of rows for one column:
 *   { kind: "space", key, label, focused, total, working, waiting, folded, tab }
 *   { kind: "tab", key, label, total }
 *   { kind: "session", key, session, workspace, tab }
 * Spaces and tabs keep herdr's order; sessions inside a tab put the ones that
 * need a person first. A space with a single tab names it on its own line
 * (`tab`) instead of a tab row. `folded` is { spaceKey: true }.
 */
function outline(group, folded) {
    var rows = [];
    ((group && group.workspaces) || []).forEach(function (w) {
        var space = w.workspace, key = "space:" + String(space.id);
        var labels = {}, order = [];
        (space.tabs || []).forEach(function (t) { labels[String(t.id)] = String(t.label || ""); order.push(String(t.id)); });
        var byTab = {};
        w.sessions.forEach(function (s) {
            var id = String((s.pane && s.pane.tab) || "");
            if (!byTab[id]) byTab[id] = [];
            byTab[id].push(s);
        });
        var tabs = order.filter(function (id) { return byTab[id] !== undefined; });
        Object.keys(byTab).forEach(function (id) { if (tabs.indexOf(id) < 0) tabs.push(id); });
        var working = 0, waiting = 0;
        w.sessions.forEach(function (s) {
            if (s.state === "working") working += 1;
            if (s.state === "blocked" || s.state === "error") waiting += 1;
        });
        var closed = !!(folded && folded[key]);
        var single = tabs.length === 1;
        rows.push({ kind: "space", key: key, label: String(space.label || ""), focused: space.focused === true,
                    total: w.sessions.length, working: working, waiting: waiting, folded: closed,
                    tab: single ? tabName(labels[tabs[0]], tabs[0]) : "" });
        if (closed) return;
        tabs.forEach(function (id) {
            var name = tabName(labels[id], id);
            if (!single)
                rows.push({ kind: "tab", key: "tab:" + String(space.id) + "/" + id, label: name, total: byTab[id].length });
            battles({ workspaces: [{ workspace: space, sessions: byTab[id] }] }).forEach(function (b) {
                rows.push({ kind: "session", key: String(b.session.id), session: b.session,
                            workspace: String(space.label || ""), tab: name });
            });
        });
    });
    return rows;
}

/** A tab's name: its label, or "Tab 2" from its id when herdr gave it only a number or nothing. */
function tabName(label, id) {
    var text = String(label || "").trim();
    if (text !== "" && !/^\d+$/.test(text)) return text;
    var m = /t(\d+)$/.exec(String(id || ""));
    if (text !== "") return "Tab " + text;
    return m ? "Tab " + m[1] : "";
}
