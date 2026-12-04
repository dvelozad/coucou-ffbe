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
import "../code/anim.js" as Anim
import "../code/drop.js" as Drop

Item {
    id: home

    property var daemon: null
    property var units: null
    property string animationLevel: "full"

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

        // Storage: the providers and the few newest files, with the three
        // things one does with a result (open, reveal, share). A daemon that
        // does not serve Storage1 shows no card at all.
        Rectangle {
            id: storageCard
            Layout.fillWidth: true
            visible: home.daemon !== null && home.daemon.storageAvailable
            implicitHeight: storageColumn.implicitHeight + Kirigami.Units.smallSpacing * 2
            radius: Kirigami.Units.smallSpacing
            color: Kirigami.Theme.alternateBackgroundColor

            ColumnLayout {
                id: storageColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing / 2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        text: i18n("Storage")
                        font.bold: true
                    }
                    Item { Layout.fillWidth: true }
                    PlasmaComponents.ToolButton {
                        icon.name: "view-refresh"
                        text: i18n("Refresh")
                        display: PlasmaComponents.AbstractButton.IconOnly
                        onClicked: home.daemon.loadStorage()
                    }
                }

                Repeater {
                    model: home.daemon !== null ? home.daemon.storageProviders : []

                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        StateDot {
                            token: Drop.providerToken(String(modelData.state || ""))
                        }
                        PlasmaComponents.Label {
                            text: String(modelData.label || modelData.id || "")
                            font.bold: true
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: Drop.providerNote(modelData)
                            opacity: 0.7
                            elide: Text.ElideRight
                        }
                    }
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: home.daemon !== null && home.daemon.storageAvailable
                             && home.daemon.storageProviders.length === 0
                    text: i18n("No cloud storage found")
                    opacity: 0.6
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: home.daemon !== null && home.daemon.recentFiles.length > 0
                    text: i18n("Recent files")
                    opacity: 0.7
                }

                Repeater {
                    model: home.daemon !== null ? home.daemon.recentFiles : []

                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: Drop.basename(String(modelData.path || ""))
                            elide: Text.ElideMiddle
                        }
                        PlasmaComponents.Label {
                            text: Drop.sizeText(modelData.size)
                            opacity: 0.55
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "document-open"
                            text: i18n("Open")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            onClicked: Qt.openUrlExternally("file://" + encodeURI(String(modelData.path || "")))
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "system-file-manager"
                            text: i18n("Show in folder")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            onClicked: home.daemon.reveal(String(modelData.path || ""))
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "insert-link"
                            text: i18n("Copy share link")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            visible: Drop.looksShared(String(modelData.path || ""))
                                     || home.daemon.copiedTo[String(modelData.path || "")] !== undefined
                            onClicked: home.daemon.shareLink(String(modelData.path || ""))
                        }
                    }
                }
            }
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
                                                   && home.daemon !== null)
                                                  ? home.daemon.unitFor(
                                                        rowDelegate.session,
                                                        Anim.localUnit(rowDelegate.session.id))
                                                  : ""
                // The project a workspace maps to, and its newest results: the
                // moment a session's workspace is a project the card shows what
                // that project produced, without opening another page.
                readonly property var project: {
                    if (!rowDelegate.isWorkspace || home.daemon === null
                            || rowDelegate.workspace === null)
                        return null;
                    // A session may name its project outright; otherwise the
                    // workspace label (herdr's) is the project's own label.
                    const sessions = rowDelegate.workspace.sessions || [];
                    for (let i = 0; i < sessions.length; ++i) {
                        const id = sessions[i] && sessions[i].project
                                 ? String(sessions[i].project) : "";
                        if (id !== "") {
                            const bySession = Drop.projectById(home.daemon.storageProjects, id);
                            if (bySession)
                                return bySession;
                        }
                    }
                    return Drop.projectForWorkspace(
                        home.daemon.storageProjects,
                        String(rowDelegate.workspace.label || ""));
                }
                readonly property var projectResults: {
                    if (!rowDelegate.project || home.daemon === null)
                        return [];
                    const files = home.daemon.projectRecents[String(rowDelegate.project.id)] || [];
                    return Drop.recentFiles(files, 2);
                }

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
                    height: visible ? workspaceCol.implicitHeight : 0
                    visible: rowDelegate.isWorkspace
                    opacity: rowDelegate.machine && rowDelegate.machine.reachable === false ? 0.6 : 1

                    Column {
                        id: workspaceCol
                        width: parent.width

                        RowLayout {
                            id: workspaceRow
                            x: Kirigami.Units.gridUnit
                            width: parent.width - x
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

                        // The project's newest results, when this workspace is
                        // one of its folders.
                        Item {
                            width: parent.width
                            height: rowDelegate.projectResults.length > 0
                                    ? resultsColumn.implicitHeight : 0
                            visible: rowDelegate.projectResults.length > 0

                            Column {
                                id: resultsColumn
                                x: Kirigami.Units.gridUnit * 1.5
                                width: parent.width - x

                                PlasmaComponents.Label {
                                    text: i18n("Recent results")
                                    opacity: 0.6
                                }

                                Repeater {
                                    model: rowDelegate.projectResults

                                    Item {
                                        required property var modelData
                                        width: resultsColumn.width
                                        height: resultRow.implicitHeight

                                        RowLayout {
                                            id: resultRow
                                            width: parent.width
                                            spacing: Kirigami.Units.smallSpacing

                                            Kirigami.Icon {
                                                source: "text-x-generic"
                                                implicitWidth: Kirigami.Units.iconSizes.small
                                                implicitHeight: implicitWidth
                                                opacity: 0.65
                                            }
                                            PlasmaComponents.Label {
                                                Layout.fillWidth: true
                                                text: Drop.basename(String(modelData.path || ""))
                                                elide: Text.ElideMiddle
                                            }
                                            PlasmaComponents.Label {
                                                text: Drop.sizeText(modelData.size)
                                                opacity: 0.55
                                            }
                                            PlasmaComponents.ToolButton {
                                                icon.name: "document-open"
                                                text: i18n("Open")
                                                display: PlasmaComponents.AbstractButton.IconOnly
                                                onClicked: Qt.openUrlExternally(
                                                               "file://" + encodeURI(String(modelData.path || "")))
                                            }
                                            PlasmaComponents.ToolButton {
                                                icon.name: "system-file-manager"
                                                text: i18n("Show in folder")
                                                display: PlasmaComponents.AbstractButton.IconOnly
                                                onClicked: home.daemon.reveal(
                                                               String(modelData.path || ""))
                                            }
                                        }
                                    }
                                }
                            }
                        }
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

                        SessionSprite {
                            id: sessionUnit
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 1.8
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 1.8
                            session: rowDelegate.session
                            units: home.units
                            unitDir: rowDelegate.unitDir
                            level: home.animationLevel
                            playing: true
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
