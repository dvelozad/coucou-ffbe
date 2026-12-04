.pragma library
// Plan usage, as the gauge draws it: the thresholds, the bar widths and the two
// sentences next to them ("resets in 3 h", "as of 20 min ago"). Pure, so
// kde/widget/tests/usage.test.mjs can check it without QML.
//
// The daemon's Usage1.Snapshot already drops plans whose numbers cannot be read
// and windows whose reset has passed (CONTRACT.md, "Added in 1.6: plan usage").
// What is left here is presentation: nothing is invented, and a window without
// a reset time (the screen source) simply has no countdown.

/** Amber from 75 %, red from 90 %, as the session page's chips do. */
function tone(pct) {
    var n = Number(pct);
    return n >= 90 ? "bad" : n >= 75 ? "warn" : "plain";
}

/** 0..1 of a bar filled. A plan over its limit is full, never past the end. */
function fraction(pct) {
    var n = Number(pct);
    if (!isFinite(n) || n <= 0) return 0;
    return Math.min(1, n / 100);
}

/** "41%": the same rounding the status chips use. */
function percentText(pct) {
    var n = Number(pct);
    return isFinite(n) ? Math.round(Math.max(0, Math.min(100, n))) + "%" : "";
}

/** "resets in 3 h" for a known reset time; "" when the source does not know one. */
function resetText(resetsAt, nowMs) {
    var at = Date.parse(String(resetsAt || ""));
    if (!isFinite(at)) return "";
    var minutes = Math.round((at - Number(nowMs)) / 60000);
    if (minutes < 1) return "";
    if (minutes < 60) return "resets in " + minutes + " min";
    var hours = Math.round(minutes / 60);
    if (hours < 48) return "resets in " + hours + " h";
    return "resets in " + Math.round(hours / 24) + " d";
}

/** "as of 20 min ago" for numbers older than the contract's 15 minutes. */
function agoText(asOf, nowMs) {
    var at = Date.parse(String(asOf || ""));
    if (!isFinite(at)) return "";
    var minutes = Math.floor(Math.max(0, Number(nowMs) - at) / 60000);
    if (minutes < 1) return "just now";
    if (minutes < 60) return "as of " + minutes + " min ago";
    var hours = Math.floor(minutes / 60);
    if (hours < 48) return "as of " + hours + " h ago";
    return "as of " + Math.floor(hours / 24) + " d ago";
}

/** One plan as the gauge draws it, or null when it has no window to show. */
function planView(plan, nowMs) {
    if (!plan || typeof plan !== "object") return null;
    var windows = Array.isArray(plan.windows) ? plan.windows : [];
    var rows = [];
    for (var i = 0; i < windows.length; i++) {
        var w = windows[i];
        if (!w || typeof w !== "object") continue;
        var pct = Number(w.usedPct);
        if (!isFinite(pct)) continue;
        rows.push({
            label: String(w.label || ""),
            percent: percentText(pct),
            fraction: fraction(pct),
            tone: tone(pct),
            reset: resetText(w.resetsAt, nowMs)
        });
    }
    if (rows.length === 0) return null;
    return {
        id: String(plan.id || ""),
        label: String(plan.label || plan.id || ""),
        stale: plan.stale === true,
        asOfText: agoText(plan.asOf, nowMs),
        windows: rows
    };
}

/** Every drawable plan; [] when there is nothing to show, so the gauge vanishes. */
function views(plans, nowMs) {
    var out = [];
    var list = Array.isArray(plans) ? plans : [];
    for (var i = 0; i < list.length; i++) {
        var view = planView(list[i], nowMs);
        if (view !== null) out.push(view);
    }
    return out;
}
