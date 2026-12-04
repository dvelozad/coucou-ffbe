// Mission Control's shape for the widget: the sections as rows, grouped jobs
// with their counts, deadline tones, and the few labels a dashboard's own
// strings do not give (a time of day, "tomorrow 09:00", "in 3 h", an age).
// Everything here is pure; LabPage.qml only lays the rows out.
.pragma library

var DEFAULT_CAP = 8;

// ── Reading the snapshot ─────────────────────────────────────────────────────

/** A section object, or null when the dashboard did not serve it at all. */
function section(snapshot, name) {
    var value = snapshot ? snapshot[name] : null;
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
}

function listOf(snapshot, name) {
    var sect = section(snapshot, name);
    return sect && Array.isArray(sect.items) ? sect.items : [];
}

/** "Mission Control answered the last poll" — false for null as well. */
function reachable(snapshot) {
    return snapshot !== null && snapshot !== undefined && snapshot.reachable === true;
}

/** A list capped at `limit`, never null. */
function take(list, limit) {
    if (!Array.isArray(list))
        return [];
    var n = Number(limit);
    if (!isFinite(n) || n < 0)
        n = DEFAULT_CAP;
    return list.slice(0, Math.floor(n));
}

function text(value) {
    return String(value === undefined || value === null ? "" : value).trim();
}

function numberOrNull(value) {
    return typeof value === "number" && isFinite(value) ? value : null;
}

// ── Ages and times ───────────────────────────────────────────────────────────

/** "just now", "12 min ago", "3 h ago", "2 d ago"; "" when unreadable. */
function ageText(asOf, nowMs) {
    var at = Date.parse(text(asOf));
    if (isNaN(at))
        return "";
    var seconds = Math.max(0, Math.round((Number(nowMs) - at) / 1000));
    if (seconds < 60) return "just now";
    var minutes = Math.round(seconds / 60);
    if (minutes < 60) return minutes + " min ago";
    var hours = Math.round(minutes / 60);
    if (hours < 48) return hours + " h ago";
    return Math.round(hours / 24) + " d ago";
}

function pad2(n) {
    return (n < 10 ? "0" : "") + n;
}

function clock(date) {
    return pad2(date.getHours()) + ":" + pad2(date.getMinutes());
}

function sameDay(a, b) {
    return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth()
        && a.getDate() === b.getDate();
}

function dayStart(date) {
    return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/**
 * When a calendar event is, from the fields the daemon gives: "all day", "in
 * 3 h" for the next few hours, "tomorrow 09:00", "Fri 09:00" within a week,
 * "2026-12-12 09:00" beyond it. A clock the daemon passed through in another
 * shape is shown as it came, never guessed at.
 */
function whenLabel(start, allDay, nowMs) {
    if (allDay === true)
        return "all day";
    var raw = text(start);
    var at = Date.parse(raw);
    if (isNaN(at))
        return raw;
    var when = new Date(at);
    var now = new Date(Number(nowMs));
    var minutes = Math.round((at - Number(nowMs)) / 60000);
    if (minutes >= 15 && minutes < 12 * 60)
        return minutes < 60 ? "in " + minutes + " min"
                           : "in " + Math.round(minutes / 60) + " h";
    if (sameDay(when, now))
        return clock(when);
    var tomorrow = new Date(dayStart(now) + 24 * 3600 * 1000);
    if (sameDay(when, tomorrow))
        return "tomorrow " + clock(when);
    var week = new Date(dayStart(now) + 7 * 24 * 3600 * 1000);
    if (when.getTime() < week.getTime()) {
        var days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        return days[when.getDay()] + " " + clock(when);
    }
    return when.getFullYear() + "-" + pad2(when.getMonth() + 1) + "-" + pad2(when.getDate())
        + " " + clock(when);
}

/** A mail row's when: its ISO time when there is one, else the dashboard's label. */
function mailWhen(item, nowMs) {
    var at = Date.parse(text(item && item.at));
    if (!isNaN(at)) {
        var when = new Date(at);
        var now = new Date(Number(nowMs));
        if (sameDay(when, now))
            return clock(when);
        var yesterday = new Date(dayStart(now) - 24 * 3600 * 1000);
        if (sameDay(when, yesterday))
            return "yesterday";
        var days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        if (now.getTime() - at < 7 * 24 * 3600 * 1000)
            return days[when.getDay()];
        return when.getFullYear() + "-" + pad2(when.getMonth() + 1) + "-" + pad2(when.getDate());
    }
    return text(item && item.when);
}

// ── Mail ─────────────────────────────────────────────────────────────────────

/**
 * The Mail section, or null when the dashboard does not serve it:
 * { unread: number|null, items: [{from, subject, when, account}], more }.
 */
function mailRows(snapshot, nowMs, limit) {
    var mail = section(snapshot, "mail");
    if (mail === null)
        return null;
    var rows = listOf(snapshot, "mail").map(function (item) {
        return {
            from: text(item && item.from),
            subject: text(item && item.subject),
            when: mailWhen(item, nowMs),
            account: text(item && item.account)
        };
    });
    var shown = take(rows, limit);
    return { unread: numberOrNull(mail.unread), items: shown,
             more: Math.max(0, rows.length - shown.length) };
}

// ── Calendar ─────────────────────────────────────────────────────────────────

/** An event's start or end in milliseconds, or NaN when it has no readable time. */
function eventMs(item, key) {
    var at = Date.parse(text(item && item[key]));
    return isNaN(at) ? NaN : at;
}

/**
 * The next calendar items, earliest first: { items: [{title, when, where,
 * allDay}], more }, or null when the section is absent. An event that already
 * ended is left out; one in another date shape is kept in the daemon's order.
 */
function calendarRows(snapshot, nowMs, limit) {
    var calendar = section(snapshot, "calendar");
    if (calendar === null)
        return null;
    var now = Number(nowMs);
    var today = dayStart(new Date(now));
    var rows = listOf(snapshot, "calendar").map(function (item) {
        var startMs = eventMs(item, "start");
        var endMs = eventMs(item, "end");
        return {
            title: text(item && item.title),
            when: whenLabel(item && item.start, item && item.allDay === true, now),
            where: text(item && item.where),
            allDay: item && item.allDay === true,
            sort: isNaN(startMs) ? Number.MAX_SAFE_INTEGER : startMs,
            done: item && item.allDay === true ? (isNaN(startMs) || startMs < today)
                : (!isNaN(endMs) ? endMs < now : (!isNaN(startMs) && startMs < now - 12 * 3600 * 1000))
        };
    }).filter(function (row) { return !row.done; });
    rows.sort(function (a, b) {
        if (a.sort !== b.sort) return a.sort < b.sort ? -1 : 1;
        return 0;
    });
    var shown = take(rows, limit);
    return { items: shown, more: Math.max(0, rows.length - shown.length) };
}

// ── Jobs ─────────────────────────────────────────────────────────────────────

function normalizeState(state) {
    return text(state).toLowerCase();
}

function jobTone(state) {
    var s = normalizeState(state);
    if (s === "failed" || s === "error") return "error";
    if (s === "running" || s === "active") return "running";
    if (s === "pending" || s === "waiting") return "waiting";
    return "quiet";
}

/** One cluster's count: the dashboard's own number, else counted, else null. */
function countOf(summary, key, jobs, state) {
    if (summary !== null) {
        if (typeof summary[key] === "number" && isFinite(summary[key]))
            return summary[key];
        return null;
    }
    return jobs.filter(function (job) { return normalizeState(job && job.state) === state; }).length;
}

/**
 * The jobs grouped by cluster, in the dashboard's cluster order: each
 * { cluster, ok, running, pending, failed, jobs: [{name, state, elapsed, tone}],
 * more }. A count is null when the dashboard gave none; the page says so
 * rather than pretending zero. null when the jobs section is absent.
 */
function jobGroups(snapshot, perCluster) {
    var jobs = section(snapshot, "jobs");
    if (jobs === null)
        return null;
    var order = [], byCluster = {};
    function ensure(name) {
        var key = name === "" ? "unknown" : name;
        if (byCluster[key] === undefined) {
            byCluster[key] = { cluster: key, ok: true, summary: null, jobs: [] };
            order.push(key);
        }
        return byCluster[key];
    }
    (Array.isArray(jobs.clusters) ? jobs.clusters : []).forEach(function (cluster) {
        var group = ensure(text(cluster && cluster.cluster));
        group.summary = cluster;
        if (cluster && cluster.ok === false)
            group.ok = false;
    });
    listOf(snapshot, "jobs").forEach(function (job) {
        ensure(text(job && job.cluster)).jobs.push(job);
    });
    return order.map(function (key) {
        var group = byCluster[key];
        var rows = group.jobs.map(function (job) {
            return {
                name: text(job && job.name),
                state: normalizeState(job && job.state),
                elapsed: text(job && job.elapsed),
                tone: jobTone(job && job.state)
            };
        });
        var shown = take(rows, perCluster);
        return {
            cluster: group.cluster,
            ok: group.ok,
            running: countOf(group.summary, "running", rows, "running"),
            pending: countOf(group.summary, "pending", rows, "pending"),
            failed: countOf(group.summary, "failed", rows, "failed"),
            jobs: shown,
            more: Math.max(0, rows.length - shown.length)
        };
    });
}

// ── Goals and deadlines ──────────────────────────────────────────────────────

/** { title, pct: 0..100 or null, current, ideal }, or null when absent. */
function goalRows(snapshot, limit) {
    if (section(snapshot, "goals") === null)
        return null;
    var rows = listOf(snapshot, "goals").map(function (goal) {
        var done = numberOrNull(goal && goal.done);
        var total = numberOrNull(goal && goal.total);
        var pct = done !== null && total !== null && total > 0
            ? Math.max(0, Math.min(100, Math.round(done * 100 / total))) : null;
        return {
            title: text(goal && goal.title),
            pct: pct,
            done: done,
            total: total,
            current: text(goal && goal.current),
            ideal: text(goal && goal.ideal)
        };
    });
    var shown = take(rows, limit);
    return { items: shown, more: Math.max(0, rows.length - shown.length) };
}

/** The brief's thresholds: amber under 7 days, red under 2. */
function deadlineTone(daysLeft) {
    if (typeof daysLeft !== "number" || !isFinite(daysLeft))
        return "unknown";
    if (daysLeft < 2) return "urgent";
    if (daysLeft < 7) return "soon";
    return "normal";
}

/** "3 d overdue", "today", "tomorrow", "in 6 d"; the dashboard's label next. */
function deadlineWhen(daysLeft, dueLabel, due) {
    if (typeof daysLeft === "number" && isFinite(daysLeft)) {
        var days = Math.round(daysLeft);
        if (days < -1) return Math.abs(days) + " d overdue";
        if (days === -1) return "1 d overdue";
        if (days === 0) return "today";
        if (days === 1) return "tomorrow";
        return "in " + days + " d";
    }
    var said = text(dueLabel);
    if (said !== "") return said;
    return text(due);
}

/**
 * Deadlines, nearest first (an unknown number of days last): { items: [{title,
 * when, daysLeft, tone, project}], more }, or null when the section is absent.
 */
function deadlineRows(snapshot, limit) {
    if (section(snapshot, "deadlines") === null)
        return null;
    var rows = listOf(snapshot, "deadlines").map(function (deadline) {
        var days = numberOrNull(deadline && deadline.daysLeft);
        return {
            title: text(deadline && deadline.title),
            when: deadlineWhen(days, deadline && deadline.dueLabel, deadline && deadline.due),
            daysLeft: days,
            tone: deadlineTone(days),
            project: text(deadline && deadline.project)
        };
    });
    rows.sort(function (a, b) {
        var ad = a.daysLeft === null ? Number.MAX_SAFE_INTEGER : a.daysLeft;
        var bd = b.daysLeft === null ? Number.MAX_SAFE_INTEGER : b.daysLeft;
        if (ad !== bd) return ad < bd ? -1 : 1;
        return a.title.localeCompare(b.title);
    });
    var shown = take(rows, limit);
    return { items: shown, more: Math.max(0, rows.length - shown.length) };
}
