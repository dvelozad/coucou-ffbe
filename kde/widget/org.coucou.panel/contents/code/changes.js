// The change list's pure half: a status letter and its tone, the rows a
// ListView draws (a file, then its hunks' headers and lines), and the small
// labels around them. Everything here is pure; DiffView.qml only lays the rows
// out and talks to the daemon.
.pragma library

var STATUS_LETTER = { modified: "M", added: "A", deleted: "D", renamed: "R", untracked: "?" };
var STATUS_TONE = { modified: "warn", added: "ok", deleted: "bad", renamed: "link", untracked: "ok" };

/** One of the contract's five statuses; an unknown string reads as modified. */
function status(value) {
    var key = String(value === undefined || value === null ? "" : value).toLowerCase();
    return STATUS_LETTER[key] !== undefined ? key : "modified";
}

function statusLetter(value) {
    return STATUS_LETTER[status(value)];
}

function statusTone(value) {
    return STATUS_TONE[status(value)];
}

function files(diff) {
    return diff !== null && diff !== undefined && Array.isArray(diff.files) ? diff.files : [];
}

/** A repository was found: the daemon answered a root path. */
function isRepo(diff) {
    return diff !== null && diff !== undefined && typeof diff.root === "string" && diff.root !== "";
}

/** The daemon stopped at 400 KB (or at the untracked budget). */
function truncated(diff) {
    return diff !== null && diff !== undefined && diff.truncated === true;
}

function branch(diff) {
    return diff !== null && diff !== undefined && diff.branch ? String(diff.branch) : "";
}

function root(diff) {
    return isRepo(diff) ? String(diff.root) : "";
}

function fileCount(diff) {
    return files(diff).length;
}

function number(value) {
    var n = Number(value);
    return isFinite(n) && n > 0 ? Math.floor(n) : 0;
}

/** { files, added, removed } over every file, ready for a summary line. */
function summary(diff) {
    var added = 0;
    var removed = 0;
    files(diff).forEach(function (file) {
        added += number(file.added);
        removed += number(file.removed);
    });
    return { files: files(diff).length, added: added, removed: removed };
}

function addedText(file) {
    return "+" + number(file.added);
}

function removedText(file) {
    return "−" + number(file.removed);
}

/** Which files are folded open, keyed by path. */
function isOpen(open, path) {
    return open !== null && open !== undefined && open[String(path)] === true;
}

function toggle(open, path) {
    var next = {};
    for (var key in open)
        next[key] = open[key];
    next[String(path)] = !isOpen(open, path);
    return next;
}

/** A diff line's colour role; context lines stay plain. */
function lineTone(sign) {
    return sign === "+" ? "ok" : sign === "-" ? "bad" : "plain";
}

/**
 * The file list as flat rows, so one virtualized ListView draws it: a `file`
 * row, and when the file is open a `hunk` row per hunk and a `line` row per
 * line, plus `note` rows for a binary file, a cut file or a cut diff.
 * `note` rows carry a key; the page turns it into a translated sentence.
 */
function rows(diff, open) {
    var out = [];
    if (!isRepo(diff)) {
        // `root: null` is the daemon's "not a repository"; a half-arrived object
        // (no root yet) draws nothing at all.
        if (diff !== null && diff !== undefined && diff.root === null)
            out.push({ kind: "note", key: "notARepo", text: "notARepo" });
        return out;
    }
    var list = files(diff);
    if (list.length === 0) {
        out.push({ kind: "note", key: "noChanges", text: "noChanges" });
        return out;
    }
    list.forEach(function (file) {
        var path = String(file.path === undefined || file.path === null ? "" : file.path);
        var expanded = isOpen(open, path);
        out.push({
            kind: "file",
            key: "f:" + path,
            path: path,
            status: status(file.status),
            letter: statusLetter(file.status),
            tone: statusTone(file.status),
            added: number(file.added),
            removed: number(file.removed),
            binary: file.binary === true,
            open: expanded,
            truncated: file.truncated === true
        });
        if (!expanded)
            return;
        if (file.binary === true) {
            out.push({ kind: "note", key: "f:" + path + ":binary", text: "binary" });
            return;
        }
        var hunks = Array.isArray(file.hunks) ? file.hunks : [];
        if (hunks.length === 0) {
            out.push({ kind: "note", key: "f:" + path + ":empty", text: "noLines" });
        } else {
            hunks.forEach(function (hunk, hunkIndex) {
                out.push({
                    kind: "hunk",
                    key: "f:" + path + ":h" + hunkIndex,
                    header: String(hunk.header === undefined || hunk.header === null ? "" : hunk.header)
                });
                var lines = Array.isArray(hunk.lines) ? hunk.lines : [];
                lines.forEach(function (line, lineIndex) {
                    var sign = String(line.sign === undefined || line.sign === null ? " " : line.sign);
                    out.push({
                        kind: "line",
                        key: "f:" + path + ":h" + hunkIndex + ":" + lineIndex,
                        sign: sign,
                        text: String(line.text === undefined || line.text === null ? "" : line.text),
                        tone: lineTone(sign)
                    });
                });
            });
        }
        if (file.truncated === true)
            out.push({ kind: "note", key: "f:" + path + ":cut", text: "fileCut" });
    });
    if (truncated(diff))
        out.push({ kind: "note", key: "cut", text: "diffCut" });
    return out;
}
