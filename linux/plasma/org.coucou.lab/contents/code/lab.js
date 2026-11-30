.pragma library
// The widget's pure half: everything that can be wrong without being visible.
// Tested by windows/tests/plasmoid.test.mjs.

/** One shell word, whatever is in it. Plasma's executable engine runs a shell. */
function quote(word) {
    return "'" + String(word).replace(/'/g, "'\\''") + "'";
}

/**
 * A herdr call. plasmashell's PATH has no ~/.local/bin, where herdr installs
 * itself, so it is added. Every argument is quoted.
 */
function herdrCommand(args) {
    return 'PATH="$HOME/.local/bin:$PATH" herdr ' + args.map(quote).join(" ");
}

function validPane(id) {
    return /^[A-Za-z0-9_-]+:[A-Za-z0-9_-]+$/.test(String(id));
}

/** The keys a blocked agent can be answered with, one per click. */
// The arrows are needed: a real prompt may highlight "No" by default (Claude's
// folder-trust one does), so Enter alone cannot answer it.
var ANSWER_KEYS = ["up", "down", "enter", "esc", "y", "n"];

/** The command for an explicit click, or "" when the input is not acceptable. */
function actionCommand(kind, pane, value) {
    if (!validPane(pane)) return "";
    if (kind === "focus") return herdrCommand(["agent", "focus", pane]);
    if (kind === "screen") return herdrCommand(["pane", "read", pane, "--source", "recent-unwrapped", "--lines", "40"]);
    if (kind === "key") return ANSWER_KEYS.indexOf(value) < 0 ? "" : herdrCommand(["pane", "send-keys", pane, value]);
    if (kind === "reply") {
        // One line, capped, as the island's reply box; control characters out.
        var text = String(value || "").replace(/[\u0000-\u001f\u007f]+/g, " ").trim().slice(0, 2000);
        return text === "" ? "" : herdrCommand(["pane", "run", pane, text]);
    }
    return "";
}

/** The last non-blank lines of a pane's screen. */
function screenTail(text, count) {
    var lines = String(text || "").replace(/\s+$/, "").split("\n");
    var kept = [];
    for (var i = 0; i < lines.length; i++)
        if (lines[i].trim() !== "") kept.push(lines[i]);
    return kept.slice(-count).join("\n");
}

/** herdr prints {result:{…}}; a plain object is accepted too. */
function listOf(payload, key) {
    try {
        var d = JSON.parse(payload);
        var body = d.result !== undefined ? d.result : d;
        return body[key] !== undefined ? body[key] : [];
    } catch (e) {
        return [];
    }
}

/** Same slug as the app's project register (src-tauri/src/lab.rs). */
function idFor(label) {
    var out = String(label).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
    return out || "project";
}

function projectNote(registryText, label) {
    try {
        var list = JSON.parse(registryText).projects || [];
        for (var i = 0; i < list.length; i++)
            if (list[i].id === idFor(label) || list[i].label === label) return String(list[i].note || "");
    } catch (e) {}
    return "";
}

function findMember(api, id) {
    var members = (api && api.members) || [];
    for (var i = 0; i < members.length; i++) if (members[i].id === id) return members[i];
    return null;
}

/** Coucou's Moogles (same directories as windows/src/mochi/sprite.ts). */
var MOOGLES = [{ id: "u206003007", name: "Mog" }, { id: "u100008806", name: "Moogle" }];

/**
 * The sheet directory of the companion: a Moogle (Mog unless another is picked),
 * a party member you picked while it is still in the party, or "leader": the
 * one Mission Control marks active, else the first.
 */
function leaderDir(api, picked) {
    if (!picked) return MOOGLES[0].id;
    if (MOOGLES.some(function (m) { return m.id === picked; })) return picked;
    if (!api || !api.party || !api.party.length) return "";
    var leader = api.party.indexOf(picked) >= 0 ? picked
               : findMember(api, api.active) ? api.active : api.party[0];
    var member = findMember(api, leader);
    return String((member && member.character) || leader);
}

/** The party, as choices for the companion. */
function partyChoices(api) {
    return ((api && api.party) || []).map(function (id) {
        var m = findMember(api, id);
        return { id: id, name: String((m && m.name) || id) };
    });
}

/**
 * Which animation a state loops; falls back to idle. Only poses that stay in
 * place come first: `atk` and `win_before` carry the unit across a battle
 * screen, so in a panel the character would leave its own box.
 */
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

/** The state the character shows for the whole lab: the most urgent one. */
function overallState(agents) {
    var rank = ["blocked", "working", "done"];
    for (var r = 0; r < rank.length; r++)
        for (var i = 0; i < agents.length; i++)
            if (agents[i].agent_status === rank[r]) return rank[r];
    return "idle";
}

function senderOf(from) {
    var s = String(from || "");
    var n = s.indexOf("<");
    var name = (n > 0 ? s.slice(0, n) : s).trim().replace(/^"|"$/g, "");
    return name || s;
}

// ── The companion ────────────────────────────────────────────────────────────

/** What changed between two polls that the companion should react to. */
function agentEvents(before, after) {
    var was = {};
    for (var i = 0; i < before.length; i++) was[before[i].pane_id] = before[i].agent_status;
    var out = { finished: 0, blocked: 0, started: 0 };
    for (var j = 0; j < after.length; j++) {
        var old = was[after[j].pane_id], now = after[j].agent_status;
        if (old === undefined || old === now) continue;
        if (now === "blocked") out.blocked++;
        else if (old === "working" && (now === "done" || now === "idle")) out.finished++;
        else if (now === "working") out.started++;
    }
    return out;
}

/** Slaps still counting (the last 1.7 s, as the original). The third makes it dizzy. */
function slap(times, nowMs) {
    var kept = times.filter(function (t) { return nowMs - t < 1700; });
    kept.push(nowMs);
    return kept.length >= 3 ? { times: [], dizzy: true } : { times: kept, dizzy: false };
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
 * Where a frame goes in a box, at the idle frame's scale, so the character never
 * changes size: the idle frame sits centred on the floor, and any other frame is
 * placed so its anchor (the feet) lands on the idle frame's.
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

// ── Mail ─────────────────────────────────────────────────────────────────────

/** "ada.lovelace@example.org" → "Ada Lovelace"; a given name is kept. */
function senderLabel(from) {
    var s = senderOf(from);
    var at = s.indexOf("@");
    if (at < 0) return s;
    var local = s.slice(0, at);
    var domain = s.slice(at + 1).split(".");
    // A role address says nothing; the organisation does.
    if (/^(no-?reply|news|newsletter|info|service|notifications?|digest|mail(er)?)([._-]|\d|$)/i.test(local) && domain.length > 1)
        return capital(domain[domain.length - 2]);
    return local.split(/[._-]+/).filter(function (p) { return p !== ""; }).map(capital).join(" ");
}

function capital(word) {
    return word.charAt(0).toUpperCase() + word.slice(1);
}

function domainOf(from) {
    var m = /@([^>\s]+)/.exec(String(from || ""));
    return m ? m[1] : "";
}

/** Newsletters and machine mail, judged by the address alone. */
function isBulk(from) {
    return /(no-?reply|newsletter|news@|@news\.|marketing|digest|promo|daily|mailer|notification|umfrage|offers?@)/i.test(String(from || ""));
}

/** The tone of the first highlight (Mission Control's own list) that matches. */
function highlightTone(from, highlights) {
    var s = String(from || "").toLowerCase();
    for (var i = 0; i < (highlights || []).length; i++) {
        var m = String(highlights[i].match || "").toLowerCase();
        if (m !== "" && s.indexOf(m) >= 0) return String(highlights[i].tone || "blue");
    }
    return "";
}

/**
 * The mailbox as three piles, newest first in each: who matters to you (the
 * highlights), everyone else, and bulk. Empty piles are left out. `filter` is
 * { account: "" for all, unreadOnly: bool }.
 */
function mailSections(items, highlights, filter) {
    var piles = { priority: [], others: [], bulk: [] };
    for (var i = 0; i < items.length; i++) {
        var m = items[i];
        if (m.role === "sent") continue;
        if (filter.account && m.account !== filter.account) continue;
        if (filter.unreadOnly && m.is_read) continue;
        var key = isBulk(m.from) ? "bulk" : highlightTone(m.from, highlights) ? "priority" : "others";
        piles[key].push(m);
    }
    return ["priority", "others", "bulk"].filter(function (k) { return piles[k].length > 0; })
        .map(function (k) {
            return { key: k, items: piles[k], unread: piles[k].filter(function (x) { return !x.is_read; }).length };
        });
}

/** The accounts present, each with how many of its messages are unread. */
function mailAccounts(items) {
    var order = [], unread = {};
    for (var i = 0; i < items.length; i++) {
        var a = String(items[i].account || "");
        if (unread[a] === undefined) { unread[a] = 0; order.push(a); }
        if (!items[i].is_read) unread[a]++;
    }
    return order.sort().map(function (a) { return { id: a, unread: unread[a] }; });
}

function accountLabel(id) {
    var s = String(id).split(/[-_]/)[0];
    return s.length <= 4 ? s.toUpperCase() : capital(s);
}

/** "20:13" today, "Yesterday", else "26 Nov". */
function whenLabel(iso, now) {
    var d = new Date(iso);
    if (isNaN(d.getTime())) return "";
    function two(n) { return (n < 10 ? "0" : "") + n; }
    if (d.toDateString() === now.toDateString()) return two(d.getHours()) + ":" + two(d.getMinutes());
    var y = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    if (d.toDateString() === y.toDateString()) return "Yesterday";
    return d.getDate() + " " + ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.getMonth()];
}

// ── The app's own features ───────────────────────────────────────────────────

/** The Coucou window's pages (windows/src/hub/shell.ts) and island actions. */
var TOOL_GROUPS = [
    { title: "Island", items: [
        { kind: "shortcut", id: "toggleIsland", label: "Open island", icon: "view-visible" },
        { kind: "shortcut", id: "openChat", label: "Chat", icon: "dialog-messages" },
        { kind: "shortcut", id: "goToAlert", label: "Go to alert", icon: "dialog-warning" },
        { kind: "shortcut", id: "jumpToTerminal", label: "Terminal", icon: "utilities-terminal" },
        { kind: "shortcut", id: "wardrobeToggle", label: "Wardrobe", icon: "preferences-desktop-theme" },
        { kind: "shortcut", id: "desktopToggle", label: "To desktop", icon: "user-desktop" },
        { kind: "shortcut", id: "muteToggle", label: "Mute", icon: "audio-volume-muted" } ] },
    { title: "Flow", items: [
        { kind: "page", id: "dictation", label: "Dictation", icon: "audio-input-microphone" },
        { kind: "page", id: "notes", label: "Notetaker", icon: "media-record" },
        { kind: "page", id: "insights", label: "Statistics", icon: "office-chart-bar" },
        { kind: "page", id: "dictionary", label: "Dictionary", icon: "accessories-dictionary" },
        { kind: "page", id: "snippets", label: "Snippets", icon: "insert-text" },
        { kind: "page", id: "styles", label: "Styles", icon: "format-text-color" },
        { kind: "page", id: "flowsettings", label: "Flow settings", icon: "configure" },
        { kind: "page", id: "voice", label: "OK Coucou", icon: "audio-headset" } ] },
    { title: "Lab", items: [
        { kind: "page", id: "lab", label: "Projects", icon: "folder-development" },
        { kind: "page", id: "herdr", label: "herdr", icon: "utilities-terminal" },
        { kind: "page", id: "labMail", label: "Mail", icon: "internet-mail" } ] },
    { title: "Settings", items: [
        { kind: "page", id: "general", label: "General", icon: "settings-configure" },
        { kind: "page", id: "pills", label: "Pills", icon: "view-grid" },
        { kind: "page", id: "agents", label: "Agents", icon: "system-run" },
        { kind: "page", id: "chat", label: "Chat models", icon: "preferences-system" },
        { kind: "page", id: "integrations", label: "Integrations", icon: "preferences-plugin" },
        { kind: "page", id: "phone", label: "Phone", icon: "smartphone" },
        { kind: "page", id: "shortcuts", label: "Shortcuts", icon: "preferences-desktop-keyboard" } ] }
];

/**
 * Asks the app for one of its features. A running Coucou gets it as a second
 * launch and exits at once; if none runs, a page also starts it, under the
 * user's systemd so it outlives a panel restart.
 */
function appCommand(kind, id) {
    if (!/^[A-Za-z]+$/.test(id)) return "";
    var path = 'PATH="$HOME/.local/bin:$PATH"; ';
    if (kind === "shortcut") return path + "pgrep -x coucou >/dev/null && coucou --shortcut " + quote(id);
    if (kind === "page")
        return path + "if pgrep -x coucou >/dev/null; then coucou --open " + quote(id)
            + '; else systemd-run --user --collect --quiet "$(command -v coucou)" --open ' + quote(id) + "; fi";
    return "";
}

// ── Today ────────────────────────────────────────────────────────────────────

/** Mission Control's agenda days, from today on, at most `limit` events. */
function agendaDays(agenda, now, limit) {
    function two(n) { return (n < 10 ? "0" : "") + n; }
    var today = now.getFullYear() + "-" + two(now.getMonth() + 1) + "-" + two(now.getDate());
    var out = [], left = limit;
    for (var i = 0; i < (agenda || []).length && left > 0; i++) {
        var day = agenda[i];
        if (String(day.key) < today) continue;
        var events = (day.events || []).slice(0, left);
        if (!events.length) continue;
        left -= events.length;
        out.push({ label: day.key === today ? "Today" : String(day.label), events: events });
    }
    return out;
}

/** Overdue first, then the nearest. */
function sortDeadlines(list) {
    return (list || []).slice().sort(function (a, b) { return a.days_left - b.days_left; });
}

function dueLabel(days) {
    if (days < 0) return -days + " d overdue";
    return days === 0 ? "today" : "in " + days + " d";
}

/** The web page of a notification, from its API address. */
function githubUrl(note) {
    var repo = note && note.repo ? "https://github.com/" + note.repo : "https://github.com/notifications";
    var m = /\/repos\/([\w.-]+\/[\w.-]+)\/(pulls|issues)\/(\d+)$/.exec(String((note && note.url) || ""));
    return m ? "https://github.com/" + m[1] + "/" + (m[2] === "pulls" ? "pull" : "issues") + "/" + m[3] : repo;
}

var GITHUB_COMMAND = "gh api 'notifications?per_page=20' --jq "
    + quote("[.[] | {reason, repo: .repository.full_name, title: .subject.title, url: .subject.url}]");

// ── Sounds ───────────────────────────────────────────────────────────────────

/** The original Coucou's sound for each reaction. */
var MOOD_SOUNDS = { greet: "greet", happy: "finish", alert: "approval", gulp: "gulp",
    annoyed: "slap", dizzy: "dizzy", love: "love", send: "send", open: "peek" };

// ── A Camp unit per herdr session (same rule as windows/src/mochi/units.ts) ──

/** The party without its leader (the companion), then the other Camp units. */
function unitTiers(api, curated, leader) {
    function unique(list) {
        return list.filter(function (d, i) { return d !== "" && list.indexOf(d) === i; });
    }
    var party = unique(((api && api.party) || []).map(function (id) {
        var m = findMember(api, id);
        return String((m && m.character) || id);
    })).filter(function (d) { return d !== leader; });
    var others = unique(((curated && curated.characters) || []).map(function (c) { return String(c.dir || c.id || ""); }))
        .filter(function (d) { return d !== leader && party.indexOf(d) < 0; });
    return { party: party, others: others };
}

function unitHash(text) {
    var h = 0;
    for (var i = 0; i < text.length; i++) h = (Math.imul(h, 31) + text.charCodeAt(i)) >>> 0;
    return h;
}

/** Pane id → unit. Assigned panes keep theirs; new ones take a free one, party first. */
function assignUnits(before, panes, tiers) {
    var all = tiers.party.concat(tiers.others), out = {}, taken = {};
    panes.forEach(function (pane) {
        var kept = before[pane];
        if (kept && all.indexOf(kept) >= 0) { out[pane] = kept; taken[kept] = true; }
    });
    panes.slice().sort().forEach(function (pane) {
        if (out[pane] || all.length === 0) return;
        var pick = "";
        [tiers.party, tiers.others].forEach(function (tier) {
            for (var i = 0; i < tier.length && pick === ""; i++) {
                var candidate = tier[(unitHash(pane) + i) % tier.length];
                if (!taken[candidate]) pick = candidate;
            }
        });
        out[pane] = pick !== "" ? pick : all[unitHash(pane) % all.length];
        taken[out[pane]] = true;
    });
    return out;
}

/** How long frame `i` stays up, from the sheet's own game ticks (60 a second). */
function frameMs(anim, i) {
    if (!anim) return 250;
    if (anim.delays && anim.delays.length === anim.count) return Math.max(16, Math.round(anim.delays[i % anim.count] * 1000 / 60));
    return Math.round(1000 / Math.max(1, anim.fps || 4));
}

/**
 * framePlace for a tiny box (the panel): sized by the character's own height,
 * not the frame's, which is mostly room for effects; feet near the bottom.
 */
function iconPlace(anim, idle, boxW, boxH) {
    if (!idle.charH || !anim.anchor || !idle.anchor) return framePlace(anim, idle, boxW, boxH);
    var zoom = boxH * 1.15 / idle.charH;
    return { x: boxW / 2 - anim.anchor[0] * zoom, y: boxH * 0.96 - anim.anchor[1] * zoom, zoom: zoom };
}
