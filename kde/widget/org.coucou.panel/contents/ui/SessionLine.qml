// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// A session as one plain line, for a long list: its state's mark, its title,
// what it is doing, and its harness and age on the right. No art.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic

Item {
    id: row

    property var session: null
    property bool playing: true
    property string level: "full"
    property bool dimmed: false

    signal opened()

    readonly property string state_: session ? String(session.state || "idle") : "idle"
    readonly property bool unseen: state_ === "done" && session && session.seen === false
    readonly property color tone: state_ === "blocked" ? "#f5c542"
                                : state_ === "error" ? Kirigami.Theme.negativeTextColor
                                : state_ === "working" ? Kirigami.Theme.positiveTextColor
                                : unseen ? "#fff2b8" : Qt.alpha(Kirigami.Theme.textColor, 0.35)

    function stateLabel() {
        if (state_ === "working") return i18n("In battle");
        if (state_ === "blocked") return i18n("Waiting for you");
        if (state_ === "done") return unseen ? i18n("Victory") : i18n("Resting");
        if (state_ === "error") return i18n("Down");
        if (state_ === "gone") return i18n("Gone");
        return i18n("Resting");
    }

    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.75)
    opacity: dimmed ? 0.55 : 1

    Rectangle {
        anchors.fill: parent
        radius: 5
        color: row.state_ === "blocked" ? Qt.alpha("#f5c542", hover.hovered ? 0.2 : 0.12)
             : Qt.alpha(Kirigami.Theme.textColor, hover.hovered ? 0.1 : 0.04)
        border.width: row.state_ === "blocked" ? 1 : 0
        border.color: Qt.alpha("#f5c542", 0.7)
        Behavior on color { ColorAnimation { duration: 120 } }
    }
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Kirigami.Units.largeSpacing
        anchors.rightMargin: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing * 1.5

        Rectangle {
            implicitWidth: 8; implicitHeight: 8; radius: 4
            color: row.tone
            SequentialAnimation on opacity {
                running: row.playing && row.level !== "off" && (row.state_ === "working" || row.state_ === "blocked")
                loops: Animation.Infinite
                OpacityAnimator { to: 0.3; duration: 650 }
                OpacityAnimator { to: 1; duration: 650 }
            }
        }
        Text {
            Layout.fillWidth: true
            Layout.maximumWidth: implicitWidth + 1
            text: row.session ? String(row.session.title || row.session.harnessLabel || "") : ""
            textFormat: Text.PlainText
            color: Kirigami.Theme.textColor
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.74)
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }
        Text {
            text: row.stateLabel()
            color: row.state_ === "idle" || (row.state_ === "done" && !row.unseen) ? Qt.alpha(Kirigami.Theme.textColor, 0.5) : row.tone
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
            font.weight: Font.DemiBold
        }
        Text {
            Layout.fillWidth: true
            visible: row.state_ === "working"
            text: row.session ? Logic.lastStep(row.session) : ""
            textFormat: Text.PlainText
            color: Kirigami.Theme.textColor
            opacity: 0.45
            font.family: "monospace"
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
            elide: Text.ElideRight
        }
        Item { Layout.fillWidth: true; visible: row.state_ !== "working" }
        Text {
            visible: row.session !== null && row.session.tasks !== undefined && row.session.tasks !== null
                     && Number(row.session.tasks.total || 0) > 0
            text: row.session && row.session.tasks ? "◼ " + Number(row.session.tasks.done || 0) + "/" + Number(row.session.tasks.total || 0) : ""
            color: "#f5c542"
            font.family: "monospace"
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
        }
        Text {
            text: {
                if (!row.session) return "";
                const parts = [String(row.session.harnessLabel || row.session.harness || "")];
                if (row.session.lastActivity) parts.push(Logic.agoText(row.session.lastActivity, Date.now()));
                return parts.join("  ·  ");
            }
            color: Kirigami.Theme.textColor
            opacity: 0.55
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
        }
    }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: row.opened() }
    Accessible.role: Accessible.Button
    Accessible.name: row.session ? String(row.session.title || "") : ""
}
