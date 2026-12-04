// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// The stage at the top of Home, after the game's Camp scene: the companion
// stands large on a ground line with the units of the sessions that are alive,
// all at one pixel density with their feet on the same line. A unit acts out
// what its session is doing; hover names it, a click opens it.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/actor.js" as Act

Item {
    id: stage

    property var units: null
    property string companionDir: ""
    property string companionState: "idle"
    property string level: "full"
    property bool playing: true
    // [{ session, unitDir }] for the sessions shown on the ground.
    property var cast: []
    property string greeting: ""
    property string status: ""

    signal openSession(string sessionId)
    signal poked()

    // The cast shares one density, lowered when many stand there so that they
    // never overlap: each needs about 0.8 of its body height in width.
    readonly property real castRoom: Math.max(Kirigami.Units.gridUnit * 8, width - castLeft - Kirigami.Units.gridUnit)
    readonly property real castLeft: hero.x + Math.max(hero.width, Kirigami.Units.gridUnit * 4.5) + Kirigami.Units.gridUnit
    readonly property real nativeSum: {
        let sum = 0;
        for (let i = 0; i < cast.length; i++) {
            const u = units ? units.unitFor(String(cast[i].unitDir || "")) : null;
            sum += (u ? Number(u.sourceHeight || 70) : 70) * 0.82;
        }
        return sum;
    }
    readonly property real density: Math.max(0.45, Math.min(0.95, nativeSum > 0 ? castRoom / nativeSum : 0.95,
                                                             (ground - Kirigami.Units.gridUnit * 2.6) / 130))
    readonly property real companionDensity: 1.35
    readonly property real ground: height - Kirigami.Units.gridUnit * 0.9

    implicitHeight: Kirigami.Units.gridUnit * 10
    clip: true

    function greet() { hero.greet(); }

    // The room: a soft light from above that falls off, tinted by the desktop's
    // own highlight colour, and the ground the units stand on.
    Rectangle {
        anchors.fill: parent
        radius: Kirigami.Units.smallSpacing * 2
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.alpha(Kirigami.Theme.highlightColor, 0.16) }
            GradientStop { position: 0.72; color: Qt.alpha(Kirigami.Theme.highlightColor, 0.04) }
            GradientStop { position: 1; color: Qt.alpha(Kirigami.Theme.textColor, 0.05) }
        }
        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.1)
    }
    Rectangle {
        x: Kirigami.Units.largeSpacing
        width: parent.width - 2 * x
        y: stage.ground
        height: 1
        color: Qt.alpha(Kirigami.Theme.textColor, 0.18)
    }

    // The companion, and what it has to say.
    Actor {
        id: hero
        x: Kirigami.Units.gridUnit * 1.2
        y: stage.ground - height + footRoom
        unit: stage.units ? stage.units.unitFor(stage.companionDir) : null
        density: stage.companionDensity
        state_: stage.companionState
        level: stage.level
        playing: stage.playing
        interactive: true
        onPoked: stage.poked()
    }

    ColumnLayout {
        x: Kirigami.Units.largeSpacing * 1.5
        y: Kirigami.Units.largeSpacing
        width: stage.width - 2 * x
        spacing: 0
        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: stage.greeting
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.25
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: stage.status
            opacity: 0.7
            elide: Text.ElideRight
        }
    }

    // The cast: right to left along the ground, the most urgent nearest the
    // companion's side of the stage.
    Row {
        id: line
        anchors.right: parent.right
        anchors.rightMargin: Kirigami.Units.gridUnit
        y: 0
        height: stage.ground
        spacing: 0
        layoutDirection: Qt.RightToLeft

        Repeater {
            model: stage.cast

            Item {
                id: slot
                required property var modelData
                required property int index
                readonly property var session: slot.modelData.session
                width: Math.max(Kirigami.Units.gridUnit * 2, member.bodyPx * 0.82)
                height: line.height

                // The selection light, as in the Camp: gold under the one hovered.
                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: slot.height - height / 2
                    width: member.bodyPx * 0.75
                    height: Math.max(4, member.bodyPx * 0.16)
                    radius: height / 2
                    color: "#f5c542"
                    opacity: hover.hovered ? 0.55 : 0
                    Behavior on opacity { NumberAnimation { duration: 140 } }
                }

                Actor {
                    id: member
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: slot.height - height + footRoom
                    unit: stage.units ? stage.units.unitFor(String(slot.modelData.unitDir || "")) : null
                    density: stage.density
                    state_: Act.stateFor(String(slot.session.state || "idle"),
                                           slot.session.blockedOn, slot.session.seen)
                    level: stage.level
                    playing: stage.playing
                    // Arrive one after another, like a party walking in.
                    opacity: 0
                    Component.onCompleted: arrive.start()
                    SequentialAnimation {
                        id: arrive
                        PauseAnimation { duration: 60 * slot.index }
                        ParallelAnimation {
                            NumberAnimation { target: member; property: "opacity"; to: 1; duration: 220 }
                            NumberAnimation { target: member; property: "anchors.horizontalCenterOffset"; from: 18; to: 0; duration: 300; easing.type: Easing.OutCubic }
                        }
                    }
                }

                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: stage.openSession(String(slot.session.id)) }
                PlasmaComponents.ToolTip {
                    visible: hover.hovered
                    text: String(slot.session.title || slot.session.harnessLabel || "")
                }
            }
        }
    }
}
