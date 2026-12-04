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
