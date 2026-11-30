// The companion: the original Coucou's liveliness, worn by the FFBE leader.
//
// Mochi's reactions are kept (greet, squash on a slap, a dizzy spin after three,
// the gulp, hearts, stars, sparks, sweat and sleeping z's). Its face cannot be
// transplanted onto a sprite, so each reaction also plays the unit's own sheet
// for that mood: its victory pose, its jump, its fall.

import QtQuick
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

Item {
    id: companion

    property var animations: null
    property string sheetBase: ""
    property string labState: "idle"
    property bool playing: true
    property bool asleep: false
    property bool interactive: true
    property bool iconFit: false
    readonly property bool ready: sprite.ready

    // The current reaction, "" when none.
    property string mood: ""
    readonly property string shownMood: mood !== "" ? mood : (asleep ? "sleep" : "")
    property var slapTimes: []

    implicitWidth: sprite.implicitWidth

    function react(name) {
        // Dizzy runs its course, as in the original.
        if (mood === "dizzy" && name !== "dizzy") return;
        const spec = Lab.MOODS[name];
        if (!spec) return;
        mood = name;
        moodTimer.interval = spec.ms;
        moodTimer.restart();
        if (name === "greet") hop.restart();
        else if (name === "happy") { hop.restart(); burst.fire(7); }
        else if (name === "love") burst.fire(6);
        else if (name === "alert") { hop.restart(); burst.fire(1); }
        else if (name === "annoyed") { squash.restart(); burst.fire(2); }
        else if (name === "dizzy") { roll.restart(); burst.fire(8); }
        else if (name === "gulp") { gulp.restart(); burst.fire(4); }
    }

    /** A reaction the user caused here, for whoever plays its sound. */
    signal poked(string mood)

    function poke() {
        const r = Lab.slap(slapTimes, Date.now());
        slapTimes = r.times;
        react(r.dizzy ? "dizzy" : "annoyed");
        poked(r.dizzy ? "dizzy" : "annoyed");
    }

    Timer { id: moodTimer; onTriggered: companion.mood = "" }

    // ── The body ─────────────────────────────────────────────────────────────
    Item {
        id: body
        anchors.fill: parent
        property real lift: 0
        property real sx: 1
        property real sy: 1
        property real breath: 1
        property real turn: 0
        transform: [
            Scale { origin.x: body.width / 2; origin.y: body.height; xScale: body.sx; yScale: body.sy * body.breath },
            Rotation { origin.x: body.width / 2; origin.y: body.height * 0.6; angle: body.turn },
            Translate { y: body.lift }
        ]

        LeaderSprite {
            id: sprite
            anchors.fill: parent
            animations: companion.animations
            iconFit: companion.iconFit
            sheetBase: companion.sheetBase
            state_: companion.labState
            forcedAnim: Lab.moodSheet(companion.shownMood, companion.animations)
            playing: companion.playing
        }
    }

    // Breathing, slower while asleep.
    SequentialAnimation {
        running: companion.playing && companion.visible && companion.ready
        loops: Animation.Infinite
        NumberAnimation { target: body; property: "breath"; to: 1.035; duration: companion.asleep ? 1900 : 1200; easing.type: Easing.InOutSine }
        NumberAnimation { target: body; property: "breath"; to: 1.0; duration: companion.asleep ? 1900 : 1200; easing.type: Easing.InOutSine }
    }

    SequentialAnimation {
        id: hop
        NumberAnimation { target: body; property: "lift"; to: -companion.height * 0.16; duration: 180; easing.type: Easing.OutQuad }
        NumberAnimation { target: body; property: "lift"; to: 0; duration: 320; easing.type: Easing.OutBounce }
    }
    // Squash and gulp use the original's keyframes (engine.ts).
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
        NumberAnimation { target: body; property: "turn"; from: 0; to: 720; duration: 1100; easing.type: Easing.InOutQuad }
        PropertyAction { target: body; property: "turn"; value: 0 }
        SequentialAnimation {
            loops: 3
            NumberAnimation { target: body; property: "turn"; to: 9; duration: 180 }
            NumberAnimation { target: body; property: "turn"; to: -9; duration: 360 }
            NumberAnimation { target: body; property: "turn"; to: 0; duration: 180 }
        }
    }

    // ── Particles ────────────────────────────────────────────────────────────
    Item {
        id: burst
        anchors.fill: parent

        function fire(count) {
            const kind = Lab.MOODS[companion.shownMood] ? Lab.MOODS[companion.shownMood].particle : "";
            if (!kind || !companion.playing) return;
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
        running: companion.shownMood === "sleep" && companion.playing && companion.visible
        repeat: true
        triggeredOnStart: true
        onTriggered: burst.fire(1)
    }

    // Click to poke it; rest the pointer on it and it takes to you.
    MouseArea {
        anchors.fill: parent
        enabled: companion.interactive
        hoverEnabled: companion.interactive
        onClicked: companion.poke()
        onEntered: affection.restart()
        onExited: affection.stop()
        Timer { id: affection; interval: 1900; onTriggered: if (companion.mood === "") { companion.react("love"); companion.poked("love") } }
    }
}
