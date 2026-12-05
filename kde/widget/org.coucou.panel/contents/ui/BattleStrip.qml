// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// One session as a battle, after the game's battle screen: a wide, short strip
// with a battle ground behind, the session's unit on the right (units face
// left) and a foe on the left. The fight is the session:
//
//   working            a foe stands there; every new step is an attack: the
//                      unit dashes in, strikes, the step's first word floats
//                      up like a damage number, and it hops back
//   waiting for you    the unit guards under a bobbing "!", the foe presses
//   finished, unseen   the foe falls, the unit cheers
//   error              the unit kneels, the foe attacks
//   idle               no encounter: the unit rests alone on a dimmed ground
//
// The words stay readable on the left, over a dark fall-off. No art ships with
// the widget: units, foes and grounds come from Mission Control (Units.qml).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/actor.js" as Act

Item {
    id: strip

    property var session: null
    property var units: null
    property string unitDir: ""
    property string level: "full"
    property bool playing: true
    property bool dimmed: false
    property int order: 0
    property string workspaceLabel: ""
    // Appear at once (a strip scrolled into view), without the entrance.
    property bool instant: false
    // As the head of the session's page: not a button, room on the left for
    // the way back, and the foe's bar (how much of the context is left).
    property bool interactive: true
    property real textInset: 0
    property real foeHp: -1
    // How opaque the window and its art are (0 to 1); the fighters and words stay solid.
    property real backdrop: 1
    // A slim strip: the fight and two lines of words, no last step.
    property bool compact: false

    signal opened()

    readonly property string state_: session ? String(session.state || "idle") : "idle"
    readonly property bool unseen: state_ === "done" && session && session.seen === false
    readonly property var fight: Act.battle(state_, session ? session.blockedOn : null, session ? session.seen : true)
    readonly property var meeting: Act.encounter(session ? String(session.id) : "", units ? units.pool : null)
    readonly property bool moving: playing && level !== "off"
    readonly property color tone: state_ === "blocked" ? "#f5c542"
                                : state_ === "error" ? "#ff8b8b"
                                : state_ === "working" ? "#7dffb0"
                                : unseen ? "#fff2b8" : "#a9b7d6"

    function stateLabel() {
        if (state_ === "working") return i18n("In battle");
        if (state_ === "blocked") return i18n("Waiting for you");
        if (state_ === "done") return unseen ? i18n("Victory") : i18n("Resting");
        if (state_ === "error") return i18n("Down");
        if (state_ === "gone") return i18n("Gone");
        return i18n("Resting");
    }

    implicitHeight: Kirigami.Units.gridUnit * (strip.compact ? 3.1 : 5.4)
    opacity: 0
    Component.onCompleted: {
        if (units) units.loadPool();
        if (instant) { slide = 0; opacity = dimmed ? 0.55 : 1; } else enter.start();
    }

    // Strips come in one after another, as the game's menu rows do.
    property real slide: 14
    transform: Translate { x: strip.slide }
    SequentialAnimation {
        id: enter
        PauseAnimation { duration: Math.max(0, Math.min(strip.order, 12)) * 35 }
        ParallelAnimation {
            OpacityAnimator { target: strip; to: strip.dimmed ? 0.55 : 1; duration: 220 }
            NumberAnimation { target: strip; property: "slide"; to: 0; duration: 320; easing.type: Easing.OutCubic }
        }
    }

    // ── The window: the game's frame (a light rule with an ink line inside) ──
    Rectangle {
        id: frame
        anchors.fill: parent
        radius: 7
        color: Qt.alpha("#06183a", strip.backdrop)
        border.width: 1.5
        border.color: strip.state_ === "blocked" ? "#f5c542"
                    : hover.hovered ? "#eef2fb" : Qt.alpha("#c9d3e6", 0.75)
        Behavior on border.color { ColorAnimation { duration: 160 } }
        clip: true

        // The ground and its fall-off are fixed while the fighters move over
        // them, so they are drawn into one texture instead of being repainted
        // with every frame of the fight.
        Item {
            anchors.fill: parent
            layer.enabled: true
            layer.smooth: true

            // The ground: a wide band of the battle background around its horizon.
            Image {
                id: ground
                width: parent.width
                height: sourceSize.width > 0 ? width * sourceSize.height / sourceSize.width : 0
                y: -height * 0.5 + parent.height * 0.42
                source: strip.units && strip.meeting.background ? strip.units.backgroundUrl(strip.meeting.background) : ""
                asynchronous: true
                cache: true
                smooth: true
                opacity: status === Image.Ready ? (strip.fight.live ? 0.95 : 0.5) * strip.backdrop : 0
                Behavior on opacity { OpacityAnimator { duration: 400 } }
            }
            // Words on the left stay readable: the ground falls off into the frame's navy.
            Rectangle {
                anchors.fill: parent
                opacity: 0.35 + 0.65 * strip.backdrop
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: "#f2041430" }
                    GradientStop { position: 0.34; color: "#d9041430" }
                    GradientStop { position: 0.6; color: "#33041430" }
                    GradientStop { position: 1; color: "#00041430" }
                }
            }
        }
        // The ink line inside the frame.
        Rectangle {
            anchors.fill: parent
            anchors.margins: 1.5
            radius: 5.5
            color: "transparent"
            border.width: 1
            border.color: "#001030"
        }
        scale: tap.pressed ? 0.992 : 1
        Behavior on scale { ScaleAnimator { duration: 80 } }
    }

    // ── The battle, on the right ────────────────────────────────────────────
    Item {
        id: field
        anchors.fill: parent
        anchors.margins: 3
        clip: true

        readonly property real floor: height - 5
        readonly property real unitHome: width - Kirigami.Units.gridUnit * 3.2
        readonly property real foeHome: width * 0.56
        readonly property real density: 0.58

        Actor {
            id: foe
            x: field.foeHome - width / 2
            y: field.floor - height
            unit: strip.units && strip.meeting.enemy ? strip.units.enemyFor(strip.meeting.enemy.dir) : null
            // Foes face right in their art? They stand on the left and face the party.
            density: Math.min(0.9, field.height * 0.8 / Math.max(40, sourceHeight))
            state_: "idle"
            level: strip.level
            playing: strip.moving && strip.fight.foe !== "none"
            visible: strip.fight.foe !== "none" || opacity > 0.01
            opacity: strip.fight.foe === "none" ? 0 : strip.fight.foe === "defeated" ? 0 : 1
            Behavior on opacity { OpacityAnimator { duration: strip.fight.foe === "defeated" ? 900 : 350 } }
            property real knock: 0
            transform: Translate { x: foe.knock; y: strip.fight.foe === "defeated" ? 6 : 0 }
            // Struck: white for a moment, pushed back, then back in place.
            SequentialAnimation {
                id: struck
                NumberAnimation { target: foe; property: "knock"; to: -7; duration: 60 }
                NumberAnimation { target: foe; property: "knock"; to: 0; duration: 180; easing.type: Easing.OutBack }
            }
        }
        Rectangle {
            id: hitFlash
            x: foe.x; y: foe.y; width: foe.width; height: foe.height
            radius: width / 3
            color: "white"
            opacity: 0
        }

        Actor {
            id: hero
            property real dash: 0
            x: field.unitHome - width / 2 - dash
            y: field.floor - height
            unit: strip.units ? strip.units.unitFor(strip.unitDir) : null
            density: Math.min(0.9, field.height * 0.84 / Math.max(40, sourceHeight))
            state_: strip.fight.unit
            level: strip.level
            playing: strip.moving && (strip.fight.live || hover.hovered)
        }

        // The step, floating up over the foe the way damage does.
        Text {
            id: hit
            x: foe.x + foe.width / 2 - width / 2
            property real rise: 0
            y: foe.y - 4 - rise
            opacity: 0
            color: "#fff2b8"
            style: Text.Outline
            styleColor: "#000000"
            font.bold: true
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.78)
        }

        // One attack: dash in, strike, the word and the flash, hop back.
        SequentialAnimation {
            id: attack
            NumberAnimation { target: hero; property: "dash"; to: Math.max(0, field.unitHome - field.foeHome - Kirigami.Units.gridUnit * 3); duration: 300; easing.type: Easing.OutCubic }
            ScriptAction { script: hero.playOnce("atk", 900) }
            PauseAnimation { duration: 380 }
            ScriptAction { script: { struck.restart(); flashOut.restart(); floatUp.restart(); } }
            PauseAnimation { duration: 520 }
            NumberAnimation { target: hero; property: "dash"; to: 0; duration: 300; easing.type: Easing.InQuad }
        }
        SequentialAnimation {
            id: flashOut
            OpacityAnimator { target: hitFlash; to: 0.6; duration: 40 }
            OpacityAnimator { target: hitFlash; to: 0; duration: 120 }
        }
        ParallelAnimation {
            id: floatUp
            NumberAnimation { target: hit; property: "rise"; from: 0; to: 22; duration: 700; easing.type: Easing.OutCubic }
            SequentialAnimation {
                OpacityAnimator { target: hit; to: 1; duration: 90 }
                PauseAnimation { duration: 380 }
                OpacityAnimator { target: hit; to: 0; duration: 230 }
            }
            SequentialAnimation {
                ScaleAnimator { target: hit; from: 0.85; to: 1.15; duration: 140 }
                ScaleAnimator { target: hit; to: 1; duration: 160 }
            }
        }

        // The foe presses while the unit waits or is down.
        Timer {
            interval: 3200
            repeat: true
            running: strip.moving && strip.fight.foe === "attacking" && foe.ready
            onTriggered: foe.playOnce("atk", 900)
        }
    }

    // A new step while working is an attack (not more than one every 2.2 s).
    property string lastStep: ""
    property double lastAttackAt: 0
    readonly property string stepNow: Act.stepKey(session)
    onStepNowChanged: {
        const first = strip.lastStep === "";
        strip.lastStep = strip.stepNow;
        if (first || strip.state_ !== "working" || !strip.moving || !hero.ready || !foe.ready)
            return;
        const now = Date.now();
        if (attack.running || now - strip.lastAttackAt < 2200)
            return;
        strip.lastAttackAt = now;
        const steps = strip.session.steps || [];
        hit.text = Act.hitLabel(steps[steps.length - 1]);
        attack.restart();
    }

    // ── The words, on the left ──────────────────────────────────────────────
    ColumnLayout {
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Kirigami.Units.largeSpacing * 1.5 + strip.textInset
        width: parent.width * 0.5 - strip.textInset
        spacing: 1

        Text {
            Layout.fillWidth: true
            text: strip.session ? String(strip.session.title || strip.session.harnessLabel || "") : ""
            textFormat: Text.PlainText
            color: "#eef2fb"
            style: Text.Outline
            styleColor: "#000000"
            font.family: Kirigami.Theme.defaultFont.family
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.8)
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Rectangle {
                implicitWidth: 7; implicitHeight: 7; radius: 3.5
                color: strip.tone
                SequentialAnimation on opacity {
                    running: strip.moving && (strip.state_ === "working" || strip.state_ === "blocked")
                    loops: Animation.Infinite
                    OpacityAnimator { to: 0.3; duration: 650; easing.type: Easing.InOutSine }
                    OpacityAnimator { to: 1; duration: 650; easing.type: Easing.InOutSine }
                }
            }
            Text {
                text: strip.stateLabel()
                color: strip.tone
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                font.weight: Font.DemiBold
                Behavior on color { ColorAnimation { duration: 180 } }
            }
            Text {
                Layout.fillWidth: true
                text: {
                    if (!strip.session) return "";
                    const parts = [String(strip.session.harnessLabel || strip.session.harness || "")];
                    if (strip.workspaceLabel !== "") parts.push(strip.workspaceLabel);
                    if (strip.session.lastActivity) parts.push(Logic.agoText(strip.session.lastActivity, Date.now()));
                    return parts.join("  ·  ");
                }
                textFormat: Text.PlainText
                color: "#a9b7d6"
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                elide: Text.ElideRight
            }
        }
        // Its task list in short: a gauge, the count, and what it is on.
        RowLayout {
            Layout.fillWidth: true
            visible: strip.session !== null && strip.session.tasks !== undefined && strip.session.tasks !== null
                     && Number(strip.session.tasks.total || 0) > 0
            spacing: Kirigami.Units.smallSpacing
            Rectangle {
                implicitWidth: Kirigami.Units.gridUnit * 3.2
                implicitHeight: 5
                radius: 2.5
                color: "#33ffffff"
                Rectangle {
                    height: parent.height
                    radius: 2.5
                    width: strip.session && strip.session.tasks
                           ? parent.width * Math.min(1, Number(strip.session.tasks.done || 0) / Math.max(1, Number(strip.session.tasks.total || 1))) : 0
                    color: "#f5c542"
                }
            }
            Text {
                text: strip.session && strip.session.tasks
                      ? Number(strip.session.tasks.done || 0) + "/" + Number(strip.session.tasks.total || 0) : ""
                color: "#ffe9a3"
                font.family: "monospace"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
            }
            Text {
                Layout.fillWidth: true
                visible: !strip.compact
                text: strip.session && strip.session.tasks ? String(strip.session.tasks.active || "") : ""
                textFormat: Text.PlainText
                color: "#c9d3e6"
                style: Text.Outline
                styleColor: "#000000"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
                elide: Text.ElideRight
            }
            Item { Layout.fillWidth: true; visible: strip.compact }
        }
        Text {
            Layout.fillWidth: true
            visible: text !== "" && !strip.compact
                     && !(strip.session && strip.session.tasks && String(strip.session.tasks.active || "") !== "")
            text: strip.session ? Logic.lastStep(strip.session) : ""
            textFormat: Text.PlainText
            color: "#7584a6"
            font.family: "monospace"
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
            elide: Text.ElideRight
        }
    }

    // The foe's name, small, under it, while there is an encounter.
    Text {
        visible: strip.fight.foe === "standing" || strip.fight.foe === "attacking"
        x: 3 + field.foeHome - width / 2
        y: strip.height - height - 4
        text: strip.meeting.enemy ? String(strip.meeting.enemy.name || "") : ""
        color: "#c9c9ad"
        style: Text.Outline
        styleColor: "#000000"
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.52)
        opacity: hover.hovered ? 1 : 0
        Behavior on opacity { OpacityAnimator { duration: 140 } }
    }

    // The foe's bar: full when the session's context is empty.
    Item {
        visible: strip.foeHp >= 0 && strip.fight.foe !== "none" && strip.fight.foe !== "defeated"
        x: 3 + field.foeHome - width / 2
        y: Kirigami.Units.smallSpacing * 1.5
        width: Kirigami.Units.gridUnit * 5
        height: 7
        Rectangle { anchors.fill: parent; radius: 3.5; color: "#0b1020"; border.color: "#e8ecf5"; border.width: 1 }
        Rectangle {
            x: 1.5; y: 1.5
            height: parent.height - 3
            radius: 2
            width: Math.max(0, (parent.width - 3) * Math.min(1, strip.foeHp))
            color: strip.foeHp > 0.5 ? "#6fe08a" : strip.foeHp > 0.2 ? "#f5c542" : "#ff6b6b"
            Behavior on width { NumberAnimation { duration: 500; easing.type: Easing.OutCubic } }
        }
    }

    HoverHandler { id: hover; enabled: strip.interactive; cursorShape: Qt.PointingHandCursor }
    TapHandler { id: tap; enabled: strip.interactive; onTapped: strip.opened() }
}
