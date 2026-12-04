// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home: the sessions as battles. Tabs in the game's style choose the machine;
// under them, one column of battle strips, the ones that need a person first.
// A thin line at the bottom says how storage is doing.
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

    readonly property var machines: Home.machines(home.daemon !== null ? home.daemon.rows : [])
    // The machine whose battles show; "" means the first (this computer).
    property string chosen: ""
    readonly property var current: {
        for (let i = 0; i < home.machines.length; i++)
            if (String(home.machines[i].machine.id) === home.chosen)
                return home.machines[i];
        return home.machines.length > 0 ? home.machines[0] : null;
    }
    readonly property var battles: Home.battles(home.current)

    // id -> { session, workspace }, replaced on every update.
    property var byId: ({})
    property string shownMachine: ""
    onBattlesChanged: home.sync()
    Component.onCompleted: home.sync()
    // Strips slide in for a moment after the tab changes, not while scrolling.
    Timer { id: arriving; interval: 900 }

    function sync() {
        const map = {}, want = [];
        home.battles.forEach(b => { const id = String(b.session.id); map[id] = b; want.push(id); });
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
                ids.insert(i, { sid: want[i] });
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

        // ── The machines, as the game's tabs: chamfered plates on a gold rule ──
        Item {
            Layout.fillWidth: true
            implicitHeight: tabs.height + 2
            visible: home.machines.length > 0

            Row {
                id: tabs
                spacing: 3
                Repeater {
                    model: home.machines

                    Item {
                        id: tab
                        required property var modelData
                        readonly property bool on: home.current !== null
                                                   && String(home.current.machine.id) === String(tab.modelData.machine.id)
                        readonly property var counts: Home.machineCounts(tab.modelData)
                        readonly property bool down: tab.modelData.machine.reachable === false
                        width: label.implicitWidth + Kirigami.Units.gridUnit * 1.6
                        height: Kirigami.Units.gridUnit * 1.9
                        opacity: tab.down ? 0.55 : 1

                        // A plate with its top corners cut, as the game's tabs are.
                        Canvas {
                            id: plate
                            anchors.fill: parent
                            property bool on: tab.on
                            property bool hot: tabHover.hovered
                            onOnChanged: requestPaint()
                            onHotChanged: requestPaint()
                            onPaint: {
                                const c = getContext("2d"), w = width, h = height, k = 7;
                                c.reset();
                                c.beginPath();
                                c.moveTo(k, 0); c.lineTo(w - k, 0); c.lineTo(w, k); c.lineTo(w, h); c.lineTo(0, h); c.lineTo(0, k);
                                c.closePath();
                                const g = c.createLinearGradient(0, 0, 0, h);
                                if (plate.on) {
                                    g.addColorStop(0, "#f7d060"); g.addColorStop(0.55, "#d9a02a"); g.addColorStop(1, "#b97c0a");
                                } else {
                                    g.addColorStop(0, plate.hot ? "#2f4066" : "#24314c"); g.addColorStop(1, "#0b1324");
                                }
                                c.fillStyle = g;
                                c.fill();
                                c.lineWidth = 1;
                                c.strokeStyle = plate.on ? "#fff2b8" : "rgba(201,211,230,0.35)";
                                c.stroke();
                            }
                        }
                        RowLayout {
                            id: label
                            anchors.centerIn: parent
                            spacing: Kirigami.Units.smallSpacing
                            Text {
                                text: String(tab.modelData.machine.label || tab.modelData.machine.id)
                                color: tab.on ? "#2a1c00" : "#cfd8ea"
                                font.family: Kirigami.Theme.defaultFont.family
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                                font.weight: Font.DemiBold
                            }
                            Text {
                                text: tab.down ? i18n("offline") : String(tab.counts.total)
                                color: tab.on ? "#5a3d00" : "#7584a6"
                                font.family: "monospace"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                            }
                            // Someone on that machine is waiting: the game's red badge.
                            Rectangle {
                                visible: tab.counts.waiting > 0
                                implicitWidth: Math.max(implicitHeight, badgeText.implicitWidth + 8)
                                implicitHeight: Math.round(Kirigami.Units.gridUnit * 0.85)
                                radius: implicitHeight / 2
                                color: "#e0484c"
                                border.color: "#600"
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
                        TapHandler { onTapped: home.chosen = String(tab.modelData.machine.id) }
                    }
                }
            }
            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 2
                color: "#c99014"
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

                delegate: BattleStrip {
                    id: one
                    required property string sid
                    required property int index
                    readonly property var entry: home.byId[one.sid] || null
                    width: list.width
                    session: one.entry ? one.entry.session : null
                    workspaceLabel: one.entry ? one.entry.workspace : ""
                    units: home.units
                    unitDir: one.entry ? home.unitDirOf(one.entry.session) : ""
                    level: home.animationLevel
                    playing: home.playing
                    dimmed: home.current !== null && home.current.machine.reachable === false
                    order: index
                    instant: !arriving.running
                    onOpened: home.openSession(one.sid)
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
