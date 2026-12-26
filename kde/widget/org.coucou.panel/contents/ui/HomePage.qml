// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Home: one list, laid out as herdr is. Each space has a heading, its tabs a
// smaller one, and every session one row: who it is, what it is doing, and one
// status word in a column of its own. A session that asks for something opens
// in place, under its row, with the request and its buttons. A request whose
// session has no row on show (a folded space, another machine) stands above
// the list, so none is ever out of reach.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as Controls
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
    property var look: null
    property string animationLevel: "full"
    property bool playing: true
    // The dashboard is open and this page is the one on show: a request card
    // only counts as shown to the user then.
    property bool open: true
    // How spaces start: "open" | "folded" | "active".
    property string spaceFold: "open"

    signal openSession(string sessionId)
    signal startService()
    // What the daemon answered to "Remember and allow".
    signal ruleResult(var reply)

    // The spacing scale: 4, 8, 12, 16.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)
    readonly property real avatar: Math.round(Kirigami.Units.gridUnit * 2.2)
    // Where a row's words start: past the avatar.
    readonly property real indent: home.avatar + home.s3
    readonly property real statusWidth: Math.round(Kirigami.Units.gridUnit * 5.25)

    readonly property real wantedHeight: toolbar.height + footer.height + Kirigami.Units.gridUnit
                                        + Math.max(Kirigami.Units.gridUnit * 8, list.contentHeight)

    readonly property var machines: Home.machines(home.daemon !== null ? home.daemon.rows : [])
    // The machine whose sessions show; "" means the first (this computer).
    property string chosen: ""
    readonly property var current: {
        for (let i = 0; i < home.machines.length; i++)
            if (String(home.machines[i].machine.id) === home.chosen)
                return home.machines[i];
        return home.machines.length > 0 ? home.machines[0] : null;
    }
    readonly property bool unreachable: home.current !== null && home.current.machine.reachable === false
    // What the reader folded or opened by hand: { "space:<id>": true | false }.
    property var folded: ({})
    readonly property var outline: Home.outline(home.current, home.folded, home.spaceFold, "", false)

    readonly property var requests: home.daemon !== null ? home.daemon.requests : []
    readonly property var asked: Home.requestsBySession(home.requests)
    readonly property var strays: Home.strayRequests(home.requests, home.outline)
    readonly property string firstRequest: home.requests.length > 0 ? String(home.requests[0].id) : ""

    // The clock behind "3 min ago"; it moves while the page is on show.
    property real nowMs: Date.now()
    Timer {
        interval: 30000
        repeat: true
        running: home.open
        onTriggered: home.nowMs = Date.now()
    }

    function toggleSpace(key, now) {
        const next = Object.assign({}, home.folded);
        next[key] = !now;
        home.folded = next;
    }

    function unitDirOf(session) {
        return home.daemon !== null ? home.daemon.unitFor(session, Anim.localUnit(session.id)) : "";
    }

    function statusText(token) {
        return token === "needs" ? i18n("Needs you")
             : token === "error" ? i18n("Error")
             : token === "working" ? i18n("Working")
             : token === "done" ? i18n("Done")
             : token === "gone" ? i18n("Gone")
             : i18n("Idle");
    }

    function statusColor(token) {
        return token === "needs" ? Kirigami.Theme.neutralTextColor
             : token === "error" ? Kirigami.Theme.negativeTextColor
             : token === "idle" || token === "gone" ? Qt.alpha(Kirigami.Theme.textColor, 0.6)
             : Kirigami.Theme.textColor;
    }

    function machineLine(group) {
        const name = String(group.machine.label || group.machine.id);
        if (group.machine.reachable === false)
            return i18n("%1, offline", name);
        const counts = Home.machineCounts(group);
        const total = i18np("%1 session", "%1 sessions", counts.total);
        return counts.waiting > 0
            ? i18n("%1, %2, %3", name, total, i18np("%1 needs you", "%1 need you", counts.waiting))
            : i18n("%1, %2", name, total);
    }

    // key -> the row (a space, a tab or a session), replaced on every update.
    property var byId: ({})
    property string shownMachine: ""
    onOutlineChanged: home.sync()
    Component.onCompleted: home.sync()

    function sync() {
        const map = {}, want = [];
        home.outline.forEach(b => { map[b.key] = b; want.push(b.key); });
        home.byId = map;
        const machine = home.current ? String(home.current.machine.id) : "";
        let same = machine === home.shownMachine && ids.count === want.length;
        for (let i = 0; same && i < want.length; i++)
            same = ids.get(i).sid === want[i];
        if (same)
            return;
        if (machine !== home.shownMachine) {
            home.shownMachine = machine;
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

    // A new request: bring its row into view, so the card can be read.
    property int requestCount: 0
    onRequestsChanged: {
        const count = home.requests.length;
        if (count > home.requestCount && home.firstRequest !== "")
            Qt.callLater(home.bringToView, String(home.requests[0].session || ""));
        home.requestCount = count;
    }
    function bringToView(sessionId) {
        if (home.strays.length > 0) {
            list.positionViewAtBeginning();
            return;
        }
        for (let i = 0; i < ids.count; i++)
            if (ids.get(i).sid === sessionId) {
                list.positionViewAtIndex(i, ListView.Contain);
                return;
            }
    }

    // One request, with everything a decision needs wired to the daemon.
    component RequestCard: ApprovalCard {
        id: ask
        popupOpen: home.open
        queueCount: home.requests.length
        keyboardCard: ask.request !== null && String(ask.request.id) === home.firstRequest
        shownAtMs: home.daemon !== null && ask.request !== null ? home.daemon.shownAtFor(ask.request.id) : 0
        look: home.look
        onShowed: function (requestId) { home.daemon.shown(requestId) }
        onDecision: function (requestId, decision, evidence) {
            home.daemon.decide(requestId, decision, evidence);
        }
        onAnswered: function (requestId, answers, evidence) {
            home.daemon.answer(requestId, answers, evidence);
        }
        onHandBackRequested: function (requestId) { home.daemon.handBack(requestId) }
        onAlwaysAllowRequested: function (requestId, evidence) {
            home.daemon.decideAlways(requestId, evidence, function (reply) {
                home.ruleResult(reply);
            });
        }
        onAnsweredText: function (requestId, text, evidence) {
            home.daemon.answerText(requestId, text, evidence);
        }
    }

    component Chevron: Shape {
        id: chevron
        property bool down: false
        property color ink: Kirigami.Theme.textColor
        width: 10
        height: 10
        preferredRendererType: Shape.CurveRenderer
        rotation: chevron.down ? 90 : 0
        ShapePath {
            strokeColor: chevron.ink
            strokeWidth: 1.6
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            fillColor: "transparent"
            PathMove { x: 3.5; y: 1.5 }
            PathLine { x: 7; y: 5 }
            PathLine { x: 3.5; y: 8.5 }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // "Coucou is not running": the one thing the widget can do about it.
        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: home.s2
            visible: home.daemon !== null && !home.daemon.registered
            spacing: home.s2

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("Coucou is not running")
                color: Kirigami.Theme.negativeTextColor
                wrapMode: Text.Wrap
            }
            PlasmaComponents.Button {
                text: i18n("Start")
                onClicked: home.startService()
            }
        }

        // A daemon that speaks another contract, or another visible failure.
        PlasmaComponents.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: home.s2
            visible: home.daemon !== null && home.daemon.registered
                     && home.daemon.errorText !== ""
            text: home.daemon ? home.daemon.errorText : ""
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
        }

        // ── Which machine, and how much of each plan is spent ────────────────
        Item {
            id: toolbar
            Layout.fillWidth: true
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 2.25)
            visible: home.machines.length > 0

            // With one machine there is nothing to choose: its name, as words.
            Rectangle {
                id: machineButton
                readonly property bool choice: home.machines.length > 1
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                width: machineRow.implicitWidth + (machineButton.choice ? home.s2 * 2 : 0)
                height: Math.round(Kirigami.Units.gridUnit * 1.6)
                radius: 6
                color: machineButton.choice && machineHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent"
                border.width: machineButton.choice ? 1 : 0
                border.color: Qt.alpha(Kirigami.Theme.textColor, 0.25)
                Behavior on color { ColorAnimation { duration: 120 } }

                Row {
                    id: machineRow
                    anchors.centerIn: parent
                    spacing: home.s2
                    Text {
                        text: home.current ? String(home.current.machine.label || home.current.machine.id) : ""
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Chevron {
                        visible: machineButton.choice
                        down: true
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
                HoverHandler {
                    id: machineHover
                    enabled: machineButton.choice
                    cursorShape: Qt.PointingHandCursor
                }
                TapHandler {
                    enabled: machineButton.choice
                    onTapped: machineMenu.popup(machineButton, 0, machineButton.height + 2)
                }
                Accessible.role: machineButton.choice ? Accessible.ButtonMenu : Accessible.StaticText
                Accessible.name: home.current ? i18n("Machine: %1", home.machineLine(home.current)) : ""

                Controls.Menu {
                    id: machineMenu
                    Repeater {
                        model: home.machines
                        Controls.MenuItem {
                            required property var modelData
                            text: home.machineLine(modelData)
                            checkable: true
                            checked: home.current !== null
                                     && String(home.current.machine.id) === String(modelData.machine.id)
                            onTriggered: home.chosen = String(modelData.machine.id)
                        }
                    }
                }
            }

            // Another machine has someone waiting: said beside the picker.
            Text {
                id: elsewhere
                readonly property int waiting: {
                    let n = 0;
                    for (let i = 0; i < home.machines.length; i++)
                        if (home.machines[i] !== home.current)
                            n += Home.machineCounts(home.machines[i]).waiting;
                    return n;
                }
                visible: elsewhere.waiting > 0
                anchors.left: machineButton.right
                anchors.leftMargin: home.s2
                anchors.verticalCenter: parent.verticalCenter
                text: i18np("%1 needs you elsewhere", "%1 need you elsewhere", elsewhere.waiting)
                color: Kirigami.Theme.neutralTextColor
                font: Kirigami.Theme.smallFont
            }

            UsageGauge {
                id: usageInline
                readonly property bool fits: usageInline.naturalWidth > 0
                    && usageInline.naturalWidth <= toolbar.width - machineButton.width - home.s4
                       - (elsewhere.visible ? elsewhere.width + home.s2 : 0)
                visible: usageInline.rows.length > 0 && usageInline.fits
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: usageInline.naturalWidth
                rightAligned: true
                plans: home.daemon !== null ? home.daemon.usagePlans : []
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: home.line
            visible: toolbar.visible
        }

        // ── The list ─────────────────────────────────────────────────────────
        // Only the rows in view exist, and a session update changes a row in
        // place: the list holds ids, the rows look their session up.
        //
        // The scroll bar has a gutter of its own, always: rows are as wide
        // whether it shows or not, so nothing reflows when the list grows.
        ListView {
                id: list
                Layout.fillWidth: true
                Layout.fillHeight: true
                readonly property real room: Math.max(0, list.width - bar.width - home.s1)
                Controls.ScrollBar.vertical: PlasmaComponents.ScrollBar { id: bar }
                clip: true
                spacing: 0
                cacheBuffer: Kirigami.Units.gridUnit * 12
                model: ListModel { id: ids }
                boundsBehavior: Flickable.StopAtBounds

                // Requests no row can carry.
                header: Column {
                    width: list.room
                    spacing: home.s2
                    topPadding: home.strays.length > 0 ? home.s3 : 0
                    bottomPadding: home.strays.length > 0 ? home.s2 : 0

                    Repeater {
                        model: home.strays
                        RequestCard {
                            required property var modelData
                            required property int index
                            width: list.room
                            request: modelData
                            session: home.daemon !== null && home.daemon.byId[modelData.session] !== undefined
                                     ? home.daemon.byId[modelData.session] : null
                            queueIndex: index
                        }
                    }
                }

                delegate: DelegateChooser {
                    role: "kind"

                    // A herdr space: its name, and what is in it, in words.
                    DelegateChoice {
                        roleValue: "space"
                        Item {
                            id: space
                            required property string sid
                            required property int index
                            readonly property var row: home.byId[space.sid] || ({})
                            // Room above every space but the first, to tell them apart.
                            readonly property real lead: space.index > 0 ? home.s3 : 0
                            width: list.room
                            height: Math.round(Kirigami.Units.gridUnit * 2) + space.lead

                            Rectangle {
                                anchors.fill: parent
                                anchors.topMargin: space.lead
                                radius: 6
                                color: spaceHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                                Behavior on color { ColorAnimation { duration: 120 } }
                            }
                            RowLayout {
                                anchors.fill: parent
                                anchors.topMargin: space.lead
                                anchors.leftMargin: home.s1
                                anchors.rightMargin: home.s1
                                spacing: home.s2

                                Chevron {
                                    down: space.row.folded !== true
                                    opacity: 0.7
                                }
                                Text {
                                    Layout.maximumWidth: implicitWidth + 1
                                    Layout.fillWidth: true
                                    text: String(space.row.label || "")
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.textColor
                                    font.family: Kirigami.Theme.defaultFont.family
                                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }
                                // The one tab of a space that has a single tab, and
                                // whether herdr is showing this space now.
                                Text {
                                    Layout.fillWidth: true
                                    text: {
                                        const tab = String(space.row.tab || "");
                                        if (space.row.focused === true)
                                            return tab !== "" ? i18n("%1, in focus", tab) : i18n("in focus");
                                        return tab;
                                    }
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.6
                                    font: Kirigami.Theme.smallFont
                                    elide: Text.ElideRight
                                }
                                Text {
                                    text: {
                                        const total = i18np("%1 session", "%1 sessions", Number(space.row.total || 0));
                                        const working = Number(space.row.working || 0);
                                        return working > 0 ? i18n("%1, %2 working", total, working) : total;
                                    }
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.6
                                    font: Kirigami.Theme.smallFont
                                }
                                Text {
                                    visible: Number(space.row.waiting || 0) > 0
                                    text: i18np("%1 needs you", "%1 need you", Number(space.row.waiting || 0))
                                    color: Kirigami.Theme.neutralTextColor
                                    font.family: Kirigami.Theme.smallFont.family
                                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                                    font.weight: Font.DemiBold
                                }
                            }
                            HoverHandler { id: spaceHover; cursorShape: Qt.PointingHandCursor }
                            TapHandler { onTapped: home.toggleSpace(space.sid, space.row.folded === true) }
                            Accessible.role: Accessible.Button
                            Accessible.name: String(space.row.label || "")
                        }
                    }

                    // A tab inside a space that has several: its name, smaller.
                    DelegateChoice {
                        roleValue: "tab"
                        Item {
                            id: tabRow
                            required property string sid
                            readonly property var row: home.byId[tabRow.sid] || ({})
                            width: list.room
                            height: Math.round(Kirigami.Units.gridUnit * 1.6)

                            Text {
                                anchors.left: parent.left
                                anchors.leftMargin: home.s1
                                anchors.bottom: parent.bottom
                                anchors.bottomMargin: home.s1
                                text: i18np("%1, %2 session", "%1, %2 sessions",
                                            String(tabRow.row.label || ""), Number(tabRow.row.total || 0))
                                textFormat: Text.PlainText
                                color: Kirigami.Theme.textColor
                                opacity: 0.6
                                font: Kirigami.Theme.smallFont
                            }
                        }
                    }

                    DelegateChoice {
                        roleValue: "session"
                        Item {
                            id: one
                            required property string sid
                            required property int index
                            readonly property var entry: home.byId[one.sid] || null
                            readonly property var session: one.entry ? one.entry.session : null
                            readonly property string token: Home.statusToken(one.session)
                            readonly property var asks: home.asked[one.sid] || []
                            readonly property string title: one.session ? String(one.session.title || "") : ""
                            readonly property string harness: one.session
                                ? String(one.session.harnessLabel || one.session.harness || "") : ""
                            readonly property string task: one.session
                                ? Home.taskLine(one.session, Logic.lastStep(one.session)) : ""
                            readonly property bool hasTasks: one.session !== null && one.session.tasks !== undefined
                                && one.session.tasks !== null && Number(one.session.tasks.total || 0) > 0
                            width: list.room
                            height: column.implicitHeight
                            opacity: home.unreachable ? 0.55 : 1

                            Column {
                                id: column
                                width: parent.width

                                Item {
                                    id: face
                                    width: parent.width
                                    height: Math.max(Math.round(Kirigami.Units.gridUnit * 3.1), home.avatar + home.s2 * 2)

                                    Rectangle {
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.top: parent.top
                                        height: 1
                                        color: home.line
                                    }
                                    Rectangle {
                                        anchors.fill: parent
                                        anchors.topMargin: 1
                                        color: faceHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                                        Behavior on color { ColorAnimation { duration: 120 } }
                                    }

                                    // The session's character, the one cue that is Coucou's own.
                                    Rectangle {
                                        id: portrait
                                        anchors.left: parent.left
                                        anchors.leftMargin: home.s1
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: home.avatar
                                        height: home.avatar
                                        radius: 6
                                        color: Kirigami.Theme.alternateBackgroundColor
                                        border.width: 1
                                        border.color: home.line
                                        clip: true

                                        SessionSprite {
                                            id: sprite
                                            anchors.fill: parent
                                            anchors.margins: 3
                                            session: one.session
                                            units: home.units
                                            unitDir: one.session ? home.unitDirOf(one.session) : ""
                                            level: home.animationLevel
                                            playing: home.playing
                                        }
                                        // No art to show (Mission Control is away): the harness's initial.
                                        Text {
                                            visible: !sprite.ready
                                            anchors.centerIn: parent
                                            text: one.harness.charAt(0).toUpperCase()
                                            color: Kirigami.Theme.textColor
                                            opacity: 0.6
                                            font.family: Kirigami.Theme.defaultFont.family
                                            font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                            font.weight: Font.DemiBold
                                        }
                                    }

                                    ColumnLayout {
                                        anchors.left: portrait.right
                                        anchors.leftMargin: home.s3
                                        anchors.right: status.left
                                        anchors.rightMargin: home.s2
                                        anchors.verticalCenter: parent.verticalCenter
                                        spacing: 2

                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: home.s2
                                            Text {
                                                Layout.fillWidth: true
                                                Layout.maximumWidth: implicitWidth + 1
                                                text: one.title !== "" ? one.title : one.harness
                                                textFormat: Text.PlainText
                                                color: Kirigami.Theme.textColor
                                                font.family: Kirigami.Theme.defaultFont.family
                                                font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                                font.weight: Font.DemiBold
                                                elide: Text.ElideRight
                                            }
                                            Text {
                                                visible: one.title !== "" && one.harness !== ""
                                                text: one.harness
                                                textFormat: Text.PlainText
                                                color: Kirigami.Theme.textColor
                                                opacity: 0.6
                                                font: Kirigami.Theme.smallFont
                                            }
                                            Item { Layout.fillWidth: true }
                                        }
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: home.s2
                                            visible: one.task !== "" || one.hasTasks
                                            Text {
                                                visible: one.hasTasks
                                                text: one.hasTasks ? i18n("%1 of %2 tasks",
                                                    Number(one.session.tasks.done || 0), Number(one.session.tasks.total || 0)) : ""
                                                color: Kirigami.Theme.textColor
                                                opacity: 0.6
                                                font: Kirigami.Theme.smallFont
                                            }
                                            Text {
                                                Layout.fillWidth: true
                                                text: one.task
                                                textFormat: Text.PlainText
                                                color: Kirigami.Theme.textColor
                                                opacity: 0.6
                                                font.family: one.token === "working" ? "monospace" : Kirigami.Theme.smallFont.family
                                                font.pixelSize: home.monoSize
                                                elide: Text.ElideRight
                                                maximumLineCount: 1
                                            }
                                        }
                                    }

                                    // One word, in a column of its own, and when it last moved.
                                    Column {
                                        id: status
                                        anchors.right: parent.right
                                        anchors.rightMargin: home.s1
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: home.statusWidth
                                        spacing: 2
                                        Text {
                                            width: parent.width
                                            text: home.statusText(one.token)
                                            color: home.statusColor(one.token)
                                            font.family: Kirigami.Theme.defaultFont.family
                                            font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                            font.weight: one.token === "needs" || one.token === "error" ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                        }
                                        Text {
                                            width: parent.width
                                            text: one.session && one.session.lastActivity
                                                  ? Logic.agoText(one.session.lastActivity, home.nowMs) : ""
                                            color: Kirigami.Theme.textColor
                                            opacity: 0.6
                                            font.family: "monospace"
                                            font.pixelSize: home.monoSize
                                            elide: Text.ElideRight
                                        }
                                    }

                                    HoverHandler { id: faceHover; cursorShape: Qt.PointingHandCursor }
                                    TapHandler { onTapped: home.openSession(one.sid) }
                                    Accessible.role: Accessible.Button
                                    Accessible.name: i18n("%1, %2", one.title !== "" ? one.title : one.harness,
                                                          home.statusText(one.token))
                                }

                                // What it asks, in place, under its own row.
                                Repeater {
                                    model: one.asks
                                    Item {
                                        id: slot
                                        required property var modelData
                                        required property int index
                                        width: column.width
                                        height: card.implicitHeight + home.s3

                                        RequestCard {
                                            id: card
                                            x: home.indent + home.s1
                                            width: slot.width - x - home.s1
                                            embedded: true
                                            request: slot.modelData
                                            session: one.session
                                            queueIndex: slot.index
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                PlasmaComponents.Label {
                    x: home.s1
                    y: home.s4
                    width: list.room - home.s2
                    visible: home.daemon !== null && home.daemon.registered && ids.count === 0
                             && home.strays.length === 0
                    text: home.unreachable
                          ? i18n("This machine cannot be reached. Last seen %1.",
                                 Logic.agoText(home.current.machine.lastSeen, home.nowMs))
                          : i18n("No sessions here.")
                    wrapMode: Text.Wrap
                    opacity: 0.6
                }
        }

        // ── Under the list: plan usage when it did not fit above, and storage ──
        ColumnLayout {
            id: footer
            Layout.fillWidth: true
            spacing: 0
            visible: usageBelow.visible || storageRow.visible

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: home.line
            }
            UsageGauge {
                id: usageBelow
                Layout.fillWidth: true
                Layout.topMargin: home.s2
                Layout.bottomMargin: storageRow.visible ? 0 : home.s1
                visible: usageBelow.rows.length > 0 && !usageInline.fits
                plans: home.daemon !== null ? home.daemon.usagePlans : []
            }
            // Storage: each provider and how it is doing. It wraps, so a narrow
            // dashboard is never pushed wider by it.
            Item {
                id: storageRow
                Layout.fillWidth: true
                Layout.topMargin: home.s1
                implicitHeight: Math.max(providers.implicitHeight, refresh.implicitHeight)
                visible: home.daemon !== null && home.daemon.storageAvailable

                Flow {
                    id: providers
                    anchors.left: parent.left
                    anchors.right: refresh.left
                    anchors.rightMargin: home.s2
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: home.s4

                    Repeater {
                        model: home.daemon !== null ? home.daemon.storageProviders : []
                        Row {
                            id: provider
                            required property var modelData
                            spacing: home.s1
                            StateDot {
                                token: Drop.providerToken(String(provider.modelData.state || ""))
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            PlasmaComponents.Label {
                                text: String(provider.modelData.label || provider.modelData.id || "")
                                font: Kirigami.Theme.smallFont
                            }
                            PlasmaComponents.Label {
                                text: Drop.providerNote(provider.modelData)
                                font: Kirigami.Theme.smallFont
                                opacity: 0.6
                            }
                        }
                    }
                }
                PlasmaComponents.ToolButton {
                    id: refresh
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    icon.name: "view-refresh"
                    text: i18n("Refresh storage")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: home.daemon.loadStorage()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
            }
        }
    }
}
