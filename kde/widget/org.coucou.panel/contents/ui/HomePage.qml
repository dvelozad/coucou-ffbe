// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home. On top, the stage: the companion and the units of the sessions that are
// alive (after the game's Camp scene). Under it, the sessions as cards, grouped
// by machine and workspace, beside a narrow column for storage. A remote
// machine starts folded; one that cannot be reached is dimmed, with when it was
// last seen.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/anim.js" as Anim
import "../code/drop.js" as Drop
import "../code/home.js" as Home

Item {
    id: home

    property var daemon: null
    property var units: null
    property string animationLevel: "full"
    property bool playing: true
    property string companionDir: ""
    property string companionState: "idle"

    signal openSession(string sessionId)
    signal startService()
    signal companionPoked()

    // machine id -> folded? (unset: remote machines start folded)
    property var folded: ({})
    readonly property var machines: Home.machines(home.daemon !== null ? home.daemon.rows : [])
    readonly property var summary: home.daemon !== null ? home.daemon.summary : null

    function isFolded(machine) {
        const set = home.folded[String(machine.id)];
        return set !== undefined ? set : (machine.remote === true);
    }
    function toggle(machine) {
        const next = Object.assign({}, home.folded);
        next[String(machine.id)] = !home.isFolded(machine);
        home.folded = next;
    }
    function unitDirOf(session) {
        return home.daemon !== null ? home.daemon.unitFor(session, Anim.localUnit(session.id)) : "";
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.largeSpacing

        // "Coucou is not running": the one thing the widget can do about it.
        Rectangle {
            Layout.fillWidth: true
            visible: home.daemon !== null && !home.daemon.registered
            implicitHeight: offlineRow.implicitHeight + Kirigami.Units.largeSpacing
            radius: Kirigami.Units.smallSpacing * 2
            color: Qt.alpha(Kirigami.Theme.negativeTextColor, 0.12)
            border.color: Qt.alpha(Kirigami.Theme.negativeTextColor, 0.4)

            RowLayout {
                id: offlineRow
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                anchors.leftMargin: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Icon {
                    source: "dialog-warning"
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

        Stage {
            id: stage
            Layout.fillWidth: true
            units: home.units
            companionDir: home.companionDir
            companionState: home.companionState
            level: home.animationLevel
            playing: home.playing
            cast: Home.cast(home.daemon !== null ? home.daemon.sessions : [], 7).map(
                      s => ({ session: s, unitDir: home.unitDirOf(s) }))
            greeting: Home.greeting(new Date().getHours())
            status: home.summary ? Home.statusLine(home.summary) : ""
            onOpenSession: function (id) { home.openSession(id) }
            onPoked: home.companionPoked()
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Kirigami.Units.largeSpacing

            // ── Sessions ───────────────────────────────────────────────────
            PlasmaComponents.ScrollView {
                id: scroller
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

                Column {
                    id: list
                    width: scroller.availableWidth
                    spacing: Kirigami.Units.largeSpacing

                    Repeater {
                        model: home.machines

                        Column {
                            id: section
                            required property var modelData
                            required property int index
                            readonly property var machine: section.modelData.machine
                            readonly property bool closed: home.isFolded(section.machine)
                            readonly property bool down: section.machine.reachable === false
                            width: list.width
                            spacing: Kirigami.Units.smallSpacing

                            // The machine: a header that folds its sessions away.
                            Item {
                                width: parent.width
                                height: head.implicitHeight + Kirigami.Units.smallSpacing
                                opacity: section.down ? 0.6 : 1

                                RowLayout {
                                    id: head
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: Kirigami.Units.smallSpacing

                                    Kirigami.Icon {
                                        source: "arrow-right"
                                        implicitWidth: Kirigami.Units.iconSizes.small
                                        implicitHeight: implicitWidth
                                        rotation: section.closed ? 0 : 90
                                        opacity: 0.7
                                        Behavior on rotation { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
                                    }
                                    Kirigami.Icon {
                                        source: section.machine.remote ? "network-server" : "computer"
                                        implicitWidth: Kirigami.Units.iconSizes.small
                                        implicitHeight: implicitWidth
                                        opacity: 0.8
                                    }
                                    PlasmaComponents.Label {
                                        text: String(section.machine.label || section.machine.id)
                                        font.weight: Font.DemiBold
                                    }
                                    PlasmaComponents.Label {
                                        text: section.down
                                              ? i18n("unreachable · last seen %1", Logic.agoText(section.machine.lastSeen, Date.now()))
                                              : Home.machineNote(section.modelData)
                                        opacity: 0.6
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                                HoverHandler { cursorShape: Qt.PointingHandCursor }
                                TapHandler { onTapped: home.toggle(section.machine) }
                            }

                            Repeater {
                                model: section.closed ? [] : section.modelData.workspaces

                                Column {
                                    id: ws
                                    required property var modelData
                                    required property int index
                                    readonly property var workspace: ws.modelData.workspace
                                    width: section.width
                                    spacing: Kirigami.Units.smallSpacing
                                    opacity: section.down ? 0.55 : 1

                                    RowLayout {
                                        width: parent.width
                                        spacing: Kirigami.Units.smallSpacing
                                        PlasmaComponents.Label {
                                            text: String(ws.workspace.label || "")
                                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                                            font.weight: Font.DemiBold
                                            font.capitalization: Font.AllUppercase
                                            font.letterSpacing: 0.8
                                            opacity: 0.55
                                        }
                                        Rectangle {
                                            visible: ws.workspace.focused === true
                                            implicitWidth: 6; implicitHeight: 6; radius: 3
                                            color: Kirigami.Theme.highlightColor
                                        }
                                        Rectangle {
                                            Layout.fillWidth: true
                                            implicitHeight: 1
                                            color: Qt.alpha(Kirigami.Theme.textColor, 0.1)
                                        }
                                    }

                                    GridLayout {
                                        width: parent.width
                                        columns: width > Kirigami.Units.gridUnit * 34 ? 2 : 1
                                        columnSpacing: Kirigami.Units.smallSpacing
                                        rowSpacing: Kirigami.Units.smallSpacing

                                        Repeater {
                                            model: ws.modelData.sessions

                                            SessionCard {
                                                required property var modelData
                                                required property int index
                                                Layout.fillWidth: true
                                                Layout.preferredWidth: 1
                                                session: modelData
                                                units: home.units
                                                unitDir: home.unitDirOf(modelData)
                                                level: home.animationLevel
                                                playing: home.playing
                                                dimmed: section.down
                                                order: section.index * 3 + ws.index * 2 + index
                                                onOpened: home.openSession(String(modelData.id))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    PlasmaComponents.Label {
                        width: list.width
                        horizontalAlignment: Text.AlignHCenter
                        visible: home.daemon !== null && home.daemon.registered && home.machines.length === 0
                        text: i18n("No sessions yet")
                        opacity: 0.6
                    }
                }
            }

            // ── The side column ────────────────────────────────────────────
            ColumnLayout {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 15
                Layout.maximumWidth: Kirigami.Units.gridUnit * 15
                Layout.fillHeight: true
                visible: home.daemon !== null && home.daemon.storageAvailable
                spacing: Kirigami.Units.largeSpacing

                // Storage: the providers and the few newest files, with the three
                // things one does with a result (open, reveal, share). A daemon that
                // does not serve Storage1 shows no card at all.
                Rectangle {
                    id: storageCard
                    Layout.fillWidth: true
                    visible: home.daemon !== null && home.daemon.storageAvailable
                    implicitHeight: storageColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
                    radius: Kirigami.Units.smallSpacing * 2
                    color: Qt.alpha(Kirigami.Theme.textColor, 0.055)
                    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.09)

                    ColumnLayout {
                        id: storageColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Kirigami.Units.largeSpacing
                        spacing: Kirigami.Units.smallSpacing

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            PlasmaComponents.Label {
                                text: i18n("Storage")
                                font.weight: Font.DemiBold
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
                Item { Layout.fillHeight: true }
            }
        }
    }
}
