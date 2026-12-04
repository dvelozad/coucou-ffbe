// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home: the sessions as battles. Tabs in the game's style choose the machine;
// under them, one column laid out as herdr is: each space, its tabs, and a
// battle strip per session (in a tab, the ones that need a person first).
// A thin line at the bottom says how storage is doing.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import Qt.labs.qmlmodels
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
    property real stripOpacity: 1

    signal openSession(string sessionId)
    signal startService()
    signal companionPoked()

    readonly property var machines: Home.machines(home.daemon !== null ? home.daemon.rows : [])
    // The machine whose battles show; "" means the first (this computer).
    property string chosen: ""
    readonly property var current: {
        for (let i = 0; i < home.machines.length; i++)
            if (String(home.machines[i].machine.id) === home.chosen)
                return home.machines[i];
        return home.machines.length > 0 ? home.machines[0] : null;
    }
    // Spaces the reader folded away: { "space:<id>": true }.
    property var folded: ({})
    readonly property var battles: Home.outline(home.current, home.folded)

    function toggleSpace(key) {
        const next = Object.assign({}, home.folded);
        if (next[key]) delete next[key]; else next[key] = true;
        home.folded = next;
    }

    // key -> the row (a space, a tab or a session), replaced on every update.
    property var byId: ({})
    property string shownMachine: ""
    onBattlesChanged: home.sync()
    Component.onCompleted: home.sync()
    // Strips slide in for a moment after the tab changes, not while scrolling.
    Timer { id: arriving; interval: 900 }

    function sync() {
        const map = {}, want = [];
        home.battles.forEach(b => { map[b.key] = b; want.push(b.key); });
        home.byId = map;
        const machine = home.current ? String(home.current.machine.id) : "";
        let same = machine === home.shownMachine && ids.count === want.length;
        for (let i = 0; same && i < want.length; i++)
            same = ids.get(i).sid === want[i];
        if (same)
            return;
        if (machine !== home.shownMachine) {
            home.shownMachine = machine;
            arriving.restart();
            ids.clear();
        }
        // Bring the list to the wanted order with the fewest changes.
        for (let i = 0; i < want.length; i++) {
            let at = -1;
            for (let j = i; j < ids.count; j++)
                if (ids.get(j).sid === want[i]) { at = j; break; }
            if (at < 0)
                ids.insert(i, { sid: want[i], kind: String(map[want[i]].kind) });
            else if (at !== i)
                ids.move(at, i, 1);
        }
        if (ids.count > want.length)
            ids.remove(want.length, ids.count - want.length);
    }

    function unitDirOf(session) {
        return home.daemon !== null ? home.daemon.unitFor(session, Anim.localUnit(session.id)) : "";
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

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

        // ── The machines, as the game's menu windows ───────────────────────
        Row {
            id: tabs
            Layout.fillWidth: true
            Layout.topMargin: 2
            visible: home.machines.length > 0
            spacing: Kirigami.Units.smallSpacing

            Repeater {
                model: home.machines

                FFWindow {
                    id: tab
                    required property var modelData
                    readonly property bool on: home.current !== null
                                               && String(home.current.machine.id) === String(tab.modelData.machine.id)
                    readonly property var counts: Home.machineCounts(tab.modelData)
                    readonly property bool down: tab.modelData.machine.reachable === false
                    lit: tab.on
                    hot: tabHover.hovered
                    width: label.implicitWidth + Kirigami.Units.gridUnit * 1.7
                    height: Kirigami.Units.gridUnit * 2
                    opacity: tab.down ? 0.55 : 1
                    scale: tabTap.pressed ? 0.97 : 1
                    Behavior on scale { NumberAnimation { duration: 80 } }

                    RowLayout {
                        id: label
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing

                        // The menu's pointer, on the chosen one; it nudges, as the cursor does.
                        Canvas {
                            id: pointer
                            visible: tab.on
                            implicitWidth: Math.round(Kirigami.Units.gridUnit * 0.55)
                            implicitHeight: Math.round(Kirigami.Units.gridUnit * 0.6)
                            property real nudge: 0
                            transform: Translate { x: pointer.nudge }
                            onPaint: {
                                const c = getContext("2d");
                                c.reset();
                                c.beginPath(); c.moveTo(0, 0); c.lineTo(width, height / 2); c.lineTo(0, height); c.closePath();
                                c.fillStyle = "#ffffff"; c.fill();
                                c.lineWidth = 1; c.strokeStyle = "#0a1030"; c.stroke();
                            }
                            SequentialAnimation on nudge {
                                running: tab.on && home.playing && home.animationLevel !== "off"
                                loops: Animation.Infinite
                                NumberAnimation { to: 2.5; duration: 420; easing.type: Easing.InOutSine }
                                NumberAnimation { to: 0; duration: 420; easing.type: Easing.InOutSine }
                            }
                        }
                        Text {
                            text: String(tab.modelData.machine.label || tab.modelData.machine.id)
                            color: tab.on ? "#ffffff" : "#b9c4dc"
                            style: Text.Outline
                            styleColor: "#0a1030"
                            font.family: Kirigami.Theme.defaultFont.family
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.74)
                            font.weight: Font.DemiBold
                        }
                        Text {
                            text: tab.down ? i18n("offline") : String(tab.counts.total)
                            color: tab.on ? "#ffe9a3" : "#7584a6"
                            style: Text.Outline
                            styleColor: "#0a1030"
                            font.family: "monospace"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                        }
                        // Someone on that machine is waiting: the game's red badge.
                        Rectangle {
                            visible: tab.counts.waiting > 0
                            implicitWidth: Math.max(implicitHeight, badgeText.implicitWidth + 8)
                            implicitHeight: Math.round(Kirigami.Units.gridUnit * 0.85)
                            radius: implicitHeight / 2
                            color: "#e0484c"
                            border.color: "#ffffff"
                            Text {
                                id: badgeText
                                anchors.centerIn: parent
                                text: String(tab.counts.waiting)
                                color: "white"
                                font.family: "monospace"
                                font.bold: true
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                            }
                        }
                    }
                    HoverHandler { id: tabHover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { id: tabTap; onTapped: home.chosen = String(tab.modelData.machine.id) }
                }
            }
        }

        // ── The battles ─────────────────────────────────────────────────────
        PlasmaComponents.ScrollView {
            id: scroller
            Layout.fillWidth: true
            Layout.fillHeight: true
            PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

            // Only the strips in view exist, and a session update changes a
            // strip in place: the list holds ids, the strips look their session up.
            ListView {
                id: list
                clip: true
                spacing: Kirigami.Units.smallSpacing
                topMargin: Kirigami.Units.smallSpacing
                cacheBuffer: Kirigami.Units.gridUnit * 12
                model: ListModel { id: ids }

                delegate: DelegateChooser {
                    role: "kind"

                    // A herdr space: its name on a gold rule, how many are in it, and a fold.
                    DelegateChoice {
                        roleValue: "space"
                        Item {
                            id: space
                            required property string sid
                            readonly property var row: home.byId[space.sid] || ({})
                            width: list.width
                            height: Math.round(Kirigami.Units.gridUnit * 1.7)

                            Row {
                                id: spaceHead
                                anchors.left: parent.left
                                anchors.leftMargin: 2
                                anchors.bottom: parent.bottom
                                anchors.bottomMargin: 3
                                spacing: Kirigami.Units.smallSpacing
                                Canvas {
                                    width: Math.round(Kirigami.Units.gridUnit * 0.5)
                                    height: Math.round(Kirigami.Units.gridUnit * 0.55)
                                    anchors.verticalCenter: parent.verticalCenter
                                    rotation: space.row.folded ? 0 : 90
                                    Behavior on rotation { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                                    onPaint: {
                                        const c = getContext("2d");
                                        c.reset();
                                        c.beginPath(); c.moveTo(0, 0); c.lineTo(width, height / 2); c.lineTo(0, height); c.closePath();
                                        c.fillStyle = "#f5c542"; c.fill();
                                    }
                                }
                                Text {
                                    text: String(space.row.label || "")
                                    color: Kirigami.Theme.textColor
                                    font.family: Kirigami.Theme.defaultFont.family
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.78)
                                    font.weight: Font.Bold
                                    font.letterSpacing: 0.6
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                                // The space herdr is showing now.
                                Rectangle {
                                    visible: space.row.focused === true
                                    width: 6; height: 6; radius: 3
                                    color: "#f5c542"
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                                Text {
                                    visible: String(space.row.tab || "") !== ""
                                    text: "›  " + String(space.row.tab || "")
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.6
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }
                            Rectangle {
                                anchors.left: spaceHead.right
                                anchors.right: spaceCounts.left
                                anchors.margins: Kirigami.Units.smallSpacing * 1.5
                                anchors.verticalCenter: spaceHead.verticalCenter
                                height: 1
                                gradient: Gradient {
                                    orientation: Gradient.Horizontal
                                    GradientStop { position: 0; color: Qt.alpha("#f5c542", 0.7) }
                                    GradientStop { position: 1; color: Qt.alpha("#f5c542", 0.08) }
                                }
                            }
                            Row {
                                id: spaceCounts
                                anchors.right: parent.right
                                anchors.rightMargin: 2
                                anchors.verticalCenter: spaceHead.verticalCenter
                                spacing: Kirigami.Units.smallSpacing
                                Text {
                                    visible: Number(space.row.working || 0) > 0
                                    text: i18n("%1 in battle", Number(space.row.working || 0))
                                    color: "#7dffb0"
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                                Rectangle {
                                    visible: Number(space.row.waiting || 0) > 0
                                    width: Math.max(height, waitText.implicitWidth + 8)
                                    height: Math.round(Kirigami.Units.gridUnit * 0.85)
                                    radius: height / 2
                                    color: "#e0484c"
                                    border.color: "#ffffff"
                                    anchors.verticalCenter: parent.verticalCenter
                                    Text {
                                        id: waitText
                                        anchors.centerIn: parent
                                        text: String(space.row.waiting || 0)
                                        color: "white"
                                        font.family: "monospace"
                                        font.bold: true
                                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                                    }
                                }
                                Text {
                                    text: String(space.row.total || 0)
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.55
                                    font.family: "monospace"
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }
                            HoverHandler { cursorShape: Qt.PointingHandCursor }
                            TapHandler { onTapped: home.toggleSpace(space.sid) }
                            Accessible.role: Accessible.Button
                            Accessible.name: String(space.row.label || "")
                        }
                    }

                    // A tab inside a space that has several: a small plate, set in.
                    DelegateChoice {
                        roleValue: "tab"
                        Item {
                            id: tabRow
                            required property string sid
                            readonly property var row: home.byId[tabRow.sid] || ({})
                            width: list.width
                            height: Math.round(Kirigami.Units.gridUnit * 1.25)

                            Rectangle {
                                id: tabPlate
                                x: Math.round(Kirigami.Units.gridUnit * 0.9)
                                anchors.verticalCenter: parent.verticalCenter
                                width: tabText.implicitWidth + Kirigami.Units.largeSpacing
                                height: Math.round(Kirigami.Units.gridUnit * 1.05)
                                radius: 4
                                color: Qt.alpha(Kirigami.Theme.textColor, 0.09)
                                border.width: 1
                                border.color: Qt.alpha(Kirigami.Theme.textColor, 0.18)
                                Text {
                                    id: tabText
                                    anchors.centerIn: parent
                                    text: String(tabRow.row.label || "") + "  " + String(tabRow.row.total || "")
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.8
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                                    font.weight: Font.DemiBold
                                }
                            }
                            Rectangle {
                                anchors.left: tabPlate.right
                                anchors.right: parent.right
                                anchors.leftMargin: Kirigami.Units.smallSpacing
                                anchors.verticalCenter: parent.verticalCenter
                                height: 1
                                color: Qt.alpha(Kirigami.Theme.textColor, 0.1)
                            }
                        }
                    }

                    DelegateChoice {
                        roleValue: "session"
                        BattleStrip {
                            id: one
                            required property string sid
                            required property int index
                            readonly property var entry: home.byId[one.sid] || null
                            width: list.width
                            session: one.entry ? one.entry.session : null
                            // The space and tab are the headers above; no need to repeat them.
                            workspaceLabel: ""
                            units: home.units
                            unitDir: one.entry ? home.unitDirOf(one.entry.session) : ""
                            level: home.animationLevel
                            playing: home.playing
                            dimmed: home.current !== null && home.current.machine.reachable === false
                            order: index
                            instant: !arriving.running
                            backdrop: home.stripOpacity
                            onOpened: home.openSession(one.sid)
                        }
                    }
                }

                PlasmaComponents.Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: Kirigami.Units.gridUnit * 2
                    visible: home.daemon !== null && home.daemon.registered && ids.count === 0
                    text: home.current !== null && home.current.machine.reachable === false
                          ? i18n("This machine cannot be reached · last seen %1", Logic.agoText(home.current.machine.lastSeen, Date.now()))
                          : i18n("No sessions here")
                    opacity: 0.6
                }
            }
        }

        // ── Storage, in one line ────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            visible: home.daemon !== null && home.daemon.storageAvailable
            spacing: Kirigami.Units.largeSpacing

            Repeater {
                model: home.daemon !== null ? home.daemon.storageProviders : []
                RowLayout {
                    required property var modelData
                    spacing: Kirigami.Units.smallSpacing
                    StateDot { token: Drop.providerToken(String(modelData.state || "")) }
                    PlasmaComponents.Label {
                        text: String(modelData.label || modelData.id || "") + " · " + Drop.providerNote(modelData)
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                    }
                }
            }
            Item { Layout.fillWidth: true }
            PlasmaComponents.Label {
                visible: home.daemon !== null && home.daemon.recentFiles.length > 0
                text: home.daemon !== null && home.daemon.recentFiles.length > 0
                      ? i18n("Latest: %1", Drop.basename(String(home.daemon.recentFiles[0].path || ""))) : ""
                font: Kirigami.Theme.smallFont
                opacity: 0.6
                elide: Text.ElideMiddle
                Layout.maximumWidth: Kirigami.Units.gridUnit * 16
            }
            PlasmaComponents.ToolButton {
                icon.name: "view-refresh"
                text: i18n("Refresh")
                display: PlasmaComponents.AbstractButton.IconOnly
                onClicked: home.daemon.loadStorage()
            }
        }
    }
}
