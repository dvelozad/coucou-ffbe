.pragma library
// The companion's pure half: which sheet plays, how a frame is placed, how a
// poke counts, and how the character walks on the desktop. Nothing here touches
// QML, a bus or a file, so all of it is tested in
// kde/widget/tests/anim.test.mjs. The QML files only read the results.
//
// The rules are the original's (windows/src/mochi/sprite.ts, engine.ts): states
// and moods pick sheets in a fixed order, a reaction's sheet plays over the
// state's, frames keep the sheet's own 60 Hz delays, and every sheet is drawn at
// the idle frame's scale with the character's feet fixed.

// ── Units ────────────────────────────────────────────────────────────────────

/** The two Moogles the original names; anything else is a sprite directory. */
var MOOGLES = { mog: "u206003007", moogle: "u100008806" };

var UNIT_DIR = /^[A-Za-z0-9_-]{1,40}$/;

/** "mog", "moogle", "leader" or a unit directory: the directory to draw. */
function resolveCompanion(setting, party, daemonDir) {
    var picked = setting === undefined || setting === null ? "" : String(setting);
    if (picked === "" || picked === "mog")
        return MOOGLES.mog;
    if (picked === "moogle")
        return MOOGLES.moogle;
    if (picked === "leader")
        return leaderDir(party) || validDir(daemonDir) || MOOGLES.mog;
    return validDir(picked) ? picked : MOOGLES.mog;
}

function validDir(dir) {
    return dir !== undefined && dir !== null && UNIT_DIR.test(String(dir)) ? String(dir) : "";
}

/**
 * The party's leader: the member Mission Control marks `active`, else the first
 * of `party`, as the original's leaderId/leaderCharId do.
 */
function leaderDir(party) {
    if (!party || typeof party !== "object")
        return "";
    var members = Array.isArray(party.members) ? party.members : [];
    function memberFor(id) {
        for (var i = 0; i < members.length; i++)
            if (members[i] && members[i].id === id) return members[i];
        return null;
    }
    var first = Array.isArray(party.party) && party.party.length > 0 ? party.party[0] : "";
    var active = typeof party.active === "string" && party.active ? party.active : "";
    var leader = active && memberFor(active) ? active : first;
    if (!leader)
        return "";
    var member = memberFor(leader);
    var dir = member && (member.character || member.dir);
    return validDir(dir) ? String(dir) : validDir(leader) ? String(leader) : "";
}

/** The party as picker entries, leader first; [] when nothing usable. */
function partyChoices(party) {
    var members = party && Array.isArray(party.members) ? party.members : [];
    var leader = leaderDir(party);
    var out = [];
    members.forEach(function (m) {
        if (!m || typeof m !== "object") return;
        var dir = validDir(m.character || m.dir || m.id);
        if (dir === "") return;
        out.push({ id: dir, label: String(m.name || m.id || dir), dir: dir,
                   leader: dir === leader });
    });
    out.sort(function (a, b) {
        if (a.leader !== b.leader) return a.leader ? -1 : 1;
        return a.label.localeCompare(b.label);
    });
    for (var i = out.length - 1; i >= 0; i--)
        for (var j = 0; j < i; j++)
            if (out[i].dir === out[j].dir) out.splice(i, 1);
    return out;
}

/**
 * A local assignment for a session the daemon has not given a unit yet: the
 * same session always gets the same one, drawn from the two Moogles (already
 * fetched, so a dozen rows do not pull a dozen units).
 */
function localUnit(sessionId, pool) {
    var choices = Array.isArray(pool) && pool.length > 0 ? pool
        : [MOOGLES.mog, MOOGLES.moogle];
    var text = String(sessionId === undefined || sessionId === null ? "" : sessionId);
    var hash = 0;
    for (var i = 0; i < text.length; i++)
        hash = (hash * 31 + text.charCodeAt(i)) >>> 0;
    return choices[hash % choices.length];
}

// ── Sheets ───────────────────────────────────────────────────────────────────

/** The sheets each state loops, in the original's order of preference. */
var STATE_SHEETS = {
    idle: ["idle"],
    working: ["magic_standby", "magic_atk", "standby", "atk"],
    blocked: ["standby", "magic_standby", "limit_atk", "atk"],
    done: ["win"],
    error: ["dying", "dead"],
    asleep: ["dead", "dying"]
};

/** The sheet each reaction plays over the state's own (MOOD_ANIMS upstream). */
var MOOD_SHEETS = {
    greet: ["win", "standby"],
    happy: ["win", "standby"],
    proud: ["win"],
    love: ["win"],
    wink: ["win"],
    alert: ["jump", "magic_standby"],
    surprised: ["jump", "magic_standby"],
    annoyed: ["standby", "jump"],
    gulp: ["magic_standby", "standby"],
    dizzy: ["dying", "dead"],
    sleep: ["dead", "dying"],
    yawn: ["standby", "idle"]
};

function pick(list, animations) {
    for (var i = 0; i < list.length; i++)
        if (animations && animations[list[i]]) return list[i];
    return "";
}

/**
 * The sheet to draw: a reaction's, else the state's, else idle; "" when the
 * unit has no art at all (the caller then draws nothing).
 */
function sheetFor(state, mood, animations, asleep) {
    if (!animations)
        return "";
    var reaction = MOOD_SHEETS[mood];
    if (reaction) {
        var fromMood = pick(reaction, animations);
        if (fromMood !== "") return fromMood;
    }
    if (asleep) {
        var sleep = pick(STATE_SHEETS.asleep, animations);
        if (sleep !== "") return sleep;
    }
    var fromState = pick(STATE_SHEETS[String(state || "idle")] || STATE_SHEETS.idle, animations);
    return fromState !== "" ? fromState : (animations.idle ? "idle" : "");
}

/** How a session's row sprite behaves: loop, one win, or hold still. */
function sessionPlayback(state) {
    if (state === "working" || state === "blocked") return "loop";
    if (state === "done") return "win";
    return "still";
}

// ── Frames ───────────────────────────────────────────────────────────────────

/** A sheet's own length: delays in 60 Hz ticks, else count at its fps. */
function animMs(anim) {
    if (!anim) return 0;
    var count = Math.max(1, Math.floor(Number(anim.count) || 1));
    if (anim.delays && anim.delays.length === count) {
        var ticks = 0;
        for (var i = 0; i < count; i++) ticks += Math.max(1, Number(anim.delays[i]) || 1);
        return Math.round(ticks * 1000 / 60);
    }
    return Math.round(count * 1000 / Math.max(1, Number(anim.fps) || 4));
}

/** How long frame `i` stays up (60 Hz ticks on the sheet). */
function frameMs(anim, i) {
    if (!anim) return 250;
    var frame = Math.abs(Number(i) || 0);
    var count = Math.max(1, Math.floor(Number(anim.count) || 1));
    if (anim.delays && anim.delays.length === count)
        return Math.max(16, Math.round(anim.delays[frame % count] * 1000 / 60));
    return Math.round(1000 / Math.max(1, Number(anim.fps) || 4));
}

function frameOrigin(anim, i) {
    var cols = Math.max(1, Math.floor(Number(anim && anim.cols) || Number(anim && anim.count) || 1));
    var count = Math.max(1, Math.floor(Number(anim && anim.count) || 1));
    var n = ((Math.floor(Number(i) || 0) % count) + count) % count;
    return { x: (n % cols) * anim.frameW, y: Math.floor(n / cols) * anim.frameH };
}

/**
 * Where a sheet goes in a box, at the idle frame's scale, so the character never
 * changes size: any sheet's feet land on the idle sheet's feet (the same maths
 * as logic.framePlace, kept here beside the sheet choice it belongs to).
 */
function place(anim, idle, boxW, boxH) {
    if (!anim || !idle)
        return { x: 0, y: 0, zoom: 0 };
    var zoom = Math.min(boxH / idle.frameH, boxW / idle.frameW);
    var x = (boxW - idle.frameW * zoom) / 2;
    var y = boxH - idle.frameH * zoom;
    if (anim.anchor && idle.anchor) {
        x += (idle.anchor[0] - anim.anchor[0]) * zoom;
        y += (idle.anchor[1] - anim.anchor[1]) * zoom;
    } else {
        x += (idle.frameW - anim.frameW) * zoom / 2;
        y += (idle.frameH - anim.frameH) * zoom;
    }
    return { x: x, y: y, zoom: zoom };
}

/** `place` for a small box: sized by the character itself, not the whole frame. */
function iconPlace(anim, idle, boxW, boxH) {
    if (!idle || !idle.charH || !anim || !anim.anchor || !idle.anchor)
        return place(anim, idle, boxW, boxH);
    var zoom = boxH * 1.15 / idle.charH;
    return { x: boxW / 2 - anim.anchor[0] * zoom, y: boxH * 0.96 - anim.anchor[1] * zoom,
             zoom: zoom };
}

/** The scale point in a frame, in box pixels: the feet stay where they are. */
function anchorPoint(anim, idle, boxW, boxH, iconFit) {
    var p = iconFit ? iconPlace(anim, idle, boxW, boxH) : place(anim, idle, boxW, boxH);
    var a = anim && anim.anchor ? anim.anchor : [anim ? anim.frameW / 2 : 0, anim ? anim.frameH : 0];
    return { x: p.x + a[0] * p.zoom, y: p.y + a[1] * p.zoom, zoom: p.zoom };
}

// ── Moods, pokes, levels ─────────────────────────────────────────────────────

/** A poke is a left click on the body; three inside 1.7 s make it dizzy. */
var POKE_WINDOW_MS = 1700;

function poke(times, nowMs, windowMs) {
    var window = Number(windowMs) || POKE_WINDOW_MS;
    var kept = [];
    (times || []).forEach(function (t) {
        if (Number(nowMs) - Number(t) < window) kept.push(Number(t));
    });
    kept.push(Number(nowMs));
    return kept.length >= 3 ? { times: [], dizzy: true, count: 0 }
                            : { times: kept, dizzy: false, count: kept.length };
}

/** "full", "calm" or "off"; anything else is full, as a fresh widget is. */
function levelName(value) {
    var level = String(value === undefined || value === null ? "" : value);
    return level === "calm" || level === "off" ? level : "full";
}

/** Whether a level animates at all (the sheet still gets one frame drawn). */
function animates(level) {
    return levelName(level) !== "off";
}

/** Breathing amplitude and period by level: calm is slower and shallower. */
function breathe(level) {
    if (levelName(level) === "off") return { amp: 0, periodMs: 0 };
    if (levelName(level) === "calm") return { amp: 0.012, periodMs: 2600 };
    return { amp: 0.022, periodMs: 1900 };
}

/** The breathing multiplier at `ms`; 1 when the level or the state is still. */
function breathAt(ms, level, asleep) {
    var spec = breathe(level);
    if (spec.amp === 0) return 1;
    var period = asleep ? spec.periodMs * 1.6 : spec.periodMs;
    return 1 + Math.sin((Number(ms) || 0) * 2 * Math.PI / period) * spec.amp;
}

// ── Walking on the desktop ──────────────────────────────────────────────────

/** A calm pace by level; "off" never moves. */
function walkSpeed(level) {
    if (levelName(level) === "off") return 0;
    return levelName(level) === "calm" ? 22 : 40;
}

function clamp(value, min, max) {
    if (!(max > min)) return min;
    return Math.max(min, Math.min(max, value));
}

/** The screen edge the panel is on: PlasmaCore's location as a word. */
function panelSide(location) {
    if (location === 3) return "top";
    if (location === 4) return "left";
    if (location === 6) return "right";
    return "bottom";
}

/**
 * Where the character runs to when a request arrives: the edge of the panel.
 * A top or bottom panel already owns the walking edge, so it jumps in place.
 */
function fleeX(side, x, minX, maxX) {
    if (side === "left") return minX;
    if (side === "right") return maxX;
    return clamp(Number(x) || 0, minX, maxX);
}

/**
 * One step of the walk. `s` is {x, dir}; `o` is {mode, targetX, minX, maxX,
 * speed, dt}. Returns the next x and direction, and whether the target is
 * reached (walking stops there, or the mode continues on its own).
 */
function walkStep(s, o) {
    var x = Number(s && s.x) || 0;
    var dir = Number(s && s.dir) < 0 ? -1 : 1;
    var minX = Number(o && o.minX) || 0;
    var maxX = Number(o && o.maxX);
    if (!(maxX > minX)) maxX = minX;
    var mode = o && o.mode ? String(o.mode) : "idle";
    if (mode !== "walk" && mode !== "flee" && mode !== "celebrate")
        return { x: clamp(x, minX, maxX), dir: dir, arrived: true };

    var target = o.targetX === undefined || o.targetX === null
        ? x : clamp(Number(o.targetX), minX, maxX);
    var speed = Math.max(0, Number(o.speed) || 0);
    var delta = target - x;
    if (Math.abs(delta) < 0.5)
        return { x: target, dir: dir, arrived: true };
    if (delta < -0.5) dir = -1;
    else if (delta > 0.5) dir = 1;
    var step = speed * Math.max(0, Number(o.dt) || 0);
    if (Math.abs(delta) <= step)
        return { x: target, dir: dir, arrived: true };
    return { x: x + dir * step, dir: dir, arrived: false };
}

/** At an edge, the walk turns around instead of running off the screen. */
function turnAtEdge(x, dir, minX, maxX) {
    if (dir < 0 && x <= minX) return 1;
    if (dir > 0 && x >= maxX) return -1;
    return dir < 0 ? -1 : 1;
}

/** Where a wandering character walks next, from its own edge bounds. */
function nextWanderTarget(x, dir, minX, maxX) {
    var span = Math.max(0, maxX - minX);
    var reach = Math.max(40, span * 0.35);
    var target = x + dir * reach;
    if (target > maxX) { target = x - reach; dir = -1; }
    if (target < minX) { target = x + reach; dir = 1; }
    return { x: clamp(target, minX, maxX), dir: dir < 0 ? -1 : 1 };
}

// ── Sounds ──────────────────────────────────────────────────────────────────

/** The original's sound for each reaction (files under the sounds folder). */
var MOOD_SOUNDS = {
    poke: "slap", dizzy: "dizzy", love: "love", greet: "greet",
    happy: "finish", alert: "approval", gulp: "gulp", annoyed: "annoyed",
    sleep: "sleep"
};
