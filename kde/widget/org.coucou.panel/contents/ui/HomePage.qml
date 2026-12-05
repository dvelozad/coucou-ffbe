// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home: the sessions as battles. Tabs in the game's style choose the machine;
// under them, one column laid out as herdr is: each space, its tabs, and a
// battle strip per session (in a tab, the ones that need a person first).
// A thin line at the bottom says how storage is doing.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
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
    // What the page needs: its tabs, controls and storage line, and the whole list.
    readonly property real wantedHeight: Kirigami.Units.gridUnit * 7 + Math.max(Kirigami.Units.gridUnit * 6, list.contentHeight)
                                        + (usageRow.visible ? usageRow.implicitHeight + Kirigami.Units.smallSpacing : 0)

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
    // What the reader folded or opened by hand: { "space:<id>": true | false }.
    property var folded: ({})
    // How spaces start ("open" | "folded" | "active") and how a session shows
    // ("battles" | "compact" | "lines").
    property string spaceFold: "open"
    property string listStyle: "battles"
    // A space's tabs side by side ("columns") or one under the other ("stacked").
    property string tabLayout: "columns"
    readonly property var spaceList: Home.spaces(home.current)
    readonly property var battles: Home.outline(home.current, home.folded, home.spaceFold, "", home.tabLayout === "columns")
    readonly property var styles: [
        { value: "battles", icon: "view-list-icons", label: i18n("Battles") },
        { value: "compact", icon: "view-list-details", label: i18n("Compact battles") },
        { value: "lines", icon: "view-list-text", label: i18n("Plain lines") }
    ]
    readonly property int styleIndex: {
        for (let i = 0; i < home.styles.length; i++)
            if (home.styles[i].value === home.listStyle)
                return i;
        return 0;
    }

    signal optionChosen(string name, string value)

    function toggleSpace(key, now) {
        const next = Object.assign({}, home.folded);
        next[key] = !now;
        home.folded = next;
    }
    function foldAll(closed) {
        const next = {};
        home.spaceList.forEach(s => { next[s.key] = closed; });
        home.folded = next;
    }
    readonly property bool allFolded: {
        const rows = home.battles;
        for (let i = 0; i < rows.length; i++)
            if (rows[i].kind === "space" && !rows[i].folded)
                return false;
        return rows.length > 0;
    }
    function moodColor(mood) {
        return mood === "waiting" ? "#ff6b6b" : mood === "working" ? "#7dffb0"
             : mood === "unseen" ? "#fff2b8" : mood === "focused" ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.3);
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
                    Behavior on scale { ScaleAnimator { duration: 80 } }

                    RowLayout {
                        id: label
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing

                        // The menu's pointer, on the chosen one; it nudges, as the cursor does.
                        Item {
                            id: cursor
                            visible: tab.on
                            implicitWidth: Math.round(Kirigami.Units.gridUnit * 0.55)
                            implicitHeight: Math.round(Kirigami.Units.gridUnit * 0.6)
                            Layout.preferredWidth: implicitWidth
                            Layout.preferredHeight: implicitHeight
                            property real nudge: 0
                            transform: Translate { x: cursor.nudge }

                            Shape {
                                id: pointer
                                anchors.fill: parent
                                preferredRendererType: Shape.CurveRenderer
                                ShapePath {
                                    fillColor: "#ffffff"
                                    strokeColor: "#0a1030"
                                    strokeWidth: 1
                                    PathMove { x: 0; y: 0 }
                                    PathLine { x: pointer.width; y: pointer.height / 2 }
                                    PathLine { x: 0; y: pointer.height }
                                    PathLine { x: 0; y: 0 }
                                }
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

        // ── The list's own controls: how sessions show, and a fold for every space ──
        RowLayout {
            Layout.fillWidth: true
            visible: home.machines.length > 0
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: home.current ? Home.machineNote(home.current) + "  ·  " + i18np("%1 space", "%1 spaces", home.spaceList.length) : ""
                color: Kirigami.Theme.textColor
                opacity: 0.55
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                elide: Text.ElideRight
            }
            // One segment per way of showing a session.
            Repeater {
                model: home.styles
                PlasmaComponents.ToolButton {
                    required property var modelData
                    required property int index
                    icon.name: modelData.icon
                    text: modelData.label
                    display: PlasmaComponents.AbstractButton.IconOnly
                    checkable: true
                    checked: home.styleIndex === index
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.5)
                    implicitWidth: implicitHeight
                    onClicked: home.optionChosen("listStyle", String(modelData.value))
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
            }
            Item { implicitWidth: Kirigami.Units.smallSpacing }
            PlasmaComponents.ToolButton {
                icon.name: "view-split-left-right"
                text: home.tabLayout === "columns" ? i18n("Tabs side by side (click to stack them)") : i18n("Tabs stacked (click to set them side by side)")
                display: PlasmaComponents.AbstractButton.IconOnly
                checkable: true
                checked: home.tabLayout === "columns"
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.5)
                implicitWidth: implicitHeight
                onClicked: home.optionChosen("tabLayout", home.tabLayout === "columns" ? "stacked" : "columns")
                PlasmaComponents.ToolTip.text: text
                PlasmaComponents.ToolTip.visible: hovered
                PlasmaComponents.ToolTip.delay: 500
            }
            PlasmaComponents.ToolButton {
                icon.name: home.allFolded ? "expand-all" : "collapse-all"
                text: home.allFolded ? i18n("Open every space") : i18n("Fold every space")
                display: PlasmaComponents.AbstractButton.IconOnly
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.5)
                implicitWidth: implicitHeight
                onClicked: home.foldAll(!home.allFolded)
                PlasmaComponents.ToolTip.text: text
                PlasmaComponents.ToolTip.visible: hovered
                PlasmaComponents.ToolTip.delay: 500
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
                spacing: home.listStyle === "lines" ? 2 : Kirigami.Units.smallSpacing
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
                            required property int index
                            readonly property string mood: Home.mood(space.row)
                            // Room above every space but the first, to tell them apart.
                            readonly property real lead: space.index > 0 ? Math.round(Kirigami.Units.gridUnit * 0.75) : 3
                            width: list.width
                            height: Math.round(Kirigami.Units.gridUnit * 1.75) + space.lead

                            // The space's plate: lit where something happens, gold where herdr is looking.
                            Rectangle {
                                anchors.fill: parent
                                anchors.topMargin: space.lead
                                radius: 5
                                color: space.mood === "quiet" ? Qt.alpha(Kirigami.Theme.textColor, spaceHover.hovered ? 0.09 : 0.045)
                                                              : Qt.alpha(home.moodColor(space.mood), spaceHover.hovered ? 0.2 : 0.12)
                                border.width: space.row.focused === true ? 1 : 0
                                border.color: Qt.alpha("#f5c542", 0.7)
                                Behavior on color { ColorAnimation { duration: 160 } }
                                // The marker on its edge.
                                Rectangle {
                                    x: 0; y: 3
                                    width: 3; height: parent.height - 6
                                    radius: 1.5
                                    color: home.moodColor(space.mood)
                                    SequentialAnimation on opacity {
                                        running: (space.mood === "working" || space.mood === "waiting") && home.playing && home.animationLevel !== "off"
                                        loops: Animation.Infinite
                                        OpacityAnimator { to: 0.35; duration: 700 }
                                        OpacityAnimator { to: 1; duration: 700 }
                                    }
                                }
                            }

                            Row {
                                id: spaceHead
                                anchors.left: parent.left
                                anchors.leftMargin: Kirigami.Units.smallSpacing * 2.5
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.verticalCenterOffset: space.lead / 2
                                spacing: Kirigami.Units.smallSpacing
                                Shape {
                                    id: marker
                                    width: Math.round(Kirigami.Units.gridUnit * 0.5)
                                    height: Math.round(Kirigami.Units.gridUnit * 0.55)
                                    anchors.verticalCenter: parent.verticalCenter
                                    rotation: space.row.folded ? 0 : 90
                                    Behavior on rotation { RotationAnimator { duration: 140; easing.type: Easing.OutCubic } }
                                    preferredRendererType: Shape.CurveRenderer
                                    ShapePath {
                                        fillColor: "#f5c542"
                                        strokeWidth: -1
                                        PathMove { x: 0; y: 0 }
                                        PathLine { x: marker.width; y: marker.height / 2 }
                                        PathLine { x: 0; y: marker.height }
                                        PathLine { x: 0; y: 0 }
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
                                Text {
                                    visible: space.row.focused === true
                                    text: i18n("in focus")
                                    color: "#f5c542"
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.56)
                                    font.capitalization: Font.AllUppercase
                                    font.weight: Font.DemiBold
                                    font.letterSpacing: 0.5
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
                                anchors.rightMargin: Kirigami.Units.smallSpacing * 2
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
                            HoverHandler { id: spaceHover; cursorShape: Qt.PointingHandCursor }
                            TapHandler { onTapped: home.toggleSpace(space.sid, space.row.folded === true) }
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

                            TabPlate {
                                id: tabPlate
                                x: Math.round(Kirigami.Units.gridUnit * 0.9)
                                anchors.verticalCenter: parent.verticalCenter
                                tab: tabRow.row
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
                        SessionRow {
                            id: one
                            required property string sid
                            required property int index
                            readonly property var entry: home.byId[one.sid] || null
                            width: list.width
                            style: home.listStyle
                            session: one.entry ? one.entry.session : null
                            units: home.units
                            unitDir: one.entry ? home.unitDirOf(one.entry.session) : ""
                            level: home.animationLevel
                            playing: home.playing
                            dimmed: home.current !== null && home.current.machine.reachable === false
                            order: one.index
                            instant: !arriving.running
                            backdrop: home.stripOpacity
                            onOpened: home.openSession(one.sid)
                        }
                    }

                    // A space's tabs side by side: a column each, its sessions under its name.
                    DelegateChoice {
                        roleValue: "tabs"
                        Item {
                            id: tabsRow
                            required property string sid
                            readonly property var row: home.byId[tabsRow.sid] || ({})
                            readonly property var tabs: tabsRow.row.tabs || []
                            readonly property int columns: Home.columnCount(tabsRow.width, Kirigami.Units.gridUnit * 17, tabsRow.tabs.length, 3)
                            readonly property real gap: Kirigami.Units.smallSpacing * 1.5
                            readonly property real columnWidth: (width - gap * (columns - 1)) / columns
                            width: list.width
                            height: grid.implicitHeight

                            Grid {
                                id: grid
                                width: parent.width
                                columns: tabsRow.columns
                                columnSpacing: tabsRow.gap
                                rowSpacing: Kirigami.Units.largeSpacing
                                verticalItemAlignment: Grid.AlignTop

                                Repeater {
                                    model: tabsRow.tabs

                                    Column {
                                        id: tabColumn
                                        required property var modelData
                                        width: tabsRow.columnWidth
                                        spacing: home.listStyle === "lines" ? 2 : Kirigami.Units.smallSpacing

                                        Item {
                                            width: parent.width
                                            height: Math.round(Kirigami.Units.gridUnit * 1.3)
                                            TabPlate {
                                                id: columnPlate
                                                anchors.verticalCenter: parent.verticalCenter
                                                tab: tabColumn.modelData
                                            }
                                            Rectangle {
                                                anchors.left: columnPlate.right
                                                anchors.right: parent.right
                                                anchors.leftMargin: Kirigami.Units.smallSpacing
                                                anchors.verticalCenter: parent.verticalCenter
                                                height: 1
                                                color: Qt.alpha(Kirigami.Theme.textColor, 0.1)
                                            }
                                        }
                                        Repeater {
                                            model: tabColumn.modelData.sessions || []
                                            SessionRow {
                                                required property var modelData
                                                required property int index
                                                width: tabColumn.width
                                                // A column is narrow: the full strip gives way to the compact one.
                                                style: home.listStyle === "battles" && tabsRow.columns > 1 ? "compact" : home.listStyle
                                                session: modelData
                                                units: home.units
                                                unitDir: home.unitDirOf(modelData)
                                                level: home.animationLevel
                                                playing: home.playing
                                                dimmed: home.current !== null && home.current.machine.reachable === false
                                                order: index
                                                instant: true
                                                backdrop: home.stripOpacity
                                                onOpened: home.openSession(String(modelData.id))
                                            }
                                        }
                                    }
                                }
                            }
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

        // ── How much of each AI plan is spent ───────────────────────────────
        RowLayout {
            id: usageRow
            Layout.fillWidth: true
            visible: usage.visible
            spacing: Kirigami.Units.largeSpacing

            UsageGauge {
                id: usage
                Layout.fillWidth: true
                plans: home.daemon !== null ? home.daemon.usagePlans : []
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
