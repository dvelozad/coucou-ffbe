// The harness page's words and its reading of a HookPlan: what an install
// state is called and how loudly it is said, which buttons a state offers, and
// a unified diff cut into one row per line. Pure functions; the page and
// HooksBus only lay them out.
.pragma library

var STATES = ["installed", "missing", "outdated", "unsupported"];

/** The state in words: installed | missing | outdated | unsupported. */
function stateLabel(state) {
    switch (String(state || "")) {
    case "installed": return "Installed";
    case "missing": return "Not installed";
    case "outdated": return "Out of date";
    case "unsupported": return "Cannot be managed";
    default: return "Unknown";
    }
}

/**
 * How loud a state is: ok | quiet | warning | error | unknown. The page maps
 * these to Kirigami theme colours; nothing here decides a colour.
 */
function stateTone(state) {
    switch (String(state || "")) {
    case "installed": return "ok";
    case "missing": return "quiet";
    case "outdated": return "warning";
    case "unsupported": return "error";
    default: return "unknown";
    }
}

/**
 * Which of the three buttons a state offers. "Remove" stays with a state whose
 * hooks are there and current: an outdated install is brought up to date by
 * "Reinstall" first, and an unsupported file is never touched.
 */
function actions(state) {
    switch (String(state || "")) {
    case "missing":
        return { install: true, reinstall: false, remove: false };
    case "installed":
        return { install: false, reinstall: true, remove: true };
    case "outdated":
        return { install: false, reinstall: true, remove: false };
    default:
        return { install: false, reinstall: false, remove: false };
    }
}

/** What cards a harness's approval hook can show: full | shell-only | status-only. */
function approvalsLabel(approvals) {
    switch (String(approvals || "")) {
    case "full": return "Allow and deny";
    case "shell-only": return "Shell commands only";
    case "status-only": return "Status only, no cards";
    default: return "Unknown";
    }
}

/** Whether the harness's own command is here. */
function commandLabel(installed) {
    return installed === true ? "Command found" : "Command not found";
}

/** Other tools in the same hook slots, as one line; empty when there are none. */
function otherText(list) {
    if (!Array.isArray(list))
        return "";
    var names = [];
    list.forEach(function (name) {
        var text = String(name === undefined || name === null ? "" : name).trim();
        if (text !== "" && names.indexOf(text) < 0)
            names.push(text);
    });
    return names.join(", ");
}

/** What a D-Bus failure means, in words. The daemon's own sentence wins. */
function errorText(name, message) {
    var said = String(message === undefined || message === null ? "" : message).trim();
    switch (String(name || "")) {
    case "org.coucou.Error.Stale":
        return "The file changed since this preview was made. The preview has been reloaded; read the new diff before writing.";
    case "org.coucou.Error.NotFound":
        return said !== "" ? said : "That harness is not in the registry any more.";
    case "org.coucou.Error.Refused":
        return said !== "" ? said : "Coucou refused the write from this window.";
    case "org.coucou.Error.Unavailable":
        return said !== "" ? said : "Coucou cannot do that right now.";
    case "org.coucou.Error.Invalid":
        return said !== "" ? said : "Coucou cannot use this harness's config file.";
    default:
        return said !== "" ? said
            : "Coucou did not answer (" + (String(name || "") || "no error name") + ").";
    }
}

// ── Diffs ─────────────────────────────────────────────────────────────────────

/**
 * A unified diff as rows: [{ sign, text }], one row per line.
 *
 * sign is "+" (added), "-" (removed), " " (context), "@" (a hunk header) or ""
 * (a file header or a sentence such as "No change."). Two diff styles are read:
 * the daemon's own (rows prefixed "+ ", "- ", "  ", and "  …" for a gap) and a
 * standard unified diff ("+++"/"---" headers, "@@", and one-character markers).
 *
 * The marker is not repeated in `text`, so a row is drawn as sign + " " + text.
 */
function splitDiff(text) {
    var source = String(text === undefined || text === null ? "" : text);
    var lines = source.split("\n");
    var rows = [];
    for (var i = 0; i < lines.length; ++i) {
        var line = lines[i];
        // A trailing newline is not a row of its own.
        if (i === lines.length - 1 && line === "")
            continue;
        if (isHeader(lines, i)) {
            rows.push({ sign: "", text: line });
        } else if (line.indexOf("@@") === 0) {
            rows.push({ sign: "@", text: line });
        } else if (line.indexOf("+") === 0) {
            rows.push({ sign: "+", text: afterMarker(line, "+") });
        } else if (line.indexOf("-") === 0) {
            rows.push({ sign: "-", text: afterMarker(line, "-") });
        } else if (line.indexOf("  ") === 0) {
            rows.push({ sign: " ", text: line.slice(2) });
        } else if (line.indexOf(" ") === 0) {
            rows.push({ sign: " ", text: line.slice(1) });
        } else {
            rows.push({ sign: "", text: line });
        }
    }
    return rows;
}

/** "--- a/x" followed by "+++ b/x": the two header lines of a standard diff. */
function isHeader(lines, index) {
    var line = lines[index];
    if (line.indexOf("+++") === 0)
        return index > 0 && lines[index - 1].indexOf("---") === 0;
    return line.indexOf("---") === 0
        && index + 1 < lines.length && lines[index + 1].indexOf("+++") === 0;
}

/** The rest of a marked line, with the one separating space the daemon writes. */
function afterMarker(line, marker) {
    var rest = line.slice(marker.length);
    return rest.indexOf(" ") === 0 ? rest.slice(1) : rest;
}

// ── The diff as rich text ─────────────────────────────────────────────────────

/** HTML for text that came from a file: never interpreted as markup. */
function escapeHtml(text) {
    return String(text === undefined || text === null ? "" : text)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/**
 * Rows from splitDiff() as the rich text of one read-only box, one line per
 * row. `colors` is { add, remove, hunk, context, header }, each a colour the
 * page took from the theme. Spaces become non-breaking so the file's own
 * indentation survives rich text.
 */
function diffHtml(rows, colors) {
    var palette = colors || {};
    var spans = [];
    (rows || []).forEach(function (row) {
        var sign = String(row.sign === undefined || row.sign === null ? "" : row.sign);
        var key = sign === "+" ? "add"
                : sign === "-" ? "remove"
                : sign === "@" ? "hunk"
                : sign === " " ? "context" : "header";
        var colour = String(palette[key] || palette.context || "");
        var text = escapeHtml(row.text).replace(/\t/g, "    ").replace(/ /g, "&nbsp;");
        // A hunk header already begins with "@@"; only a change or a context
        // line needs its own marker in front.
        var marker = sign === "+" || sign === "-" || sign === " "
            ? escapeHtml(sign) + "&nbsp;" : "";
        spans.push("<span style=\"color:" + colour + "\">" + marker + text + "</span>");
    });
    return spans.join("<br/>");
}
