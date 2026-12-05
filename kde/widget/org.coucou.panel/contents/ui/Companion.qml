// The companion: the original Coucou's liveliness, worn by an FFBE unit.
//
// Its state picks the looping sheet (working, waiting, done, idle) and the
// original motion plays on top of it: an idle breathing bounce, a hop and a "!"
// badge for a request, a win hop, a lying frame with "z"s asleep. The marks
// over the head (hearts, sparkles, "!", dizzy stars, a sweat drop, the anger
// vein) are the Actor's emote layer, the same one battle units use. Reactions
// arrive from the daemon (`Reaction`) or the model; the sheet fades in 120 ms
// and keeps its anchor, so sheets of different cell sizes never jump.
//
// Motion is deliberately cheap: the breathing and sway come from one 8 Hz
// timer, never from a continuous animation, and everything stops when the
// companion is not visible, the screen is locked, or the level is "off".
pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/anim.js" as Anim

Item {
    id: companion

    // Which instance this is, for the scenario logs only ("panel", "popup",
    // "desktop"). It never changes behaviour.
    property string tag: "companion"
    property var animations: null
    property string sheetBase: ""
    property string state_: "idle"
    property bool asleep: false
    // full | calm | off
    property string level: "full"
    // Whether the host is allowed to animate (visible, screen unlocked).
    property bool playing: true
    property bool iconFit: false
    // Sheets face left; the desktop companion mirrors its walk to the right.
    property bool mirrored: false
    // A poke and a drag are for the popup's larger one; the desktop companion
    // has its own pointer handling.
    property bool interactive: false

    // The current reaction, "" when none.
    property string mood: ""
    // A host's deliberate playback rate for the sheets (the panel's miniature
    // runs slower to stay inside the idle CPU budget); 1 is the sheet's own.
    property real speed: 1
    // A sheet a host forces (the desktop companion's walk and win); "" is none.
    property string sheetOverride: ""
    readonly property string shownMood: mood !== "" ? mood : (asleep ? "sleep" : "")
    readonly property bool ready: sprite.ready

    readonly property bool moving: playing && visible && Anim.animates(level) && ready
    readonly property string forcedSheet: (sheetOverride !== "" && animations && animations[sheetOverride])
        ? sheetOverride
        : (shownMood !== "" && animations ? Anim.sheetFor(state_, shownMood, animations, asleep) : "")
    readonly property bool showBadge: ready && (state_ === "blocked" || shownMood === "alert")
                                       && Anim.animates(level) && emotes.emoteName !== "alert"

    implicitWidth: sprite.implicitWidth

    signal poked()
    signal pokeDizzy()

    property var pokeTimes: []

    function react(name) {
        // Dizzy runs its course, as in the original.
        if (mood === "dizzy" && name !== "dizzy")
            return;
        const wanted = String(name);
        // Wake has no sheet of its own: a hop, and no mark above the head.
        if (wanted === "wake") {
            companion.mood = "";
            hop.restart();
            emotes.emote(wanted);
            console.warn("COUCOU " + JSON.stringify({ ev: "mood", mood: wanted,
                                                       tag: companion.tag,
                                                       shown: companion.moving }));
            return;
        }
        const spec = Logic.MOODS[wanted];
        if (!spec)
            return;
        mood = wanted;
        moodTimer.interval = Math.max(400, spec.ms);
        moodTimer.restart();
        // The marks over the head come from the Actor's emote layer; the body
        // answers with the original's own motion.
        emotes.emote(wanted);
        console.warn("COUCOU " + JSON.stringify({ ev: "mood", mood: wanted,
                                                   tag: companion.tag,
                                                   shown: companion.moving }));
        if (!companion.moving)
            return;
        if (wanted === "happy" || wanted === "greet" || wanted === "love" || wanted === "alert")
            hop.restart();
        else if (wanted === "gulp")
            gulp.restart();
        else if (wanted === "annoyed")
            squash.restart();
        else if (wanted === "dizzy")
            roll.restart();
    }

    /** A left click on the body: a reaction and a sound; three in 1.7 s dizzy. */
    function poke() {
        if (!playing)
            return;
        const result = Anim.poke(companion.pokeTimes, Date.now());
        companion.pokeTimes = result.times;
        poked();
        if (result.dizzy) {
            react("dizzy");
            pokeDizzy();
            return;
        }
        // A poke is the original's slap: squash, a short annoyed face.
        if (companion.moving)
            squash.restart();
        react("annoyed");
    }

    Timer { id: moodTimer; onTriggered: companion.mood = "" }

    // Entering a state that asks for attention plays the matching reaction.
    onState_Changed: {
        if (!companion.moving)
            return;
        if (companion.state_ === "blocked" && companion.mood === "")
            companion.react("alert");
        else if (companion.state_ === "error" && companion.mood === "")
            companion.react("annoyed");
        else if (companion.state_ === "done" && companion.mood === "")
            companion.react("happy");
    }

    // ── The body ─────────────────────────────────────────────────────────────
    Item {
        id: body
        anchors.fill: parent
        property real lift: 0
        property real sx: 1
        property real sy: 1
        property real breath: 1
        property real turn: 0
        // Follows a drag in the popup; springs back on release.
        property real tilt: 0
        transform: [
            Scale { origin.x: body.width / 2; origin.y: body.height; xScale: body.sx; yScale: body.sy * body.breath },
            Rotation { origin.x: body.width / 2; origin.y: body.height * 0.6; angle: body.turn + body.tilt },
            Translate { y: body.lift }
        ]

        LeaderSprite {
            id: sprite
            anchors.fill: parent
            animations: companion.animations
            iconFit: companion.iconFit
            sheetBase: companion.sheetBase
            state_: companion.state_
            forcedAnim: companion.forcedSheet
            playing: companion.playing && Anim.animates(companion.level)
            speed: companion.speed * (companion.level === "calm" ? 1.6 : 1)
            mirrored: companion.mirrored
            fadeMs: Anim.animates(companion.level) ? 120 : 0
        }

        // The "!" of a request, above the head, as the original's badge.
        Item {
            id: badge
            visible: companion.showBadge
            width: Math.max(12, companion.height * 0.24)
            height: width
            x: companion.width * 0.62
            y: companion.height * 0.02
            opacity: visible ? 1 : 0
            Behavior on opacity { OpacityAnimator { duration: 120 } }
            Rectangle {
                anchors.centerIn: parent
                width: parent.width
                height: parent.width
                radius: width / 2
                color: Kirigami.Theme.negativeTextColor
                border.width: 1
                border.color: Kirigami.Theme.backgroundColor
                Text {
                    anchors.centerIn: parent
                    text: "!"
                    color: Kirigami.Theme.backgroundColor
                    font.bold: true
                    font.pixelSize: badge.width * 0.7
                }
            }
        }

        // Emotes are drawn by the same Actor that draws battle units, with no
        // unit of its own: only its layer over the head shows. The body's own
        // motion (hop, squash, gulp, roll) stays here.
        Actor {
            id: emotes
            anchors.fill: parent
            unit: null
            density: Math.max(0.01, companion.height / 70)
            level: companion.level
            playing: companion.moving
            emoteMovesBody: false
        }
    }

    // Breathing and the working sway ride on the sheet's own frame changes
    // (one repaint per frame, not two clocks); only a still sheet needs the
    // slow 4 Hz timer below.
    function motionTick() {
        const now = Date.now() % 1000000;
        body.breath = Anim.breathAt(now, companion.level, companion.asleep);
        if (companion.shownMood === "" && !roll.running) {
            if (companion.state_ === "working")
                body.turn = Math.sin(now / 900) * (companion.level === "calm" ? 1.5 : 3);
            else if (body.turn !== 0)
                body.turn = 0;
        }
    }

    Connections {
        target: sprite
        function onFrameChanged() {
            if (companion.moving)
                companion.motionTick();
        }
    }

    Timer {
        // Only for a one-frame sheet: no frame clock, so breathe slowly.
        interval: 250
        repeat: true
        running: companion.moving && companion.level !== "off"
                 && (sprite.anim === null || sprite.anim.count <= 1)
        onTriggered: companion.motionTick()
    }

    SequentialAnimation {
        id: hop
        NumberAnimation { target: body; property: "lift"; to: -companion.height * 0.16; duration: 180; easing.type: Easing.OutQuad }
        NumberAnimation { target: body; property: "lift"; to: 0; duration: 320; easing.type: Easing.OutBounce }
    }
    ParallelAnimation {
        id: squash
        SequentialAnimation {
            NumberAnimation { target: body; property: "sy"; to: 0.78; duration: 70; easing.type: Easing.OutQuad }
            NumberAnimation { target: body; property: "sy"; to: 1.1; duration: 130; easing.type: Easing.OutQuad }
            NumberAnimation { target: body; property: "sy"; to: 1.0; duration: 170; easing.type: Easing.InOutQuad }
        }
        SequentialAnimation {
            NumberAnimation { target: body; property: "sx"; to: 1.16; duration: 70; easing.type: Easing.OutQuad }
            NumberAnimation { target: body; property: "sx"; to: 0.95; duration: 130; easing.type: Easing.OutQuad }
            NumberAnimation { target: body; property: "sx"; to: 1.0; duration: 170; easing.type: Easing.InOutQuad }
        }
    }
    ParallelAnimation {
        id: gulp
        SequentialAnimation {
            NumberAnimation { target: body; property: "sy"; to: 0.78; duration: 80 }
            NumberAnimation { target: body; property: "sy"; to: 1.18; duration: 130 }
            NumberAnimation { target: body; property: "sy"; to: 1.0; duration: 220; easing.type: Easing.OutBack }
        }
        SequentialAnimation {
            NumberAnimation { target: body; property: "sx"; to: 1.28; duration: 80 }
            NumberAnimation { target: body; property: "sx"; to: 0.92; duration: 130 }
            NumberAnimation { target: body; property: "sx"; to: 1.0; duration: 220; easing.type: Easing.OutBack }
        }
    }
    SequentialAnimation {
        id: roll
        // The 8 Hz timer owns `turn` while the mood is clear; a roll keeps it
        // until it is done, then hands it back at 0.
        NumberAnimation { target: body; property: "turn"; from: 0; to: 720; duration: 1100; easing.type: Easing.InOutQuad }
        PropertyAction { target: body; property: "turn"; value: 0 }
        SequentialAnimation {
            loops: 3
            NumberAnimation { target: body; property: "turn"; to: 9; duration: 180 }
            NumberAnimation { target: body; property: "turn"; to: -9; duration: 360 }
            NumberAnimation { target: body; property: "turn"; to: 0; duration: 180 }
        }
    }

    // A drag in the popup tilts the body and springs back with a wobble.
    SequentialAnimation {
        id: wobble
        loops: 3
        NumberAnimation { target: body; property: "tilt"; to: -7; duration: 90 }
        NumberAnimation { target: body; property: "tilt"; to: 7; duration: 180 }
    }

    DragHandler {
        id: drag
        enabled: companion.interactive && companion.playing
        target: null
        onActiveChanged: {
            if (drag.active) {
                wobble.stop();
            } else {
                wobble.restart();
            }
        }
        onTranslationChanged: {
            if (!drag.active)
                return;
            body.tilt = Math.max(-14, Math.min(14, -drag.translation.x / 6));
        }
    }

    TapHandler {
        enabled: companion.interactive && companion.playing
        acceptedButtons: Qt.LeftButton
        gesturePolicy: TapHandler.WithinBounds
        onTapped: companion.poke()
    }

    // ── Particles ────────────────────────────────────────────────────────────
    Item {
        id: burst
        anchors.fill: parent

        function fire(count) {
            const kind = Logic.MOODS[companion.shownMood] ? Logic.MOODS[companion.shownMood].particle : "";
            if (!kind || !companion.moving)
                return;
            for (let i = 0; i < count; i++)
                particle.createObject(burst, { kind: kind, delay: i * 90 });
        }

        Component {
            id: particle
            Text {
                id: p
                property string kind: "star"
                property int delay: 0
                readonly property real startX: burst.width * (0.2 + Math.random() * 0.6)
                readonly property real startY: burst.height * (0.25 + Math.random() * 0.25)
                text: kind === "heart" ? "♥" : kind === "star" ? "★" : kind === "spark" ? "✦"
                    : kind === "sweat" ? "•" : kind === "alert" ? "!" : "z"
                color: kind === "heart" || kind === "alert" ? Kirigami.Theme.negativeTextColor
                     : kind === "star" ? Kirigami.Theme.neutralTextColor
                     : kind === "z" ? Kirigami.Theme.disabledTextColor
                     : Kirigami.Theme.highlightColor
                font.pixelSize: Math.max(7, burst.height * (kind === "alert" ? 0.34 : 0.17))
                font.bold: true
                x: startX
                y: startY
                opacity: 0
                SequentialAnimation {
                    running: true
                    PauseAnimation { duration: p.delay }
                    PropertyAction { target: p; property: "opacity"; value: 1 }
                    ParallelAnimation {
                        NumberAnimation { target: p; property: "y"; to: p.startY - burst.height * 0.3; duration: 1100; easing.type: Easing.OutQuad }
                        NumberAnimation { target: p; property: "x"; to: p.startX + (Math.random() - 0.5) * burst.width * 0.35; duration: 1100 }
                        NumberAnimation { target: p; property: "opacity"; to: 0; duration: 1100; easing.type: Easing.InQuad }
                    }
                    ScriptAction { script: p.destroy() }
                }
            }
        }
    }

    Timer {
        interval: 1400
        running: companion.shownMood === "sleep" && companion.moving
        repeat: true
        triggeredOnStart: true
        onTriggered: burst.fire(1)
    }
}
