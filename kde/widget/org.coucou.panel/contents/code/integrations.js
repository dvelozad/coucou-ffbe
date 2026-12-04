// The Integrations page's shape for the widget: GitHub's review requests and
// open pull requests, the phone's devices, and the few labels the daemon's
// untrusted strings do not give (an age, a check-state colour, a battery).
// Everything here is pure; IntegrationsPage.qml only lays the rows out
// (kde/widget/tests/integrations.test.mjs).
//
// A section the daemon has not read yet is null; one it could not read is
// present with available:false and a why. Those are different on the page, so
// nothing here ever turns "not read" into an empty list.
.pragma library

var DEFAULT_CAP = 8;

// ── Reading the snapshot ─────────────────────────────────────────────────────

/** A section object, or null when the daemon has not read it yet. */
function section(snapshot, name) {
    var value = snapshot ? snapshot[name] : null;
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
}

function available(section) {
    return section !== null && section.available === true;
}

/** The daemon's own sentence for why a section is not available. */
function why(section) {
    return text(section && section.why);
}

/** A list from a section: [] when the list is absent, null stays null. */
function listOf(section, name) {
    if (section === null)
        return null;
    var list = section[name];
    return Array.isArray(list) ? list : null;
}

function text(value) {
    return String(value === undefined || value === null ? "" : value).trim();
}

function numberOrNull(value) {
    return typeof value === "number" && isFinite(value) ? value : null;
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

/** "owner/repo#123", or "#123" when GitHub gave no repository. */
function refOf(repo, number) {
    var name = text(repo);
    var n = numberOrNull(number);
    var tail = n === null ? "" : "#" + String(n);
    if (name === "") return tail;
    return tail === "" ? name : name + tail;
}

/** A row opens only when the daemon kept a GitHub URL for it. */
function clickable(url) {
    return text(url).indexOf("https://github.com/") === 0;
}

/**
 * Whether a D-Bus error means "this daemon does not have that interface".
 * CONTRACT.md names org.freedesktop.DBus.Error.UnknownInterface; GDBus (and
 * therefore the mock) also answers UnknownMethod whose message says "No such
 * interface" when the object exists without it. Both mean: hide that part.
 */
function interfaceMissing(errorName, message) {
    var name = text(errorName);
    if (name.indexOf("UnknownInterface") >= 0)
        return true;
    return name.indexOf("UnknownMethod") >= 0
        && text(message).indexOf("No such interface") >= 0;
}

// ── GitHub ───────────────────────────────────────────────────────────────────

/** A count for a section's header, or -1 when the list was not read. */
function rowCount(rows) {
    return rows === null ? -1 : rows.items.length + rows.more;
}

/**
 * The pull requests waiting for review, in the daemon's order (newest first):
 * { items: [{repo, ref, title, author, url, when, clickable}], more, count },
 * or null when that list was not read.
 */
function reviewRows(snapshot, nowMs, limit) {
    var github = section(snapshot, "github");
    var rows = listOf(github, "reviewRequests");
    if (rows === null)
        return null;
    var out = rows.map(function (row) {
        var repo = text(row && row.repo);
        var url = text(row && row.url);
        return {
            repo: repo,
            ref: refOf(repo, row && row.number),
            title: text(row && row.title),
            author: text(row && row.author),
            url: url,
            when: ageText(row && row.updatedAt, nowMs),
            clickable: clickable(url)
        };
    });
    var shown = take(out, limit);
    return { items: shown, more: Math.max(0, out.length - shown.length), count: out.length };
}

/**
 * The user's own open pull requests: { items: [{repo, ref, title, checks,
 * tone, review, url, when, clickable}], more, count }, or null when that list
 * was not read.
 */
function pullRows(snapshot, nowMs, limit) {
    var github = section(snapshot, "github");
    var rows = listOf(github, "myPullRequests");
    if (rows === null)
        return null;
    var out = rows.map(function (row) {
        var repo = text(row && row.repo);
        var url = text(row && row.url);
        var checks = text(row && row.checks);
        return {
            repo: repo,
            ref: refOf(repo, row && row.number),
            title: text(row && row.title),
            checks: checks,
            tone: checkTone(checks),
            review: reviewKey(row && row.reviewDecision),
            url: url,
            when: ageText(row && row.updatedAt, nowMs),
            clickable: clickable(url)
        };
    });
    var shown = take(out, limit);
    return { items: shown, more: Math.max(0, out.length - shown.length), count: out.length };
}

/** The contract's four check states as the state dot's four tokens. */
function checkTone(checks) {
    var state = text(checks).toLowerCase();
    if (state === "passing") return "positive";
    if (state === "failing") return "negative";
    if (state === "pending") return "neutral";
    return "disabled";
}

/** A review decision as a short key the page translates; "" when GitHub says none. */
function reviewKey(decision) {
    var state = text(decision).toLowerCase();
    if (state === "approved") return "approved";
    if (state === "changes_requested") return "changes";
    if (state === "review_required") return "required";
    return "";
}

/** Unread notifications as the daemon read them, or null when it could not. */
function notifications(snapshot) {
    var github = section(snapshot, "github");
    return github === null ? null : numberOrNull(github.notifications);
}

/** Who is logged in, "" when unknown. */
function login(snapshot) {
    var github = section(snapshot, "github");
    return text(github && github.login);
}

// ── The phone ────────────────────────────────────────────────────────────────

/**
 * The devices KDE Connect knows: { items: [{id, name, reachable, paired,
 * battery, batteryText, state, canPing}], more, count }, or null when the
 * device list was not read.
 */
function deviceRows(snapshot, limit) {
    var phone = section(snapshot, "phone");
    var rows = listOf(phone, "devices");
    if (rows === null)
        return null;
    var out = rows.map(function (device) {
        var battery = numberOrNull(device && device.battery);
        return {
            id: text(device && device.id),
            name: text(device && device.name),
            reachable: device && device.reachable === true,
            paired: device && device.paired === true,
            battery: battery,
            batteryText: batteryText(battery),
            state: deviceState(device),
            canPing: device && device.paired === true && text(device && device.id) !== ""
        };
    });
    var shown = take(out, limit);
    return { items: shown, more: Math.max(0, out.length - shown.length), count: out.length };
}

/** "80 %", or "" when the phone has not reported a battery. */
function batteryText(battery) {
    var charge = numberOrNull(battery);
    if (charge === null || charge < 0 || charge > 100)
        return "";
    return String(Math.round(charge)) + " %";
}

/**
 * "connected" when paired and reachable, "away" when paired only, "unpaired"
 * when it says so, "unknown" when KDE Connect did not answer: a page must not
 * say "offline" about a phone we know nothing about.
 */
function deviceState(device) {
    var paired = device ? device.paired : null;
    var reachable = device ? device.reachable : null;
    if (paired === true && reachable === true) return "connected";
    if (paired === true && reachable === false) return "away";
    if (paired === false) return "unpaired";
    return "unknown";
}
