// How a Camp unit is animated, following the game's renderer as Mission
// Control ported it (index.html renderCompanionSprite / sprLoop): one pixel
// density for every unit, every strip anchored at the feet, per-frame delays in
// 1/60 s, loops that never restart, one-shots that hold their last frame, and
// a fallback chain for strips a unit lacks. Pure functions; Actor.qml draws.
.pragma library

var TICK_MS = 1000 / 60;
// Sheets are built so the idle body is this tall, whatever the unit.
var SHEET_BODY = 240;

// A missing strip falls back along these chains (resolveAnim in the port).
var FALLBACK = {
    win_before: ["win", "idle"],
    win: ["atk", "idle"],
    limit_atk: ["atk", "idle"],
    magic_atk: ["atk", "idle"],
    magic_standby: ["standby", "idle"],
    standby: ["magic_standby", "idle"],
    limit_move: ["move", "jump", "idle"],
    move: ["jump", "idle"],
    jump: ["move", "idle"],
    dying: ["dead", "idle"],
    dead: ["dying", "idle"],
    atk: ["idle"]
};

// Strips that loop; every other strip plays once and holds its last frame.
var LOOPS = { idle: true, standby: true, magic_standby: true, win: true, dying: true, dead: true };

function has(anims, name) {
    return !!(anims && anims[name] && anims[name].sheet && Number(anims[name].count) >= 1);
}

/** The strip to play for `name`, given what this unit has; "" with no art. */
function resolve(name, anims) {
    if (has(anims, name))
        return name;
    var chain = FALLBACK[name] || ["idle"];
    for (var i = 0; i < chain.length; i++)
        if (has(anims, chain[i]))
            return chain[i];
    return has(anims, "idle") ? "idle" : "";
}

function loops(name) {
    return LOOPS[name] === true;
}

function count(anim) {
    return Math.max(1, Math.floor(Number(anim && anim.count) || 1));
}

/** How long frame i stays up, in ms. */
function frameMs(anim, i) {
    if (!anim)
        return 250;
    var n = count(anim);
    if (anim.delays && anim.delays.length === n) {
        var d = Number(anim.delays[((i % n) + n) % n]);
        if (d > 0)
            return d * TICK_MS;
    }
    return 1000 / Math.max(1, Number(anim.fps) || 4);
}

function totalMs(anim) {
    var n = count(anim), t = 0;
    for (var i = 0; i < n; i++)
        t += frameMs(anim, i);
    return t;
}

/** Where frame i sits in its sheet (row-major grid; idle is one row). */
function origin(anim, i) {
    var n = count(anim);
    var cols = Math.max(1, Math.floor(Number(anim.cols) || n));
    var k = ((i % n) + n) % n;
    return { x: (k % cols) * anim.frameW, y: Math.floor(k / cols) * anim.frameH };
}

/** Screen pixels per sheet pixel for a strip: one density for every unit. */
function scale(anim, sourceHeight, density, sheetBody) {
    var body = (Number(sourceHeight) || 70) * density;
    return body / (Number(sheetBody) || SHEET_BODY) / (Number(anim && anim.res) || 1);
}

/** Top-left of a frame so that its anchor (the feet) lands on (feetX, feetY). */
function place(anim, s, feetX, feetY) {
    var a = anim && anim.anchor && anim.anchor.length === 2 ? anim.anchor : [anim.frameW / 2, anim.frameH];
    return { x: feetX - a[0] * s, y: feetY - a[1] * s, w: anim.frameW * s, h: anim.frameH * s };
}

/** How much faster to play a one-shot so it fits in maxMs (1 = as authored). */
function speedToFit(anim, maxMs) {
    var t = totalMs(anim);
    return maxMs > 0 && t > maxMs ? t / maxMs : 1;
}

// What each companion state shows: a looping strip, an optional one-shot on
// entry, and an occasional flourish (a strip played once every so often).
//   entryMax: the entry one-shot is sped up to fit this many ms
//   flourish: [strip, minGapMs, maxGapMs, maxMs]
var STATES = {
    idle:    { loop: "idle", flourish: ["standby", 20000, 60000, 1800] },
    working: { loop: "magic_standby", flourish: ["magic_atk", 6000, 12000, 900] },
    waiting: { loop: "standby", badge: "!" },
    success: { entry: "win_before", entryMax: 1100, loop: "win", settleMs: 4500, settle: "idle" },
    error:   { loop: "dying", flash: true },
    asleep:  { loop: "dead", zzz: true },
    gone:    { loop: "dead" }
};

/** A session's contract state (and whether it was seen) as a companion state. */
function stateFor(sessionState, blockedOn, seen) {
    if (sessionState === "working") return "working";
    if (sessionState === "blocked") return "waiting";
    if (sessionState === "error") return "error";
    if (sessionState === "done") return seen === false ? "success" : "idle";
    if (sessionState === "gone") return "gone";
    return "idle";
}

function plan(state) {
    return STATES[state] || STATES.idle;
}

/** A gap in [min, max] from a 0..1 random number. */
function gap(min, max, random) {
    return Math.round(min + (max - min) * Math.max(0, Math.min(1, random)));
}

/** A poke: mostly a cheer, sometimes an attack; cut short so effects end clean. */
function pokeStrip(random, anims) {
    var want = random < 0.35 ? "atk" : "win";
    return { strip: resolve(want, anims), maxMs: want === "atk" ? 2000 : 1500 };
}

// ── A session as a battle ────────────────────────────────────────────────────

function hash(text) {
    var h = 0;
    for (var i = 0; i < text.length; i++)
        h = (Math.imul(h, 31) + text.charCodeAt(i)) >>> 0;
    return h;
}

/** The same foe and the same ground for a session, every time. */
function encounter(sessionId, pool) {
    var foes = (pool && pool.enemies) || [], grounds = (pool && pool.backgrounds) || [];
    var h = hash(String(sessionId || ""));
    return {
        enemy: foes.length ? foes[h % foes.length] : null,
        background: grounds.length ? grounds[(h >>> 7) % grounds.length] : ""
    };
}

/**
 * What the battle shows for a session:
 *   foe: none (no encounter) | standing | attacking | defeated
 *   unit: the companion state the unit acts out
 */
function battle(sessionState, blockedOn, seen) {
    if (sessionState === "working") return { foe: "standing", unit: "working", live: true };
    if (sessionState === "blocked") return { foe: "attacking", unit: "waiting", live: true };
    if (sessionState === "error") return { foe: "attacking", unit: "error", live: true };
    if (sessionState === "done" && seen === false) return { foe: "defeated", unit: "success", live: true };
    return { foe: "none", unit: sessionState === "gone" ? "gone" : "idle", live: false };
}

/** A short word for a step, to float over the foe like a damage number. */
function hitLabel(step) {
    var text = String((step && step.text) || "").trim();
    if (text === "") return "";
    var word = text.split(/\s+/)[0];
    return word.length > 12 ? word.slice(0, 12) : word;
}

/** An identity for the newest step, to notice a new one. */
function stepKey(session) {
    var steps = (session && session.steps) || [];
    if (!steps.length) return "";
    var last = steps[steps.length - 1];
    return String(last.at || "") + "|" + String(last.text || "") + "|" + steps.length;
}

// ── Emotes ───────────────────────────────────────────────────────────────────
// What plays over a unit's head (FEATURES.md 2.2). One at a time, once, then it
// clears itself. `ms` is how long it stays up at the full level; `kind` picks
// the marks Actor.qml draws; `count`, `spread` and `rise` place them (fractions
// of the body height). "calm" shortens and shrinks it; "off" draws nothing.
var EMOTES = {
    greet:   { ms: 1800, kind: "spark", count: 3, spread: 0.26, rise: 0.30 },
    happy:   { ms: 1600, kind: "spark", count: 7, spread: 0.40, rise: 0.38 },
    alert:   { ms: 1300, kind: "alert", count: 1, spread: 0,    rise: 0 },
    gulp:    { ms: 1100, kind: "sweat", count: 1, spread: 0,    rise: 0.20 },
    sleep:   { ms: 3200, kind: "z",     count: 2, spread: 0.18, rise: 0.30 },
    wake:    { ms: 800,  kind: "hop",   count: 0, spread: 0,    rise: 0 },
    dizzy:   { ms: 2000, kind: "star",  count: 3, spread: 0.22, rise: 0 },
    love:    { ms: 1700, kind: "heart", count: 3, spread: 0.30, rise: 0.30 },
    annoyed: { ms: 1000, kind: "anger", count: 1, spread: 0,    rise: 0 }
};

/** The moods an emote exists for, whether the daemon or the model sent it. */
function emoteNames() {
    return Object.keys(EMOTES);
}

/**
 * How one emote plays at `level`: {name, kind, ms, count, scale, spread, rise},
 * or null for an unknown name or a level that draws nothing.
 */
function emotePlan(name, level) {
    var spec = EMOTES[String(name)];
    if (!spec || level === "off")
        return null;
    var calm = level === "calm";
    var count = spec.count === 0 ? 0
        : (calm ? Math.max(1, Math.ceil(spec.count * 0.5)) : spec.count);
    return {
        name: String(name),
        kind: spec.kind,
        ms: Math.max(300, Math.round(spec.ms * (calm ? 0.6 : 1))),
        count: count,
        scale: calm ? 0.72 : 1,
        spread: spec.spread * (calm ? 0.8 : 1),
        rise: spec.rise * (calm ? 0.7 : 1)
    };
}

/**
 * Where each mark of an emote starts, relative to the head and in body heights:
 * [{dx, dy, delay, rise, size}]. A fan for hearts, sparks and "z"s; a ring for
 * the dizzy stars. Deterministic: the same emote always looks the same, and a
 * test can check the placement.
 */
function emoteMarks(plan) {
    var out = [];
    if (!plan)
        return out;
    var n = Math.max(0, Math.floor(Number(plan.count) || 0));
    var star = plan.kind === "star";
    var stagger = plan.kind === "z" ? 500 : 90;
    for (var i = 0; i < n; i++) {
        var fan = n <= 1 ? 0 : (i / (n - 1)) * 2 - 1;
        var angle = n <= 1 ? 0 : (i / n) * Math.PI * 2;
        out.push({
            dx: star ? Math.cos(angle) * plan.spread : fan * plan.spread,
            dy: star ? Math.sin(angle) * plan.spread * 0.4 : 0,
            delay: i * stagger,
            rise: Number(plan.rise) || 0,
            size: i % 2 === 0 ? 1 : 0.78
        });
    }
    return out;
}

// The tallest mark (the alert "!") starts this far above the layer's origin,
// and no mark reaches further up; 0.04 of the body is the margin above it.
var EMOTE_TOP = 0.34;

/**
 * Where the emote layer starts, in the item's y. With headroom it is the top of
 * the body; a host that gives the body the whole item (the panel and the
 * desktop companion clip at their own bounds) gets a lower origin, so every
 * mark stays inside and none is cut off.
 */
function emoteHead(feetY, bodyPx) {
    var u = Math.max(1, Number(bodyPx) || 0);
    var head = (Number(feetY) || 0) - u;
    return Math.max(head, (EMOTE_TOP + 0.04) * u);
}
