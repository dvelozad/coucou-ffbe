// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// One session as a card: its unit standing on the left, acting out the state;
// the title; the harness and the state; and the last thing it did.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/actor.js" as Act

Item {
    id: card

    property var session: null
    property var units: null
    property string unitDir: ""
    property string level: "full"
    property bool playing: true
    property bool dimmed: false
    // Position in the list, for the staggered entrance.
    property int order: 0

    signal opened()

    readonly property string state_: session ? String(session.state || "idle") : "idle"
    readonly property bool unseen: state_ === "done" && session && session.seen === false
    readonly property color tone: state_ === "blocked" ? Kirigami.Theme.neutralTextColor
                                : state_ === "error" ? Kirigami.Theme.negativeTextColor
                                : state_ === "working" ? Kirigami.Theme.positiveTextColor
                                : card.unseen ? Kirigami.Theme.highlightColor
                                : Kirigami.Theme.disabledTextColor

    function stateLabel() {
        if (card.state_ === "working") return i18n("Working");
        if (card.state_ === "blocked") return i18n("Waiting for you");
        if (card.state_ === "done") return card.unseen ? i18n("Finished") : i18n("Done");
        if (card.state_ === "error") return i18n("Error");
        if (card.state_ === "gone") return i18n("Gone");
        return i18n("Idle");
    }

    implicitHeight: Math.max(Kirigami.Units.gridUnit * 3.6, texts.implicitHeight + Kirigami.Units.largeSpacing * 1.5)
    opacity: 0
    Component.onCompleted: enter.start()

    // Rows come in one after another (35 ms apart), a short rise and fade.
    property real rise: 10
    transform: Translate { y: card.rise }
    SequentialAnimation {
        id: enter
        PauseAnimation { duration: Math.min(card.order, 14) * 35 }
        ParallelAnimation {
            NumberAnimation { target: card; property: "opacity"; to: card.dimmed ? 0.55 : 1; duration: 200 }
            NumberAnimation { target: card; property: "rise"; to: 0; duration: 280; easing.type: Easing.OutCubic }
        }
    }

    Rectangle {
        id: plate
        anchors.fill: parent
        radius: Kirigami.Units.smallSpacing * 2
        color: Qt.alpha(Kirigami.Theme.textColor, hover.hovered ? 0.1 : 0.055)
        border.width: 1
        border.color: card.state_ === "blocked" ? Qt.alpha(card.tone, 0.7)
                    : Qt.alpha(Kirigami.Theme.textColor, hover.hovered ? 0.2 : 0.09)
        Behavior on color { ColorAnimation { duration: 140 } }
        Behavior on border.color { ColorAnimation { duration: 180 } }
        scale: tap.pressed ? 0.985 : 1
        Behavior on scale { NumberAnimation { duration: 80 } }
    }

    RowLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        anchors.rightMargin: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing * 1.5

        // The unit's own little stage: clipped, so an effect never leaves it.
        Item {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 3.4
            Layout.fillHeight: true
            clip: true
            Rectangle {
                anchors.fill: parent
                radius: Kirigami.Units.smallSpacing * 1.5
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.alpha(card.tone, 0.2) }
                    GradientStop { position: 1; color: Qt.alpha(card.tone, 0.04) }
                }
                Behavior on opacity { NumberAnimation { duration: 180 } }
            }
            Actor {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height - height
                unit: card.units ? card.units.unitFor(card.unitDir) : null
                density: 0.5
                state_: card.session ? Act.stateFor(card.state_, card.session.blockedOn, card.session.seen) : "idle"
                level: card.level
                // Only a session that is doing something moves; the rest stand.
                playing: card.playing && (card.state_ === "working" || card.state_ === "blocked"
                                          || card.unseen || card.state_ === "error" || hover.hovered)
            }
        }

        ColumnLayout {
            id: texts
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            spacing: 2

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: card.session ? String(card.session.title || card.session.harnessLabel || "") : ""
                textFormat: Text.PlainText
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                // The state: the one coloured thing on the card.
                Rectangle {
                    implicitWidth: stateRow.implicitWidth + Kirigami.Units.smallSpacing * 2.5
                    implicitHeight: stateRow.implicitHeight + 3
                    radius: height / 2
                    color: Qt.alpha(card.tone, 0.18)
                    Behavior on color { ColorAnimation { duration: 180 } }
                    RowLayout {
                        id: stateRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle {
                            implicitWidth: 6; implicitHeight: 6; radius: 3
                            color: card.tone
                            SequentialAnimation on opacity {
                                running: card.playing && (card.state_ === "working" || card.state_ === "blocked")
                                loops: Animation.Infinite
                                NumberAnimation { to: 0.35; duration: 700; easing.type: Easing.InOutSine }
                                NumberAnimation { to: 1; duration: 700; easing.type: Easing.InOutSine }
                            }
                        }
                        PlasmaComponents.Label {
                            text: card.stateLabel()
                            font: Kirigami.Theme.smallFont
                            color: card.state_ === "idle" || card.state_ === "gone" || (card.state_ === "done" && !card.unseen)
                                   ? Kirigami.Theme.textColor : card.tone
                        }
                    }
                }
                PlasmaComponents.Label {
                    text: card.session ? String(card.session.harnessLabel || card.session.harness || "") : ""
                    textFormat: Text.PlainText
                    font: Kirigami.Theme.smallFont
                    opacity: 0.65
                }
                Item { Layout.fillWidth: true }
                PlasmaComponents.Label {
                    visible: text !== ""
                    text: card.session && card.session.lastActivity
                          ? Logic.agoText(card.session.lastActivity, Date.now()) : ""
                    font: Kirigami.Theme.smallFont
                    opacity: 0.5
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: text !== ""
                text: card.session ? Logic.lastStep(card.session) : ""
                textFormat: Text.PlainText
                font.family: "monospace"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
                opacity: 0.55
                elide: Text.ElideRight
            }
        }
    }

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { id: tap; onTapped: card.opened() }
}
