// One FFBE sheet from Mission Control, drawn frame by frame. No art ships with
// the widget: the sheet is fetched at run time (see Units.qml).
//
// A sheet change fades (120 ms) instead of jumping, and every sheet is drawn at
// the idle frame's scale with its anchor fixed, so a wide effect spills past the
// box without resizing the character. Frame lengths come from the sheet's own
// delays (60 Hz ticks). A one-shot sheet (a session's win) plays through once
// and holds its last frame.
import QtQuick
import "../code/anim.js" as Anim

Item {
    id: sprite

    property var animations: null
    property string sheetBase: ""
    property string state_: "idle"
    property bool playing: true
    // A reaction's sheet, played over the state's own animation.
    property string forcedAnim: ""
    // For tiny boxes: fit the character itself rather than its whole frame.
    property bool iconFit: false
    // Sheets face left; a character walking right is the same frame mirrored.
    property bool mirrored: false
    // >1 slows the sheet deliberately (the "calm" level); frames still keep
    // their order and their relative lengths.
    property real speed: 1
    property int fadeMs: 120

    readonly property string animName: (forcedAnim !== "" && animations && animations[forcedAnim])
        ? forcedAnim : Anim.sheetFor(state_, "", animations, false)
    readonly property var anim: (animations && animName !== "" && animations[animName])
        ? animations[animName] : null
    readonly property var idle: animations ? animations["idle"] : null
    readonly property var place: (anim && idle)
        ? (iconFit ? Anim.iconPlace : Anim.place)(anim, idle, width, height)
        : ({ x: 0, y: 0, zoom: 0 })
    readonly property real zoom: place.zoom
    readonly property bool ready: animations !== null && idle !== null

    property int frame: 0
    // A forced sheet that must not loop (a finished session's win).
    property bool once: false
    property bool done: false
    // The sheet being faded out: { anim, base, place, frame }.
    property var fading: null
    property var lastAnim: null
    property string lastBase: ""

    signal onceFinished()

    implicitWidth: idle ? Math.round(height * idle.frameW / idle.frameH) : height

    function playOnce(name) {
        once = true;
        done = false;
        frame = 0;
        forcedAnim = name !== undefined && name !== null ? String(name) : "";
    }

    function stopOnce() {
        once = false;
        done = false;
    }

    function beginFade(oldAnim, oldBase, oldFrame) {
        if (!oldAnim || oldBase === "" || fadeMs <= 0) {
            fadeIn.stop();
            fadeOut.stop();
            fading = null;
            sheet.opacity = 1;
            return;
        }
        const p = iconFit ? Anim.iconPlace(oldAnim, idle, width, height)
                          : Anim.place(oldAnim, idle, width, height);
        fading = { anim: oldAnim, base: oldBase, place: p, frame: oldFrame };
        // The old sheet goes under the new one and both are faded by an
        // OpacityAnimator on the render thread; the custom `fade` value this
        // used to share is gone, so neither image is bound to it any more.
        sheet.opacity = 0;
        oldLayer.opacity = 1;
        fadeIn.restart();
        fadeOut.restart();
    }

    function syncSheet() {
        const changed = anim !== null && lastAnim !== null
            && (lastAnim !== anim || lastBase !== sheetBase);
        if (changed) {
            beginFade(lastAnim, lastBase, frame);
        } else {
            fadeIn.stop();
            fadeOut.stop();
            fading = null;
            sheet.opacity = 1;
        }
        lastAnim = anim;
        lastBase = sheetBase;
        frame = 0;
        done = false;
    }

    onAnimChanged: syncSheet()
    onSheetBaseChanged: syncSheet()

    OpacityAnimator {
        id: fadeIn
        target: sheet
        to: 1
        duration: sprite.fadeMs
        easing.type: Easing.InOutQuad
        onFinished: {
            // The old sheet can go once the new one is fully in.
            sprite.fading = null;
            sheet.opacity = 1;
        }
    }
    OpacityAnimator {
        id: fadeOut
        target: oldLayer
        from: 1
        to: 0
        duration: sprite.fadeMs
        easing.type: Easing.InOutQuad
    }

    Timer {
        // The sheet's own clock: a 6 fps idle strip costs a wake-up every
        // ~167 ms, not a frame every vsync.
        interval: Math.max(16, Math.round(Anim.frameMs(sprite.anim, sprite.frame) * sprite.speed))
        running: sprite.playing && !sprite.done && sprite.visible
                 && sprite.anim !== null && sprite.anim.count > 1
        repeat: true
        onTriggered: {
            const count = Math.max(1, Math.floor(Number(sprite.anim.count) || 1));
            if (sprite.frame + 1 < count) {
                sprite.frame = sprite.frame + 1;
            } else if (sprite.once) {
                sprite.done = true;
                sprite.onceFinished();
            } else {
                sprite.frame = 0;
            }
        }
    }

    Item {
        id: flip
        anchors.fill: parent
        transform: Scale {
            origin.x: flip.width / 2
            origin.y: flip.height
            xScale: sprite.mirrored ? -1 : 1
        }

        // The sheet being replaced, under the new one.
        Item {
            id: oldLayer
            visible: sprite.fading !== null
            x: sprite.fading ? sprite.fading.place.x : 0
            y: sprite.fading ? sprite.fading.place.y : 0
            width: sprite.fading ? sprite.fading.anim.frameW * sprite.fading.place.zoom : 0
            height: sprite.fading ? sprite.fading.anim.frameH * sprite.fading.place.zoom : 0
            opacity: 0
            clip: true

            Image {
                readonly property var f: sprite.fading
                readonly property real zoom: f ? f.place.zoom : 0
                readonly property var origin: f ? Anim.frameOrigin(f.anim, f.frame) : ({ x: 0, y: 0 })
                source: f ? f.base + "/" + encodeURIComponent(f.anim.sheet) : ""
                smooth: false
                asynchronous: true
                x: -origin.x * zoom
                y: -origin.y * zoom
                width: implicitWidth * zoom
                height: implicitHeight * zoom
            }
        }

        Item {
            id: curLayer
            x: sprite.place.x
            y: sprite.place.y
            width: sprite.anim ? sprite.anim.frameW * sprite.zoom : 0
            height: sprite.anim ? sprite.anim.frameH * sprite.zoom : 0
            clip: true

            Image {
                id: sheet
                source: sprite.anim ? sprite.sheetBase + "/" + encodeURIComponent(sprite.anim.sheet) : ""
                smooth: false
                asynchronous: true
                opacity: 1
                readonly property var origin: sprite.anim
                    ? Anim.frameOrigin(sprite.anim, sprite.frame) : ({ x: 0, y: 0 })
                x: -origin.x * sprite.zoom
                y: -origin.y * sprite.zoom
                width: implicitWidth * sprite.zoom
                height: implicitHeight * sprite.zoom
            }
        }
    }
}
