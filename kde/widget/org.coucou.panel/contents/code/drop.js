.pragma library
// The drop sheet's pure half: where a dropped file can go, how a refused
// transfer becomes a message with the right confirmation, and the small
// formatting the storage card needs. Tested by kde/widget/tests/drop.test.mjs.

// ── Paths and chips ──────────────────────────────────────────────────────────

function basename(path) {
    var text = String(path === undefined || path === null ? "" : path).replace(/\/+$/, "");
    var at = text.lastIndexOf("/");
    return at >= 0 ? text.slice(at + 1) : text;
}

/** A file:// URL from a real drag, as a path the daemon accepts. */
function pathFromUrl(url) {
    var text = String(url === undefined || url === null ? "" : url);
    if (text.indexOf("file://") !== 0)
        return text;
    text = text.slice("file://".length);
    try {
        text = decodeURIComponent(text);
    } catch (e) {
        // Keep the raw path rather than losing the drop to a bad escape.
    }
    return text;
}

/** [url] from DropArea.urls as a clean, de-duplicated list of paths. */
function pathsFromUrls(urls) {
    var out = [];
    var list = urls || [];
    for (var i = 0; i < list.length; i++) {
        var path = pathFromUrl(list[i]);
        if (path !== "" && out.indexOf(path) < 0)
            out.push(path);
    }
    return out;
}

/** The chips above the chat field and in the drop sheet. */
function fileChips(paths) {
    return (paths || []).filter(function (p) { return String(p || "") !== ""; })
        .map(function (p) { return { path: String(p), name: basename(p) }; });
}

// ── Transfers ────────────────────────────────────────────────────────────────

/** TransferOptions JSON; every flag starts false unless the caller says so. */
function transferOptions(flags) {
    var f = flags || {};
    return JSON.stringify({
        confirmLarge: f.confirmLarge === true,
        confirmRaw: f.confirmRaw === true,
        overwrite: f.overwrite === true
    });
}

/** The same options with one confirmation turned on (the "Send anyway" click). */
function optionsWithFlag(optionsJson, flag) {
    var options = { confirmLarge: false, confirmRaw: false, overwrite: false };
    try {
        var parsed = JSON.parse(String(optionsJson || "{}"));
        if (parsed && typeof parsed === "object") {
            options.confirmLarge = parsed.confirmLarge === true;
            options.confirmRaw = parsed.confirmRaw === true;
            options.overwrite = parsed.overwrite === true;
        }
    } catch (e) {
        // A malformed options string is not the user's problem; defaults are safe.
    }
    if (flag === "confirmLarge" || flag === "confirmRaw" || flag === "overwrite")
        options[flag] = true;
    return JSON.stringify(options);
}

/**
 * A refused transfer, as the user must see it: the daemon's own sentence, plus
 * the one confirmation that would let it through. A case-only clash is not
 * confirmable (Dropbox would make a conflict copy), so it carries no flag.
 */
function refusal(errorName, message) {
    var name = String(errorName === undefined || errorName === null ? "" : errorName);
    var text = String(message === undefined || message === null ? "" : message);
    if (name !== "org.coucou.Error.Refused")
        return null;
    if (/confirmLarge/i.test(text))
        return { flag: "confirmLarge", message: text };
    if (/confirmRaw/i.test(text))
        return { flag: "confirmRaw", message: text };
    return { flag: "", message: text };
}

/** "1 of 3 · 45 %" from a JobProgress payload; no progress yet reads 0 %. */
function progressPercent(progress) {
    var p = progress || {};
    var total = Number(p.totalBytes);
    var done = Number(p.bytes);
    if (!isFinite(total) || total <= 0 || !isFinite(done))
        return 0;
    return Math.max(0, Math.min(100, Math.round(done * 100 / total)));
}

/** "gdrive:Shared/results" from a provider and a relative path. */
function uploadTarget(provider, relative) {
    var remote = String((provider && provider.remote) || "");
    if (remote === "")
        return "";
    if (remote.charAt(remote.length - 1) !== ":")
        remote += ":";
    var path = String(relative === undefined || relative === null ? "" : relative).replace(/^\/+/, "");
    return path === "" ? remote : remote + path;
}

/** Only a file that is already in Dropbox can get a share link without a copy. */
function looksShared(path) {
    var text = String(path === undefined || path === null ? "" : path);
    return /(^|\/)Dropbox\//i.test(text) || text.indexOf("dropbox:") === 0;
}

// ── The sheet's choices ──────────────────────────────────────────────────────

/**
 * Which destinations make sense right now. A destination the daemon cannot
 * serve is absent, not greyed: the sheet never offers a broken button.
 */
function destinations(context) {
    var c = context || {};
    var out = [];
    out.push({ id: "session", enabled: Number(c.sessions || 0) > 0 });
    if (c.chat === true)
        out.push({ id: "chat", enabled: true });
    if (c.storage === true) {
        out.push({ id: "project", enabled: Number(c.projects || 0) > 0 });
        out.push({ id: "drive", enabled: Number(c.providers || 0) > 0 });
    }
    return out;
}

/** A session picker's rows, state first like the Home tree. */
function sessionChoices(sessions) {
    var list = (sessions || []).filter(function (s) { return s && String(s.id || "") !== ""; });
    list = list.slice().sort(function (a, b) {
        var ra = stateRank(a.state), rb = stateRank(b.state);
        if (ra !== rb)
            return ra - rb;
        return String(a.title || "").localeCompare(String(b.title || ""));
    });
    return list.map(function (s) {
        var harness = String(s.harnessLabel || s.harness || "");
        var title = String(s.title || s.id);
        return { id: String(s.id), label: harness === "" ? title : title + " — " + harness };
    });
}

function stateRank(state) {
    if (state === "blocked") return 0;
    if (state === "error") return 1;
    if (state === "working") return 2;
    if (state === "done") return 3;
    return 4;
}

// ── Storage card ─────────────────────────────────────────────────────────────

/** The dot for a provider's state, in Kirigami theme colour names. */
function providerToken(state) {
    var s = String(state === undefined || state === null ? "" : state);
    if (s === "error" || s === "stopped" || s === "missing")
        return "negative";
    if (s === "syncing")
        return "neutral";
    if (s === "uptodate" || s === "mounted" || s === "paused")
        return "positive";
    if (s === "unmounted")
        return "disabled";
    return "neutral";
}

/** What the card says after the provider's name. */
function providerNote(provider) {
    var p = provider || {};
    var state = String(p.state || "");
    if (state === "unmounted")
        return "not mounted";
    if (state === "missing")
        return "not found";
    return String(p.detail || state);
}

/** The one-line size of a recent file; the card never stats it again. */
function sizeText(bytes) {
    var n = Number(bytes);
    if (!isFinite(n) || n <= 0)
        return "";
    if (n >= 1024 * 1024 * 1024)
        return (n / (1024 * 1024 * 1024)).toFixed(1) + " GB";
    if (n >= 1024 * 1024)
        return (n / (1024 * 1024)).toFixed(1) + " MB";
    if (n >= 1024)
        return Math.round(n / 1024) + " KB";
    return Math.round(n) + " B";
}

/**
 * The project a workspace belongs to: herdr workspace labels, then the
 * project's folders (the last path component), case-insensitively.
 */
function projectForWorkspace(projects, label) {
    var wanted = String(label === undefined || label === null ? "" : label).toLowerCase();
    if (wanted === "")
        return null;
    var list = projects || [];
    for (var i = 0; i < list.length; i++) {
        var labels = (list[i] && list[i].workspaceLabels) || [];
        for (var j = 0; j < labels.length; j++)
            if (String(labels[j]).toLowerCase() === wanted)
                return list[i];
    }
    for (var k = 0; k < list.length; k++) {
        var folders = (list[k] && list[k].folders) || [];
        for (var f = 0; f < folders.length; f++)
            if (basename(String(folders[f])).toLowerCase() === wanted)
                return list[k];
    }
    return null;
}

function projectById(projects, id) {
    var wanted = String(id === undefined || id === null ? "" : id);
    var list = projects || [];
    for (var i = 0; i < list.length; i++)
        if (list[i] && String(list[i].id) === wanted)
            return list[i];
    return null;
}

/** The first few files of a project, newest first, as the card shows them. */
function recentFiles(items, limit) {
    var max = Number(limit) > 0 ? Number(limit) : 3;
    return (items || []).filter(function (item) {
        return item && String(item.path || "") !== "";
    }).slice(0, max);
}

/** A theme icon for a file, by what it is. */
function iconFor(name) {
    var ext = (/\.([A-Za-z0-9]+)$/.exec(String(name || "")) || ["", ""])[1].toLowerCase();
    if (/^(png|jpe?g|gif|svg|webp|bmp|tiff?)$/.test(ext)) return "image-x-generic";
    if (ext === "pdf") return "application-pdf";
    if (/^(py|js|ts|rs|c|cc|cpp|h|hpp|f90|f|sh|qml|json|toml|ya?ml|lmp|in)$/.test(ext)) return "text-x-script";
    if (/^(zip|tar|gz|bz2|xz|7z)$/.test(ext)) return "application-x-archive";
    if (/^(csv|dat|xvg|xlsx?|h5|nc)$/.test(ext)) return "x-office-spreadsheet";
    if (/^(tex|md|txt|log|docx?)$/.test(ext)) return "text-x-generic";
    return "mail-attachment";
}
