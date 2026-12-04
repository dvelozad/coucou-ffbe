// The recap's pure half: the totals in words, the per-day bars, the small
// shares in the by-harness/machine/project lists, and the week's dates and
// facts. Nothing here draws; RecapPage.qml only lays the rows out.
.pragma library

var RANGES = ["today", "week", "month", "all"];

var MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun",
              "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

// ── Numbers and words ────────────────────────────────────────────────────────

/** "6 h 48 min", "42 min", "0 min" from seconds. */
function workedText(seconds) {
    var total = Math.max(0, Math.round(Number(seconds) || 0));
    var hours = Math.floor(total / 3600);
    var minutes = Math.round((total % 3600) / 60);
    if (minutes === 60) {
        hours += 1;
        minutes = 0;
    }
    if (hours > 0)
        return hours + " h" + (minutes > 0 ? " " + minutes + " min" : "");
    return minutes + " min";
}

/** "6.9 h" from the daemon's one-decimal figure, else from the seconds. */
function hoursText(stats) {
    var totals = stats && stats.totals ? stats.totals : stats;
    if (totals && typeof totals.hoursWorked === "number" && isFinite(totals.hoursWorked))
        return (Math.round(totals.hoursWorked * 10) / 10).toFixed(1) + " h";
    return workedText(totals ? totals.workedSeconds : 0);
}

/** Every decision outcome added up (a decision is a click on a card). */
function approvalCount(approvals) {
    var a = approvals || {};
    var sum = 0;
    ["allow", "deny", "rule", "terminal", "expired", "gone"].forEach(function (key) {
        var n = Number(a[key]);
        if (isFinite(n))
            sum += n;
    });
    return sum;
}

/** The five large numbers, in the order a reader wants them. */
function totalRows(stats) {
    var totals = stats && stats.totals ? stats.totals : {};
    return [
        { key: "sessions", label: "Sessions", value: String(Number(totals.sessions) || 0) },
        { key: "worked", label: "With agents", value: hoursText(stats) },
        { key: "decisions", label: "Decisions", value: String(approvalCount(totals.approvals)) },
        { key: "questions", label: "Answers", value: String(Number(totals.questions) || 0) },
        { key: "errors", label: "Errors", value: String(Number(totals.errors) || 0) }
    ];
}

/** "Today", "This week", … for the segmented choice. */
function rangeLabel(range) {
    switch (String(range || "")) {
    case "today": return "Today";
    case "week": return "This week";
    case "month": return "This month";
    case "all": return "All time";
    default: return "This week";
    }
}

/**
 * One breakdown list (byHarness, byMachine, byProject) as rows:
 * [{ key, name, sessions, errors, worked, shareOfMax }]. The name is the
 * machine's label where the daemon sends one, else the id.
 */
function breakdown(stats, key) {
    var rows = (stats && Array.isArray(stats[key]) ? stats[key] : []).map(function (row) {
        var name = String(row && (row.label || row.harness || row.machine || row.project) || "");
        return {
            key: String(row && (row.harness || row.machine || row.project) || ""),
            name: name,
            sessions: Number(row && row.sessions) || 0,
            errors: Number(row && row.errors) || 0,
            worked: workedText(row && row.workedSeconds)
        };
    });
    var max = maxValue(rows, "sessions");
    rows.forEach(function (row) { row.shareOfMax = share(row.sessions, max); });
    return rows;
}

/** Whether a range holds anything at all. */
function hasActivity(stats) {
    if (!stats || !stats.totals)
        return false;
    var t = stats.totals;
    return (Number(t.sessions) || 0) + (Number(t.errors) || 0)
        + approvalCount(t.approvals) + (Number(t.questions) || 0) > 0;
}

// ── The per-day chart ────────────────────────────────────────────────────────

/** One row per day the daemon sent, in its order: {date, sessions, errors, total}. */
function dayBars(byDay) {
    return (byDay || []).map(function (day) {
        var sessions = Number(day && day.sessions) || 0;
        var errors = Number(day && day.errors) || 0;
        return { date: String(day && day.date || ""), sessions: sessions,
                 errors: errors, total: sessions + errors };
    }).filter(function (row) { return row.date !== ""; });
}

function maxValue(rows, key) {
    var max = 0;
    (rows || []).forEach(function (row) {
        var value = Number(row && row[key]) || 0;
        if (value > max) max = value;
    });
    return max;
}

/** A value's share of the maximum, 0..1; 0 when there is no maximum. */
function share(value, max) {
    var top = Number(max) || 0;
    if (top <= 0) return 0;
    return Math.max(0, Math.min(1, (Number(value) || 0) / top));
}

/** A bar's height in pixels: a visible line for zero, never above `height`. */
function barHeight(value, max, height) {
    var room = Math.max(0, Number(height) || 0);
    if (room <= 0) return 0;
    return Math.max(1, Math.min(room, Math.round(share(value, max) * room)));
}

/** "4 Dec" from the daemon's local date ("2026-12-04"). */
function dayLabel(date) {
    var m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(date || ""));
    if (!m) return String(date || "");
    var month = MONTHS[Number(m[2]) - 1] || m[2];
    return Number(m[3]) + " " + month;
}

// ── The week ─────────────────────────────────────────────────────────────────

function dateParts(date) {
    var m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(date || ""));
    return m ? { year: Number(m[1]), month: Number(m[2]), day: Number(m[3]) } : null;
}

/**
 * "23–29 Nov 2026", "30 Nov – 6 Dec 2026", "28 Dec 2026 – 3 Jan 2027": the
 * week's own local dates, from weekStart/weekEnd.
 */
function weekRange(week) {
    var start = dateParts(week && week.weekStart);
    var end = dateParts(week && week.weekEnd);
    if (start === null || end === null)
        return "";
    var a = start.day + " " + MONTHS[start.month - 1];
    var b = end.day + " " + MONTHS[end.month - 1];
    if (start.year !== end.year)
        return a + " " + start.year + " – " + b + " " + end.year;
    if (start.month !== end.month)
        return a + " – " + b + " " + end.year;
    return start.day + "–" + b + " " + end.year;
}

/** The daemon's plain fact sentences, empty ones dropped. */
function factLines(week) {
    return (week && Array.isArray(week.facts) ? week.facts : [])
        .map(function (line) { return String(line === undefined || line === null ? "" : line).trim(); })
        .filter(function (line) { return line !== ""; });
}

// ── Failures ─────────────────────────────────────────────────────────────────

/** What a failed Stats/Week call means, in words; the daemon's sentence wins. */
function failureText(name, message) {
    var said = String(message === undefined || message === null ? "" : message).trim();
    switch (String(name || "")) {
    case "org.coucou.Error.Invalid":
        return said !== "" ? said : "That range is not one the daemon knows.";
    case "org.coucou.Error.Unavailable":
        return said !== "" ? said : "The recap is not available right now.";
    default:
        return said !== "" ? said
            : "The recap could not be read (" + (String(name || "") || "no error name") + ").";
    }
}
