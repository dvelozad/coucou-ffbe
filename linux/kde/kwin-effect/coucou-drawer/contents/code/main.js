// How the Coucou dashboard drawer comes and goes.
//
// The drawer is a window of the panel's process that appears and disappears
// at once. Here the compositor moves it: it slides a short way out from its
// screen edge while it fades in, and back while it fades out. Done here and
// not in the widget because only the compositor can move the blur behind the
// window together with the window; it also follows the desktop's animation
// speed, and does nothing when animations are switched off.
"use strict";

const OPEN_MS = 240;
const CLOSE_MS = 180;
// How far it travels, in pixels, at most; never more than a quarter of it.
const TRAVEL = 96;

// The drawer carries no name the compositor can see, so it is known by what it
// is: an undecorated, untitled window of plasmashell that is tall, narrow and
// held against the left or the right edge of its screen. Plasma's own windows
// of that shape (the widget explorer, the activity switcher) are docks.
function screenOf(window) {
    const out = window.screen;
    if (out && out.geometry)
        return out.geometry;
    return effects.virtualScreenGeometry;
}

/** "left" | "right" | "" (not the drawer). */
function drawerSide(window) {
    const cls = String(window.windowClass);
    if (cls !== "plasmashell plasmashell" && cls !== "plasmashell org.kde.plasmashell")
        return "";
    if (!window.normalWindow || window.hasDecoration || String(window.caption) !== "")
        return "";
    const geo = window.geometry;
    const screen = screenOf(window);
    if (geo.height < screen.height * 0.6 || geo.width > screen.width * 0.7)
        return "";
    if (Math.abs(geo.x - screen.x) <= 1)
        return "left";
    if (Math.abs((geo.x + geo.width) - (screen.x + screen.width)) <= 1)
        return "right";
    return "";
}

function offset(window, side) {
    const travel = Math.min(TRAVEL, window.geometry.width / 4);
    return side === "left" ? -travel : travel;
}

// A window that is moved loses its blur unless it is asked for.
function forceBlur(window, on) {
    window.setData(Effect.WindowForceBlurRole, on ? true : null);
    window.setData(Effect.WindowForceBackgroundContrastRole, on ? true : null);
}

function onWindowAdded(window) {
    if (effects.hasActiveFullScreenEffect || !window.visible)
        return;
    const side = drawerSide(window);
    if (side === "" || effect.isGrabbed(window, Effect.WindowAddedGrabRole))
        return;
    forceBlur(window, true);
    window.coucouIn = animate({
        window: window,
        curve: QEasingCurve.OutCubic,
        duration: animationTime(OPEN_MS),
        animations: [
            { type: Effect.Translation, from: { value1: offset(window, side), value2: 0 }, to: { value1: 0, value2: 0 } },
            { type: Effect.Opacity, from: 0, to: 1 }
        ]
    });
}

function onWindowClosed(window) {
    if (effects.hasActiveFullScreenEffect || !window.visible)
        return;
    const side = drawerSide(window);
    if (side === "" || effect.isGrabbed(window, Effect.WindowClosedGrabRole))
        return;
    if (window.coucouIn) {
        cancel(window.coucouIn);
        delete window.coucouIn;
    }
    forceBlur(window, true);
    window.coucouOut = animate({
        window: window,
        curve: QEasingCurve.InCubic,
        duration: animationTime(CLOSE_MS),
        animations: [
            { type: Effect.Translation, from: { value1: 0, value2: 0 }, to: { value1: offset(window, side), value2: 0 } },
            { type: Effect.Opacity, from: 1, to: 0 }
        ]
    });
}

effects.windowAdded.connect(onWindowAdded);
effects.windowClosed.connect(onWindowClosed);
effect.animationEnded.connect(function (window) {
    forceBlur(window, false);
});
