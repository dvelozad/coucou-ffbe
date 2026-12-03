// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home: the sessions tree, machine -> workspace -> session, with the state,
// the harness and the last step of each. A remote machine that cannot be
// reached stays in the list, dimmed, with when it was last seen.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic

Item {
    id: home

    property var daemon: null
    property var units: null

    signal openSession(string sessionId)
    signal startService()

    function stateLabel(state) {
        if (state === "working") return i18n("working");
        if (state === "blocked") return i18n("waiting");
        if (state === "done") return i18n("done");
        if (state === "error") return i18n("error");
        if (state === "gone") return i18n("gone");
        return i18n("idle");
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        // "Coucou is not running": the one thing the widget can do about it.
        Rectangle {
            Layout.fillWidth: true
            visible: home.daemon !== null && !home.daemon.registered
            implicitHeight: offlineRow.implicitHeight + Kirigami.Units.smallSpacing * 2
            radius: Kirigami.Units.smallSpacing
            color: Kirigami.Theme.alternateBackgroundColor

            RowLayout {
                id: offlineRow
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Icon {
                    source: "dialog-warning"
                    color: Kirigami.Theme.negativeTextColor
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: implicitWidth
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Coucou is not running")
                    wrapMode: Text.Wrap
                }
                PlasmaComponents.Button {
                    text: i18n("Start")
                    onClicked: home.startService()
                }
            }
        }

        // A daemon that speaks another contract, or another visible failure.
        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: home.daemon !== null && home.daemon.registered
                     && home.daemon.errorText !== ""
            text: home.daemon ? home.daemon.errorText : ""
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
        }

        ListView {
            id: tree
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 0
            model: home.daemon !== null ? home.daemon.rows : []

            delegate: Column {
                id: rowDelegate
                required property var modelData
                width: tree.width

                readonly property bool isMachine: rowDelegate.modelData.kind === "machine"
                readonly property bool isWorkspace: rowDelegate.modelData.kind === "workspace"
                readonly property bool isSession: rowDelegate.modelData.kind === "session"
                readonly property var machine: rowDelegate.modelData.machine || null
                readonly property var workspace: rowDelegate.modelData.workspace || null
                readonly property var session: rowDelegate.modelData.session || null
                readonly property string unitDir: (rowDelegate.isSession && rowDelegate.session
                                                   && rowDelegate.session.unit)
                                                  ? String(rowDelegate.session.unit) : ""

                // ── A machine ────────────────────────────────────────────────
                Item {
                    width: rowDelegate.width
                    height: visible ? machineRow.implicitHeight + Kirigami.Units.smallSpacing : 0
                    visible: rowDelegate.isMachine
                    opacity: rowDelegate.machine && rowDelegate.machine.reachable === false ? 0.6 : 1

                    RowLayout {
                        id: machineRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            text: rowDelegate.machine ? String(rowDelegate.machine.label) : ""
                            font.bold: true
                        }
                        PlasmaComponents.Label {
                            visible: rowDelegate.machine
                                     && (rowDelegate.machine.remote || rowDelegate.machine.reachable === false)
                            text: rowDelegate.machine
                                  ? (rowDelegate.machine.reachable === false
                                     ? i18n("unreachable · last seen %1",
                                            Logic.agoText(rowDelegate.machine.lastSeen, Date.now()))
                                     : i18n("remote"))
                                  : ""
                            opacity: 0.7
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                }

                // ── A workspace ──────────────────────────────────────────────
                Item {
                    width: rowDelegate.width
                    height: visible ? workspaceRow.implicitHeight : 0
                    visible: rowDelegate.isWorkspace
                    opacity: rowDelegate.machine && rowDelegate.machine.reachable === false ? 0.6 : 1

                    RowLayout {
                        id: workspaceRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: Kirigami.Units.gridUnit
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            text: rowDelegate.workspace ? String(rowDelegate.workspace.label) : ""
                            font.bold: true
                            opacity: 0.85
                        }
                        PlasmaComponents.Label {
                            visible: rowDelegate.workspace && rowDelegate.workspace.focused
                            text: i18n("focused")
                            opacity: 0.6
                        }
                        Item { Layout.fillWidth: true }
                    }
                }

                // ── A session ────────────────────────────────────────────────
                Item {
                    id: sessionItem
                    width: rowDelegate.width
                    height: visible ? sessionRow.implicitHeight : 0
                    visible: rowDelegate.isSession
                    opacity: rowDelegate.machine && rowDelegate.machine.reachable === false ? 0.55 : 1

                    RowLayout {
                        id: sessionRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: Kirigami.Units.gridUnit * 1.5
                        spacing: Kirigami.Units.smallSpacing

                        LeaderSprite {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 1.8
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 1.8
                            iconFit: true
                            playing: false
                            state_: rowDelegate.session ? String(rowDelegate.session.state || "idle") : "idle"
                            animations: rowDelegate.unitDir !== "" && home.units && home.units.art[rowDelegate.unitDir]
                                        ? home.units.art[rowDelegate.unitDir].animations : null
                            sheetBase: rowDelegate.unitDir !== "" && home.units && home.units.art[rowDelegate.unitDir]
                                       ? home.units.art[rowDelegate.unitDir].base : ""
                            Component.onCompleted: {
                                if (rowDelegate.unitDir !== "" && home.units)
                                    home.units.load(rowDelegate.unitDir);
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                StateDot {
                                    token: Logic.dotFor(rowDelegate.session
                                                        ? String(rowDelegate.session.state || "idle") : "idle",
                                                        false)
                                }
                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    text: rowDelegate.session ? String(rowDelegate.session.title || "") : ""
                                    font.bold: true
                                    elide: Text.ElideRight
                                }
                                Rectangle {
                                    visible: rowDelegate.session && rowDelegate.session.state === "done"
                                             && rowDelegate.session.seen === false
                                    implicitWidth: unseenLabel.implicitWidth + Kirigami.Units.smallSpacing * 2
                                    implicitHeight: unseenLabel.implicitHeight + Kirigami.Units.smallSpacing / 2
                                    radius: height / 2
                                    color: Kirigami.Theme.highlightColor
                                    PlasmaComponents.Label {
                                        id: unseenLabel
                                        anchors.centerIn: parent
                                        text: i18n("new")
                                        color: Kirigami.Theme.highlightedTextColor
                                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                                    }
                                }
                            }

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: {
                                    if (!rowDelegate.session)
                                        return "";
                                    const harness = String(rowDelegate.session.harnessLabel
                                                           || rowDelegate.session.harness || "");
                                    return harness + " · "
                                           + home.stateLabel(String(rowDelegate.session.state || "idle"));
                                }
                                opacity: 0.75
                                elide: Text.ElideRight
                            }

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                visible: text !== ""
                                text: rowDelegate.session ? Logic.lastStep(rowDelegate.session) : ""
                                opacity: 0.6
                                elide: Text.ElideRight
                            }
                        }
                    }

                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (rowDelegate.session)
                                home.openSession(String(rowDelegate.session.id));
                        }
                    }
                }
            }
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignHCenter
            visible: home.daemon !== null && home.daemon.registered && tree.count === 0
            text: i18n("No sessions yet")
            opacity: 0.6
        }
    }
}
