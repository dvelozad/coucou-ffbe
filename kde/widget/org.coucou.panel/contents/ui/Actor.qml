// A Camp unit, animated the way the game does it (see code/actor.js): one
// pixel density for every unit, every strip anchored at the feet, the strips'
// own frame delays, loops that are never restarted by a refresh, one-shots
// that play through, and a soft shadow on the ground. No art ships with the
// widget: `unit` comes from Units.qml ({ animations, base, sourceHeight }).
//
// The item's bottom centre is the feet. Wide strips (an attack's lunge) spill
// past the item; clip in the parent if that must not show.
pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import "../code/actor.js" as Act

Item {
    id: actor

    property var unit: null
    // Screen pixels per native sprite pixel: the same for every unit in a view.
    property real density: 1
    // idle | working | waiting | success | error | asleep | gone
    property string state_: "idle"
    // full | calm | off
    property string level: "full"
    property bool playing: true
    // Units face left; mirror for one that looks or walks right.
    property bool mirrored: false
    property bool showShadow: true
    property bool interactive: false
    // Room under the feet for the shadow.
    property real footRoom: Math.max(2, bodyPx * 0.07)

    readonly property var anims: unit ? unit.animations : null
    readonly property bool ready: anims !== null && Act.has(anims, "idle")
    readonly property real sourceHeight: unit ? Number(unit.sourceHeight || 70) : 70
    readonly property real bodyPx: sourceHeight * density
    readonly property real feetX: width / 2
    readonly property real feetY: height - footRoom
    readonly property var plan: Act.plan(state_)
    readonly property bool animated: playing && visible && level !== "off" && ready

    // What is playing now.
    property string strip: ""
    property int frame: 0
    property bool once: false
    property real speed: 1
    property int cutAfterMs: 0
    // What to return to when a one-shot ends: "" means the state's loop.
    property string afterOnce: ""

    signal poked()
    signal finishedOnce(string strip)

    implicitWidth: Math.max(24, bodyPx * 0.9)
    implicitHeight: bodyPx + footRoom

    function playLoop() {
        const want = Act.resolve((actor.plan || Act.plan(actor.state_)).loop, actor.anims);
        actor.once = false;
        actor.speed = actor.level === "calm" ? 0.6 : 1;
        actor.cutAfterMs = 0;
        // Never restart a loop that is already running: it reads as a stutter.
        if (actor.strip !== want) {
            actor.strip = want;
            actor.frame = 0;
        }
    }

    /** Play a strip once (sped up to fit maxMs, cut there if it still runs). */
    function playOnce(name, maxMs) {
        const want = Act.resolve(name, actor.anims);
        if (want === "" || !actor.animated) {
            actor.playLoop();
            return;
        }
        const anim = actor.anims[want];
        actor.strip = want;
        actor.frame = 0;
        actor.once = true;
        actor.speed = maxMs > 0 && !Act.loops(want) ? Act.speedToFit(anim, maxMs) : 1;
        actor.cutAfterMs = maxMs > 0 ? maxMs : 0;
        if (actor.cutAfterMs > 0)
            cut.restart();
    }

    function endOnce() {
        cut.stop();
        const was = actor.strip;
        actor.once = false;
        actor.playLoop();
        actor.finishedOnce(was);
    }

    function enterState() {
        settle.stop();
        flourish.stop();
        if (!actor.ready) {
            actor.strip = "";
            return;
        }
        // During start-up the binding may not have run yet.
        const p = actor.plan || Act.plan(actor.state_);
        if (p.flash && actor.animated)
            flash.restart();
        if (p.entry && actor.animated) {
            actor.playOnce(p.entry, p.entryMax || 0);
        } else {
            actor.playLoop();
        }
        if (p.settleMs)
            settle.restart();
        actor.scheduleFlourish();
    }

    function scheduleFlourish() {
        const f = actor.plan.flourish;
        if (!f || !actor.animated || actor.level === "calm")
            return;
        flourish.interval = Act.gap(f[1], f[2], Math.random());
        flourish.restart();
    }

    /** A poke: a cheer or an attack, then back to what it was doing. */
    function poke() {
        if (!actor.animated)
            return;
        const p = Act.pokeStrip(Math.random(), actor.anims);
        hop.restart();
        actor.playOnce(p.strip, p.maxMs);
        actor.poked();
    }

    /** A hello: the victory loop for a moment. */
    function greet() {
        if (actor.animated)
            actor.playOnce("win", 1800);
    }

    onState_Changed: enterState()
    onReadyChanged: enterState()
    onAnimatedChanged: if (animated) enterState()
    Component.onCompleted: enterState()

    // The strip's own clock: a 4-frame idle wakes four times a second, not
    // once per display frame.
    Timer {
        id: clock
        readonly property var anim: actor.ready && actor.strip !== "" ? actor.anims[actor.strip] : null
        interval: Math.max(16, Math.round(Act.frameMs(anim, actor.frame) / Math.max(0.1, actor.speed)))
        running: actor.animated && anim !== null && (Act.count(anim) > 1 || actor.once)
        repeat: true
        onTriggered: {
            const n = Act.count(anim);
            if (actor.frame + 1 < n) {
                actor.frame += 1;
            } else if (actor.once && !Act.loops(actor.strip)) {
                actor.endOnce();
            } else if (!actor.once || actor.cutAfterMs > 0) {
                actor.frame = 0;
            } else {
                actor.endOnce();
            }
        }
    }
    // A looping strip borrowed for a moment (a cheer), or an attack whose last
    // frames are only effects: stop it here.
    Timer { id: cut; interval: actor.cutAfterMs; onTriggered: actor.endOnce() }
    // After a success, the cheering stops and the unit stands again.
    Timer {
        id: settle
        interval: (actor.plan ? actor.plan.settleMs : 0) || 0
        onTriggered: { actor.once = false; actor.strip = Act.resolve(actor.plan.settle || "idle", actor.anims); actor.frame = 0; }
    }
    Timer {
        id: flourish
        onTriggered: {
            const f = actor.plan.flourish;
            if (f && actor.animated && !actor.once)
                actor.playOnce(f[0], f[3]);
            actor.scheduleFlourish();
        }
    }

    // ── The ground ──────────────────────────────────────────────────────────
    Rectangle {
        visible: actor.showShadow && actor.ready
        width: actor.bodyPx * 0.5
        height: Math.max(2, actor.bodyPx * 0.11)
        radius: height / 2
        x: actor.feetX - width / 2
        y: actor.feetY - height / 2
        color: "black"
        opacity: 0.28
    }

    // ── The unit ────────────────────────────────────────────────────────────
    Item {
        id: body
        anchors.fill: parent
        property real lift: 0
        transform: [
            Translate { y: body.lift },
            Scale { origin.x: actor.feetX; xScale: actor.mirrored ? -1 : 1 }
        ]

        // One layer per strip seen so far, so a strip that is still loading
        // never blanks the unit: the last ready one stays up until it arrives.
        Repeater {
            id: layers
            model: ListModel { id: seen }

            Item {
                id: layer
                required property string name
                readonly property var anim: actor.anims ? actor.anims[layer.name] : null
                readonly property real s: layer.anim ? Act.scale(layer.anim, actor.sourceHeight, actor.density) : 0
                readonly property var at: layer.anim ? Act.place(layer.anim, layer.s, actor.feetX, actor.feetY)
                                                     : ({ x: 0, y: 0, w: 0, h: 0 })
                readonly property bool current: actor.strip === layer.name
                readonly property int shown: layer.current ? actor.frame : 0
                readonly property var from: layer.anim ? Act.origin(layer.anim, layer.shown) : ({ x: 0, y: 0 })
                readonly property bool loaded: sheet.status === Image.Ready

                x: layer.at.x
                y: layer.at.y
                width: layer.at.w
                height: layer.at.h
                clip: true
                visible: layer.loaded && (layer.current || (actor.shownStrip === layer.name))

                Image {
                    id: sheet
                    source: layer.anim && actor.unit ? actor.unit.base + "/" + encodeURIComponent(layer.anim.sheet) : ""
                    smooth: false
                    asynchronous: true
                    cache: true
                    x: -layer.from.x * layer.s
                    y: -layer.from.y * layer.s
                    width: implicitWidth * layer.s
                    height: implicitHeight * layer.s
                }

                onLoadedChanged: if (layer.loaded && layer.current) actor.shownStrip = layer.name
                onCurrentChanged: if (layer.loaded && layer.current) actor.shownStrip = layer.name
            }
        }
    }

    // The last strip that was actually on screen (see the layers above).
    property string shownStrip: ""
    onStripChanged: {
        if (strip === "")
            return;
        for (let i = 0; i < seen.count; i++)
            if (seen.get(i).name === strip)
                return;
        seen.append({ name: strip });
    }
    onUnitChanged: { seen.clear(); shownStrip = ""; strip = ""; enterState(); }

    // A small hop when poked or greeted, as the original does.
    SequentialAnimation {
        id: hop
        NumberAnimation { target: body; property: "lift"; to: -actor.bodyPx * 0.16; duration: 150; easing.type: Easing.OutQuad }
        NumberAnimation { target: body; property: "lift"; to: 0; duration: 300; easing.type: Easing.OutBounce }
    }

    // The game's hit flash, for an error: the unit goes white for a moment.
    Rectangle {
        id: flashLayer
        visible: opacity > 0
        opacity: 0
        x: actor.feetX - width / 2
        y: actor.feetY - height
        width: actor.bodyPx * 0.7
        height: actor.bodyPx
        radius: width / 3
        color: "white"
        SequentialAnimation {
            id: flash
            NumberAnimation { target: flashLayer; property: "opacity"; to: 0.55; duration: 40 }
            NumberAnimation { target: flashLayer; property: "opacity"; to: 0; duration: 140 }
        }
    }

    // ── Waiting for you: the bobbing mark over the head ─────────────────────
    Rectangle {
        id: badge
        visible: actor.ready && actor.plan !== undefined && actor.plan.badge !== undefined
        width: Math.max(14, actor.bodyPx * 0.26)
        height: width
        radius: width / 2
        x: actor.feetX - width / 2
        y: actor.feetY - actor.bodyPx - height * 0.9 + bob
        color: "#f5c542"
        border.color: "#2a1c00"
        border.width: 1
        property real bob: 0
        Text {
            anchors.centerIn: parent
            text: actor.plan && actor.plan.badge ? actor.plan.badge : ""
            color: "#2a1c00"
            font.bold: true
            font.pixelSize: badge.height * 0.72
        }
        SequentialAnimation on bob {
            running: badge.visible && actor.animated
            loops: Animation.Infinite
            NumberAnimation { to: -3; duration: 500; easing.type: Easing.InOutSine }
            NumberAnimation { to: 0; duration: 500; easing.type: Easing.InOutSine }
        }
    }

    // ── Asleep: a "z" that rises and fades ──────────────────────────────────
    Repeater {
        model: actor.ready && actor.plan !== undefined && actor.plan.zzz === true && actor.animated ? 2 : 0
        Text {
            id: zed
            required property int index
            text: "z"
            color: Kirigami.Theme.textColor
            font.bold: true
            font.pixelSize: Math.max(9, actor.bodyPx * 0.2)
            x: actor.feetX + actor.bodyPx * 0.18
            property real rise: 0
            y: actor.feetY - actor.bodyPx * 0.55 - rise
            opacity: 0
            SequentialAnimation {
                running: true
                loops: Animation.Infinite
                PauseAnimation { duration: zed.index * 1200 }
                ParallelAnimation {
                    NumberAnimation { target: zed; property: "rise"; from: 0; to: actor.bodyPx * 0.45; duration: 2400 }
                    SequentialAnimation {
                        NumberAnimation { target: zed; property: "opacity"; from: 0; to: 0.8; duration: 500 }
                        NumberAnimation { target: zed; property: "opacity"; to: 0; duration: 1900 }
                    }
                }
            }
        }
    }

    TapHandler {
        enabled: actor.interactive
        onTapped: actor.poke()
    }
}
