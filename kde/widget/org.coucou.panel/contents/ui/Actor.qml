// A Camp unit, animated the way the game does it (see code/actor.js): one
// pixel density for every unit, every strip anchored at the feet, the strips'
// own frame delays, loops that are never restarted by a refresh, one-shots
// that play through, and a soft shadow on the ground. No art ships with the
// widget: `unit` comes from Units.qml ({ animations, base, sourceHeight }).
//
// The item's bottom centre is the feet. Wide strips (an attack's lunge) spill
// past the item; clip in the parent if that must not show.
//
// Emotes (FEATURES.md 2.2: hearts, sparkles, "!", stars, a sweat drop, the anger
// vein, "z"s) are drawn in QML in a layer over the head by `emote(name)`: one at
// a time, once, then gone by itself; the level shortens and shrinks them.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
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
    // The emote over the head (FEATURES.md 2.2), "" when none. `emote()` starts
    // one; it ends by itself and a newer call replaces it.
    property string emoteName: ""
    // Changes on every call, so a repeated emote restarts its marks.
    property int emoteToken: 0
    // A host that already moves the body (the companion hops on a reaction)
    // sets this false, so an emote draws only its marks.
    property bool emoteMovesBody: true
    readonly property var emotePlan: Act.emotePlan(actor.emoteName, actor.level)
    readonly property bool emoteShown: actor.playing && actor.level !== "off" && actor.emoteName !== ""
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
        const want = Act.resolve(Act.plan(actor.state_).loop, actor.anims);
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
        const p = Act.plan(actor.state_);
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
        const f = Act.plan(actor.state_).flourish;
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

    /**
     * Plays one emote over the head (FEATURES.md 2.2): love, happy, alert,
     * dizzy, annoyed, sleep, wake, gulp or greet. It ends by itself, a new one
     * replaces the one playing, and the level "off" draws none.
     */
    function emote(name) {
        if (!actor.playing || actor.level === "off")
            return;
        const plan = Act.emotePlan(name, actor.level);
        if (plan === null)
            return;
        actor.emoteName = plan.name;
        actor.emoteToken += 1;
        emoteTimer.interval = plan.ms;
        emoteTimer.restart();
        if (actor.emoteMovesBody) {
            if (plan.kind === "hop" || plan.kind === "alert") {
                hop.restart();
            } else if ((plan.name === "happy" || plan.name === "greet") && actor.animated) {
                actor.playOnce("win", plan.ms);
            }
        }
        // A lifecycle fact only: which emote, at which level, and whether drawn.
        console.warn("COUCOU " + JSON.stringify({ ev: "emote", name: plan.name,
                                                   level: actor.level, ms: plan.ms,
                                                   shown: actor.emoteShown }));
    }

    /** Ends the emote now; the next `emote()` starts a fresh one. */
    function endEmote() {
        emoteTimer.stop();
        actor.emoteName = "";
    }

    onState_Changed: enterState()
    onReadyChanged: enterState()
    onAnimatedChanged: if (animated) enterState()
    onPlayingChanged: if (!actor.playing) actor.endEmote()
    onLevelChanged: if (actor.level === "off") actor.endEmote()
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
        interval: Act.plan(actor.state_).settleMs || 0
        onTriggered: { actor.once = false; actor.strip = Act.resolve(Act.plan(actor.state_).settle || "idle", actor.anims); actor.frame = 0; }
    }
    Timer {
        id: flourish
        onTriggered: {
            const f = Act.plan(actor.state_).flourish;
            if (f && actor.animated && !actor.once)
                actor.playOnce(f[0], f[3]);
            actor.scheduleFlourish();
        }
    }
    // An emote lasts exactly as long as its plan says.
    Timer { id: emoteTimer; repeat: false; onTriggered: actor.endEmote() }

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
                readonly property real s: layer.anim ? Act.scale(layer.anim, actor.sourceHeight, actor.density, actor.unit ? actor.unit.sheetBody : 240) : 0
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
        // The animators below write the property back only when they end, so
        // visibility follows the running animation, not the stale value.
        visible: flash.running || opacity > 0.01
        opacity: 0
        x: actor.feetX - width / 2
        y: actor.feetY - height
        width: actor.bodyPx * 0.7
        height: actor.bodyPx
        radius: width / 3
        color: "white"
        SequentialAnimation {
            id: flash
            OpacityAnimator { target: flashLayer; to: 0.55; duration: 40 }
            OpacityAnimator { target: flashLayer; to: 0; duration: 140 }
        }
    }

    // ── Waiting for you: the bobbing mark over the head ─────────────────────
    Rectangle {
        id: badge
        visible: actor.ready && Act.plan(actor.state_).badge !== undefined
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
            text: Act.plan(actor.state_).badge ? Act.plan(actor.state_).badge : ""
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
        model: actor.ready && Act.plan(actor.state_).zzz === true && actor.animated ? 2 : 0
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
                        OpacityAnimator { target: zed; from: 0; to: 0.8; duration: 500 }
                        OpacityAnimator { target: zed; to: 0; duration: 1900 }
                    }
                }
            }
        }
    }

    // ── Emotes, over the head ────────────────────────────────────────────────
    // Drawn in QML (text glyphs and two small canvases), never from the game's
    // art. One at a time; `emote()` names it, `emoteTimer` clears it, and the
    // marks' own models are rebuilt on every call so a repeat starts again.
    Item {
        id: emoteLayer

        // The feet stay put; the marks are placed around the top of the body.
        // A host that gives the body the whole item (the companion in the panel
        // and on the desktop) has no room above the head, and it clips: there
        // the marks start lower, over the head, so none is cut off. `u` is the
        // body height, the unit every mark is measured in.
        readonly property real headTop: Act.emoteHead(actor.feetY, actor.bodyPx)

        x: actor.feetX
        y: headTop + body.lift
        width: 0
        height: 0
        visible: actor.emoteShown
        scale: actor.emotePlan ? Number(actor.emotePlan.scale) : 1
        transformOrigin: Item.Bottom

        readonly property real u: Math.max(1, actor.bodyPx)
        readonly property var plan: actor.emotePlan
        readonly property int ms: plan ? Number(plan.ms) : 0
        // A fresh array on every call: a repeated emote restarts its marks.
        readonly property var marks: {
            const token = actor.emoteToken;
            return token >= 0 ? Act.emoteMarks(actor.emotePlan) : [];
        }
        readonly property color heartColor: "#ff7aa8"
        readonly property color sparkColor: "#ffe9a3"
        readonly property color starColor: "#ffe066"

        // Love: two or three small hearts rising and fading.
        Repeater {
            model: actor.emoteName === "love" ? emoteLayer.marks : []
            Text {
                id: heart
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                text: "♥"
                color: emoteLayer.heartColor
                font.pixelSize: Math.max(9, u * 0.20 * Number(modelData.size || 1))
                x: Number(modelData.dx) * u - width / 2
                y: u * 0.04
                opacity: 0
                SequentialAnimation {
                    running: true
                    PauseAnimation { duration: Number(heart.modelData.delay || 0) }
                    PropertyAction { target: heart; property: "opacity"; value: 1 }
                    ParallelAnimation {
                        YAnimator { target: heart; to: -heart.u * Number(heart.modelData.rise || 0.30)
                                   duration: Math.max(300, heart.ms - 500); easing.type: Easing.OutQuad }
                        SequentialAnimation {
                            PauseAnimation { duration: Math.max(0, heart.ms - 900) }
                            OpacityAnimator { target: heart; to: 0; duration: 380 }
                        }
                    }
                }
            }
        }

        // Happy and greet: a short sparkle burst, plus the unit's win pose.
        Repeater {
            model: actor.emoteName === "happy" || actor.emoteName === "greet" ? emoteLayer.marks : []
            Text {
                id: spark
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                text: "✦"
                color: emoteLayer.sparkColor
                font.pixelSize: Math.max(8, u * 0.16 * Number(modelData.size || 1))
                x: Number(modelData.dx) * u - width / 2
                y: u * 0.02
                opacity: 0
                SequentialAnimation {
                    running: true
                    PauseAnimation { duration: Number(spark.modelData.delay || 0) }
                    PropertyAction { target: spark; property: "opacity"; value: 1 }
                    ParallelAnimation {
                        YAnimator { target: spark; to: -spark.u * Number(spark.modelData.rise || 0.26)
                                   duration: Math.max(300, spark.ms - 500); easing.type: Easing.OutCubic }
                        XAnimator { target: spark
                                   to: Number(spark.modelData.dx) * spark.u * 1.35 - spark.width / 2
                                   duration: Math.max(300, spark.ms - 500); easing.type: Easing.OutCubic }
                        SequentialAnimation {
                            PauseAnimation { duration: Math.max(0, spark.ms - 900) }
                            OpacityAnimator { target: spark; to: 0; duration: 380 }
                        }
                    }
                }
            }
        }

        // Alert: the gold "!" pops in with a bounce.
        Repeater {
            model: actor.emoteName === "alert" ? emoteLayer.marks : []
            Item {
                id: alertMark
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                width: Math.max(11, u * 0.30)
                height: width
                x: u * 0.14
                y: -u * 0.34
                opacity: 0
                scale: 0.3
                Rectangle {
                    anchors.fill: parent
                    radius: width / 2
                    color: "#f5c542"
                    border.width: 1
                    border.color: "#2a1c00"
                }
                Text {
                    anchors.centerIn: parent
                    text: "!"
                    color: "#2a1c00"
                    font.bold: true
                    font.pixelSize: parent.height * 0.72
                }
                SequentialAnimation {
                    running: true
                    PropertyAction { target: alertMark; property: "opacity"; value: 1 }
                    ScaleAnimator { target: alertMark; to: 1.25
                                    duration: 150; easing.type: Easing.OutBack }
                    ScaleAnimator { target: alertMark; to: 0.94; duration: 90 }
                    ScaleAnimator { target: alertMark; to: 1.0; duration: 90 }
                    PauseAnimation { duration: Math.max(0, alertMark.ms - 750) }
                    OpacityAnimator { target: alertMark; to: 0; duration: 220 }
                }
            }
        }

        // Dizzy: three stars circling the head for two seconds.
        Item {
            id: dizzy
            visible: actor.emoteName === "dizzy"
            x: 0
            y: -emoteLayer.u * 0.16
            width: 0
            height: 0
            RotationAnimator {
                target: dizzy
                running: dizzy.visible
                from: 0
                to: 360
                duration: Math.max(500, emoteLayer.ms)
                loops: Animation.Infinite
            }
            Repeater {
                model: actor.emoteName === "dizzy" ? emoteLayer.marks : []
                Text {
                    required property var modelData
                    readonly property real u: emoteLayer.u
                    text: "★"
                    color: emoteLayer.starColor
                    font.pixelSize: Math.max(7, u * 0.14)
                    x: Number(modelData.dx) * u - width / 2
                    y: Number(modelData.dy) * u - height / 2
                }
            }
        }

        // Annoyed: the small anger vein throbs.
        Repeater {
            model: actor.emoteName === "annoyed" ? emoteLayer.marks : []
            Item {
                id: angerMark
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                width: Math.max(10, u * 0.30)
                height: width
                x: u * 0.16
                y: -u * 0.32
                opacity: 0
                Shape {
                    id: angerArt
                    anchors.fill: parent
                    preferredRendererType: Shape.CurveRenderer
                    readonly property real w: width
                    readonly property real h: height
                    ShapePath {
                        strokeColor: "#ff5a3c"
                        strokeWidth: Math.max(2, angerArt.w * 0.10)
                        capStyle: ShapePath.RoundCap
                        fillColor: "transparent"
                        // Four short veins, each a quadratic curve bending out
                        // from a ring around the centre.
                        PathMove { x: angerArt.w * 0.5 + 0.113137 * angerArt.w
                                   y: angerArt.h * 0.5 + 0.113137 * angerArt.h }
                        PathQuad { controlX: angerArt.w * 0.5 + 0.105985 * angerArt.w
                                   controlY: angerArt.h * 0.5 + 0.304058 * angerArt.h
                                   x: angerArt.w * 0.5 + 0.325269 * angerArt.w
                                   y: angerArt.h * 0.5 + 0.325269 * angerArt.h }
                        PathMove { x: angerArt.w * 0.5 - 0.113137 * angerArt.w
                                   y: angerArt.h * 0.5 + 0.113137 * angerArt.h }
                        PathQuad { controlX: angerArt.w * 0.5 - 0.304058 * angerArt.w
                                   controlY: angerArt.h * 0.5 + 0.105985 * angerArt.h
                                   x: angerArt.w * 0.5 - 0.325269 * angerArt.w
                                   y: angerArt.h * 0.5 + 0.325269 * angerArt.h }
                        PathMove { x: angerArt.w * 0.5 - 0.113137 * angerArt.w
                                   y: angerArt.h * 0.5 - 0.113137 * angerArt.h }
                        PathQuad { controlX: angerArt.w * 0.5 - 0.105985 * angerArt.w
                                   controlY: angerArt.h * 0.5 - 0.304058 * angerArt.h
                                   x: angerArt.w * 0.5 - 0.325269 * angerArt.w
                                   y: angerArt.h * 0.5 - 0.325269 * angerArt.h }
                        PathMove { x: angerArt.w * 0.5 + 0.113137 * angerArt.w
                                   y: angerArt.h * 0.5 - 0.113137 * angerArt.h }
                        PathQuad { controlX: angerArt.w * 0.5 + 0.304058 * angerArt.w
                                   controlY: angerArt.h * 0.5 - 0.105985 * angerArt.h
                                   x: angerArt.w * 0.5 + 0.325269 * angerArt.w
                                   y: angerArt.h * 0.5 - 0.325269 * angerArt.h }
                    }
                }
                SequentialAnimation {
                    running: true
                    PropertyAction { target: angerMark; property: "opacity"; value: 1 }
                    SequentialAnimation {
                        loops: 2
                        ScaleAnimator { target: angerMark; to: 1.20
                                        duration: 110; easing.type: Easing.OutQuad }
                        ScaleAnimator { target: angerMark; to: 0.92; duration: 140 }
                    }
                    ScaleAnimator { target: angerMark; to: 1.0; duration: 100 }
                    PauseAnimation { duration: Math.max(0, angerMark.ms - 800) }
                    OpacityAnimator { target: angerMark; to: 0; duration: 200 }
                }
            }
        }

        // Sleep: the existing "z"s, rising one after the other.
        Repeater {
            model: actor.emoteName === "sleep" ? emoteLayer.marks : []
            Text {
                id: emoteZed
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                text: "z"
                color: Kirigami.Theme.disabledTextColor
                font.bold: true
                font.pixelSize: Math.max(8, u * 0.18 * Number(modelData.size || 1))
                x: Number(modelData.dx) * u - width / 2
                y: u * 0.04
                opacity: 0
                SequentialAnimation {
                    running: true
                    PauseAnimation { duration: Number(emoteZed.modelData.delay || 0) }
                    PropertyAction { target: emoteZed; property: "opacity"; value: 1 }
                    ParallelAnimation {
                        YAnimator { target: emoteZed; to: -emoteZed.u * Number(emoteZed.modelData.rise || 0.24)
                                   duration: Math.max(400, emoteZed.ms - 700); easing.type: Easing.OutQuad }
                        SequentialAnimation {
                            PauseAnimation { duration: Math.max(0, emoteZed.ms - 1100) }
                            OpacityAnimator { target: emoteZed; to: 0; duration: 500 }
                        }
                    }
                }
            }
        }

        // Gulp: a sweat drop sliding down the temple.
        Repeater {
            model: actor.emoteName === "gulp" ? emoteLayer.marks : []
            Shape {
                id: sweat
                required property var modelData
                readonly property real u: emoteLayer.u
                readonly property int ms: emoteLayer.ms
                width: Math.max(6, u * 0.14)
                height: width * 1.5
                x: u * 0.24
                y: -u * 0.02
                opacity: 0
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    fillColor: "#9ad8ff"
                    strokeWidth: -1
                    PathMove { x: sweat.width / 2; y: 0 }
                    PathQuad { controlX: sweat.width; controlY: sweat.height * 0.55
                               x: sweat.width / 2; y: sweat.height }
                    PathQuad { controlX: 0; controlY: sweat.height * 0.55
                               x: sweat.width / 2; y: 0 }
                }
                ShapePath {
                    fillColor: "#ffffff"
                    strokeWidth: -1
                    PathAngleArc {
                        centerX: sweat.width * 0.38; centerY: sweat.height * 0.55
                        radiusX: sweat.width * 0.10; radiusY: sweat.width * 0.10
                        startAngle: 0; sweepAngle: 360
                    }
                }
                SequentialAnimation {
                    running: true
                    PauseAnimation { duration: Number(sweat.modelData.delay || 0) }
                    PropertyAction { target: sweat; property: "opacity"; value: 1 }
                    ParallelAnimation {
                        YAnimator { target: sweat; to: sweat.u * 0.24
                                   duration: Math.max(300, sweat.ms - 300); easing.type: Easing.InQuad }
                        SequentialAnimation {
                            PauseAnimation { duration: Math.max(0, sweat.ms - 500) }
                            OpacityAnimator { target: sweat; to: 0; duration: 300 }
                        }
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
