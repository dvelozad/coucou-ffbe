// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// One session. On top, who it is and whether it needs you: its character, its
// name, one status word and when it last moved, then what the harness says it
// is doing now and what its status lines report (model, context, mode). Under
// that its task list, and the conversation as the harness's own terminal shows
// it: what was asked, what the agent said, each tool call on one line with the
// head of its result. No thinking, no machinery. At the bottom, a reply.
// Anything more belongs in the terminal: "Continue in terminal".
//
// When the conversation cannot be read here (another machine, another
// harness), the tail of the screen is shown instead.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/anim.js" as Anim
import "../code/talk.js" as Talk
import "../code/markdown.js" as Md
import "../code/logic.js" as Logic
import "../code/home.js" as Home

Item {
    id: detail

    property var daemon: null
    property var units: null
    property string animationLevel: "full"
    property bool playing: true
    property string sessionId: ""
    // Colours, fonts and sizes of the conversation (Look.qml), and how many
    // lines of a tool's result show.
    property var look: null
    property int toolLines: 3
    // A conversation takes all the room there is.
    readonly property real wantedHeight: Kirigami.Units.gridUnit * 60
    readonly property var session: (daemon !== null && sessionId !== "" && daemon.byId[sessionId] !== undefined)
                                    ? daemon.byId[sessionId] : null
    readonly property bool mine: daemon !== null && daemon.transcriptSession === sessionId
    readonly property bool talking: mine && daemon.transcriptSource !== "none" && daemon.transcriptSource !== ""
    readonly property var status: mine && daemon.transcriptStatus ? daemon.transcriptStatus : ({})
    readonly property var activity: mine ? daemon.transcriptActivity : null
    readonly property var tasks: mine ? daemon.transcriptTasks : null
    readonly property var agents: mine ? daemon.transcriptAgents : []
    // The task list starts open; the reader may fold it.
    property bool tasksOpen: true
    // The whole change set instead of the conversation.
    property bool changesOpen: false
    // How full the context is: the harness's own number, else its status line's.
    readonly property real contextPct: {
        if (session !== null && session.usage && session.usage.contextPct !== undefined && session.usage.contextPct !== null)
            return Number(session.usage.contextPct);
        return status.contextPct !== undefined ? Number(status.contextPct) : -1;
    }
    readonly property var items: talking ? daemon.transcriptItems : []
    readonly property bool blocked: session !== null && session.state === "blocked"

    signal back()
    signal sounded(string kind)

    property string seenFor: ""
    property string actionError: ""

    // The spacing scale: 4, 8, 12, 16 (as on Home).
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)
    readonly property real avatar: Math.round(Kirigami.Units.gridUnit * 2.2)
    readonly property real statusWidth: Math.round(Kirigami.Units.gridUnit * 5.25)

    readonly property string title: session !== null ? String(session.title || "") : ""
    readonly property string harness: session !== null
        ? String(session.harnessLabel || session.harness || "") : ""
    // The one status word, as on Home. This page marks a finish as seen the
    // moment it opens, so here a finished session stays "Done" while it is read.
    readonly property string token: {
        if (detail.session === null)
            return "gone";
        if (String(detail.session.state || "") === "done")
            return "done";
        return Home.statusToken(detail.session);
    }
    // What the harness says it is doing, in its own words: "Whirlpooling… (3m 4s)".
    readonly property bool working: (detail.activity !== null && detail.activity.kind === "working")
                                    || (detail.session !== null && detail.session.state === "working")
    readonly property string liveWords: detail.activity !== null ? String(detail.activity.text || "") : ""
    // The harness's own turning mark, one frame every tick while it works.
    readonly property var marks: ["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶", "✳", "✢"]
    property int tick: 0

    // The clock behind "3 min ago"; it moves while the page is on show.
    property real nowMs: Date.now()
    Timer {
        interval: 30000
        repeat: true
        running: detail.visible
        onTriggered: detail.nowMs = Date.now()
    }
    Timer {
        interval: 130
        repeat: true
        running: detail.working && detail.liveWords !== "" && detail.visible
                 && detail.playing && detail.animationLevel !== "off"
        onTriggered: detail.tick = (detail.tick + 1) % detail.marks.length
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

    /** "context" -> "Context": the status lines' labels, in sentence case. */
    function sentence(text) {
        const t = String(text || "");
        return t.charAt(0).toUpperCase() + t.slice(1);
    }

    function toneColor(tone) {
        return tone === "bad" ? Kirigami.Theme.negativeTextColor
             : tone === "warn" ? Kirigami.Theme.neutralTextColor
             : Kirigami.Theme.textColor;
    }

    function refresh() {
        if (daemon === null || sessionId === "")
            return;
        detail.actionError = "";
        daemon.loadTranscript(sessionId);
        if (!detail.talking)
            daemon.readScreen(sessionId);
    }

    function sendReply() {
        if (daemon === null || sessionId === "")
            return;
        if (daemon.reply(sessionId, replyField.text)) {
            replyField.text = "";
            detail.sounded("send");
        }
    }

    onSessionIdChanged: {
        detail.seenFor = "";
        detail.actionError = "";
        detail.changesOpen = false;
        talk.follow = true;
        if (sessionId !== "")
            refresh();
    }
    Component.onCompleted: if (sessionId !== "") refresh()

    // Mark a finished session as seen when it is opened (it clears the badge).
    onSessionChanged: {
        if (detail.session === null)
            return;
        if (detail.session.state === "done" && detail.session.seen === false
                && detail.seenFor !== detail.session.id) {
            detail.seenFor = detail.session.id;
            if (daemon !== null)
                daemon.markSeen(detail.session.id);
        }
    }

    // Read again while this page is up: often while it works, seldom at rest.
    Timer {
        interval: detail.session !== null && (detail.session.state === "working" || detail.blocked) ? 1500 : 8000
        repeat: true
        running: detail.visible && detail.sessionId !== "" && detail.daemon !== null
                 && detail.daemon.registered
        onTriggered: detail.refresh()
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

    // A task's mark: an empty square to do, a full one in hand, a tick when done.
    component TaskMark: Item {
        id: taskMark
        property string status: "pending"
        width: 10
        height: 10
        Rectangle {
            visible: taskMark.status !== "done"
            anchors.fill: parent
            anchors.margins: 1
            radius: 2
            color: taskMark.status === "active" ? Kirigami.Theme.textColor : "transparent"
            border.width: 1
            border.color: taskMark.status === "active" ? Kirigami.Theme.textColor
                                                       : Qt.alpha(Kirigami.Theme.textColor, 0.6)
        }
        Shape {
            visible: taskMark.status === "done"
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: Qt.alpha(Kirigami.Theme.textColor, 0.6)
                strokeWidth: 1.6
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                fillColor: "transparent"
                PathMove { x: 1.5; y: 5.5 }
                PathLine { x: 4; y: 8 }
                PathLine { x: 8.5; y: 2 }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: detail.s2

        // ── Who it is, and whether it needs you ─────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: detail.s2

            PlasmaComponents.ToolButton {
                icon.name: "go-previous"
                text: i18n("Back")
                display: PlasmaComponents.AbstractButton.IconOnly
                onClicked: detail.back()
                PlasmaComponents.ToolTip.text: text
                PlasmaComponents.ToolTip.visible: hovered
                PlasmaComponents.ToolTip.delay: 500
            }

            // The session's character, the one cue that is Coucou's own.
            Rectangle {
                Layout.preferredWidth: detail.avatar
                Layout.preferredHeight: detail.avatar
                Layout.rightMargin: detail.s1
                radius: 6
                color: Kirigami.Theme.alternateBackgroundColor
                border.width: 1
                border.color: detail.line
                clip: true

                SessionSprite {
                    id: sprite
                    anchors.fill: parent
                    anchors.margins: 3
                    session: detail.session
                    units: detail.units
                    unitDir: detail.session !== null && detail.daemon !== null
                             ? detail.daemon.unitFor(detail.session, Anim.localUnit(detail.session.id)) : ""
                    level: detail.animationLevel
                    playing: detail.playing && detail.visible
                }
                // No art to show (Mission Control is away): the harness's initial.
                Text {
                    visible: !sprite.ready
                    anchors.centerIn: parent
                    text: detail.harness.charAt(0).toUpperCase()
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                    font.weight: Font.DemiBold
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: detail.s2
                    Text {
                        Layout.fillWidth: true
                        Layout.maximumWidth: implicitWidth + 1
                        Layout.minimumWidth: Math.min(implicitWidth + 1, Kirigami.Units.gridUnit * 4)
                        text: detail.title !== "" ? detail.title
                            : detail.harness !== "" ? detail.harness : i18n("Session")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pointSize: Kirigami.Theme.defaultFont.pointSize
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Text {
                        Layout.fillWidth: true
                        Layout.maximumWidth: implicitWidth + 1
                        // A harness's name is short: it gives way only after the title has.
                        Layout.minimumWidth: Math.min(implicitWidth + 1, Math.round(Kirigami.Units.gridUnit * 4.5))
                        visible: detail.title !== "" && detail.harness !== ""
                        text: detail.harness
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font: Kirigami.Theme.smallFont
                        elide: Text.ElideRight
                    }
                    Item { Layout.fillWidth: true }
                }
                // Its last step while it is at work, else the folder it lives in.
                Text {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: detail.session !== null ? Home.taskLine(detail.session, Logic.lastStep(detail.session)) : ""
                    textFormat: Text.PlainText
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font.family: detail.token === "working" ? "monospace" : Kirigami.Theme.smallFont.family
                    font.pixelSize: detail.monoSize
                    elide: Text.ElideRight
                    maximumLineCount: 1
                }
            }

            // One word, in a column of its own, and when it last moved.
            Column {
                Layout.preferredWidth: detail.statusWidth
                Layout.rightMargin: detail.s1
                spacing: 2
                Text {
                    width: parent.width
                    text: detail.statusText(detail.token)
                    color: detail.statusColor(detail.token)
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                    font.weight: detail.token === "needs" || detail.token === "error" ? Font.DemiBold : Font.Normal
                    elide: Text.ElideRight
                }
                Text {
                    width: parent.width
                    text: detail.session !== null && detail.session.lastActivity
                          ? Logic.agoText(detail.session.lastActivity, detail.nowMs) : ""
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font.family: "monospace"
                    font.pixelSize: detail.monoSize
                    elide: Text.ElideRight
                }
            }
        }

        // What it is doing right now, as its terminal says it: the turning
        // mark, the verb, how long and how many tokens.
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: detail.s1
            Layout.rightMargin: detail.s1
            visible: detail.liveWords !== ""
            spacing: detail.s1
            Text {
                Layout.preferredWidth: Math.round(detail.monoSize * 1.2)
                horizontalAlignment: Text.AlignHCenter
                text: detail.working ? detail.marks[detail.tick] : "✻"
                color: Kirigami.Theme.textColor
                opacity: 0.65
                font.family: "monospace"
                font.pixelSize: detail.monoSize
            }
            Text {
                Layout.fillWidth: true
                text: detail.liveWords
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                opacity: 0.65
                font.family: "monospace"
                font.pixelSize: detail.monoSize
                elide: Text.ElideRight
                maximumLineCount: 1
            }
        }

        // What its status lines say, the same way for every harness: a name
        // and its value, and for the context how much of it is used.
        Flow {
            id: facts
            Layout.fillWidth: true
            Layout.leftMargin: detail.s1
            Layout.rightMargin: detail.s1
            visible: factList.count > 0
            spacing: detail.s1
            Repeater {
                id: factList
                model: Talk.chips(detail.status, detail.contextPct)
                Row {
                    id: fact
                    required property var modelData
                    readonly property bool context: String(fact.modelData.label) === "context"
                    spacing: detail.s1
                    rightPadding: detail.s3
                    Text {
                        id: factName
                        text: detail.sentence(fact.modelData.label)
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: 0.65
                        font: Kirigami.Theme.smallFont
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Rectangle {
                        id: factTrack
                        visible: fact.context
                        width: Math.round(Kirigami.Units.gridUnit * 2.75)
                        height: 4
                        radius: 2
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
                        anchors.verticalCenter: parent.verticalCenter
                        Rectangle {
                            width: Math.round(parent.width * Math.max(0, Math.min(1, detail.contextPct / 100)))
                            height: parent.height
                            radius: parent.radius
                            color: fact.modelData.tone === "plain" ? Qt.alpha(Kirigami.Theme.textColor, 0.7)
                                                                   : detail.toneColor(fact.modelData.tone)
                        }
                    }
                    Text {
                        width: Math.min(implicitWidth,
                                        Math.max(Kirigami.Units.gridUnit * 3,
                                                 facts.width - factName.width - detail.s1 - detail.s3
                                                 - (fact.context ? factTrack.width + detail.s1 : 0)))
                        text: fact.context ? i18n("%1 used", String(fact.modelData.value))
                                           : String(fact.modelData.value)
                        textFormat: Text.PlainText
                        color: detail.toneColor(fact.modelData.tone)
                        font.family: fact.modelData.mono ? "monospace" : Kirigami.Theme.smallFont.family
                        font.pixelSize: detail.monoSize
                        elide: Text.ElideRight
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: detail.line
        }

        // ── The task list the agent keeps, as a part of the page ────────────
        ColumnLayout {
            id: quest
            Layout.fillWidth: true
            visible: detail.tasks !== null && Number(detail.tasks.total || 0) > 0
            readonly property var shown: Talk.taskRows(detail.tasks, 2)
            spacing: detail.s1

            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.6)

                Rectangle {
                    anchors.fill: parent
                    radius: 6
                    color: questHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                    Behavior on color { ColorAnimation { duration: 120 } }
                }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: detail.s1
                    anchors.rightMargin: detail.s1
                    spacing: detail.s2

                    Chevron {
                        down: detail.tasksOpen
                        opacity: 0.7
                    }
                    Text {
                        text: i18n("Tasks")
                        color: Kirigami.Theme.textColor
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pointSize: Kirigami.Theme.defaultFont.pointSize
                        font.weight: Font.DemiBold
                    }
                    // How far along.
                    Rectangle {
                        Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 4)
                        implicitHeight: 4
                        radius: 2
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
                        Rectangle {
                            width: Math.round(parent.width * Talk.taskProgress(detail.tasks))
                            height: parent.height
                            radius: parent.radius
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.7)
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: detail.tasks ? i18n("%1 of %2 done", Number(detail.tasks.done || 0),
                                                  Number(detail.tasks.total || 0)) : ""
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font: Kirigami.Theme.smallFont
                        elide: Text.ElideRight
                    }
                }
                HoverHandler { id: questHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: detail.tasksOpen = !detail.tasksOpen }
                Accessible.role: Accessible.Button
                Accessible.name: i18n("Tasks")
                Accessible.checkable: true
                Accessible.checked: detail.tasksOpen
            }
            Repeater {
                model: detail.tasksOpen ? quest.shown.rows : []
                RowLayout {
                    id: taskRow
                    required property var modelData
                    readonly property string status: String(taskRow.modelData.status || "pending")
                    Layout.fillWidth: true
                    Layout.leftMargin: detail.s1
                    Layout.rightMargin: detail.s1
                    spacing: detail.s2
                    TaskMark {
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: Math.max(0, Math.round((taskText.font.pixelSize * 1.35 - height) / 2))
                        status: taskRow.status
                    }
                    Text {
                        id: taskText
                        Layout.fillWidth: true
                        text: String(taskRow.modelData.text || "")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: taskRow.status === "active" ? 1 : 0.65
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pointSize: Kirigami.Theme.defaultFont.pointSize
                        font.weight: taskRow.status === "active" ? Font.DemiBold : Font.Normal
                        font.strikeout: taskRow.status === "done"
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }
                }
            }
            Text {
                Layout.leftMargin: detail.s1 + 10 + detail.s2
                visible: detail.tasksOpen && quest.shown.hidden > 0
                text: i18np("%1 more done", "%1 more done", quest.shown.hidden)
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font: Kirigami.Theme.smallFont
            }
        }

        // ── The sub-agents it started ───────────────────────────────────────
        Flow {
            id: crew
            Layout.fillWidth: true
            Layout.leftMargin: detail.s1
            Layout.rightMargin: detail.s1
            visible: detail.agents.length > 0
            spacing: detail.s1
            Text {
                rightPadding: detail.s3
                text: i18n("Sub-agents")
                color: Kirigami.Theme.textColor
                opacity: 0.65
                font: Kirigami.Theme.smallFont
            }
            Repeater {
                model: detail.agents.slice(-8)
                Row {
                    id: member
                    required property var modelData
                    readonly property string state_: String(member.modelData.state || "running")
                    spacing: detail.s1
                    rightPadding: detail.s3
                    Text {
                        width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 13,
                                        Math.max(Kirigami.Units.gridUnit * 3,
                                                 crew.width - memberState.width - detail.s1 - detail.s3))
                        text: String(member.modelData.name || member.modelData.type || i18n("Sub-agent"))
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: member.state_ === "done" ? 0.65 : 1
                        font: Kirigami.Theme.smallFont
                        elide: Text.ElideRight
                    }
                    Text {
                        id: memberState
                        text: member.state_ === "running" ? i18n("running")
                            : member.state_ === "error" ? i18n("error") : i18n("done")
                        color: member.state_ === "error" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                        opacity: member.state_ === "error" ? 1 : 0.65
                        font: Kirigami.Theme.smallFont
                    }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: detail.line
            visible: quest.visible || crew.visible
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: detail.actionError !== ""
            text: detail.actionError
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
        }

        // ── What changed, and the way out to the terminal ───────────────────
        RowLayout {
            Layout.fillWidth: true
            visible: detail.session !== null
            spacing: detail.s2

            // The whole change set, in place of the conversation.
            PlasmaComponents.ToolButton {
                text: i18n("Changes")
                icon.name: "vcs-diff"
                checkable: true
                checked: detail.changesOpen
                onToggled: detail.changesOpen = checked
            }
            Text {
                Layout.fillWidth: true
                text: detail.session ? Talk.diffLine(detail.session.diffs) : ""
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font.family: "monospace"
                font.pixelSize: detail.monoSize
                elide: Text.ElideRight
                maximumLineCount: 1
            }
            // More than a widget should hold: go on where the session lives.
            PlasmaComponents.ToolButton {
                visible: detail.session !== null && detail.session.pane !== undefined && detail.session.pane !== null
                text: i18n("Continue in terminal")
                icon.name: "utilities-terminal-symbolic"
                onClicked: if (detail.daemon && detail.sessionId !== "") detail.daemon.focusSession(detail.sessionId)
            }
        }

        // ── The conversation ────────────────────────────────────────────────
        ListView {
            id: talk
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: detail.talking && !detail.changesOpen
            clip: true
            spacing: 0
            model: detail.items
            boundsBehavior: Flickable.StopAtBounds
            Controls.ScrollBar.vertical: PlasmaComponents.ScrollBar {}

            // Stay at the newest line unless the reader went up to look.
            property bool follow: true
            onMovementEnded: follow = atYEnd
            onCountChanged: if (follow) Qt.callLater(talk.positionViewAtEnd)
            onModelChanged: if (follow) Qt.callLater(talk.positionViewAtEnd)
            onHeightChanged: if (follow) Qt.callLater(talk.positionViewAtEnd)

            readonly property real gutter: Math.round(Kirigami.Units.gridUnit * 1.1)
            readonly property var look: detail.look
            readonly property int mono: talk.look.monoSize
            readonly property int body: talk.look.size

            // A scheme of its own gets its own ground, as a terminal has.
            Rectangle {
                parent: talk
                anchors.fill: parent
                z: -1
                visible: talk.look.framed
                radius: 6
                color: Qt.alpha(talk.look.bg, talk.look.groundAlpha)
            }
            leftMargin: talk.look.framed ? Kirigami.Units.smallSpacing : 0
            topMargin: talk.look.framed ? Kirigami.Units.smallSpacing : 0
            bottomMargin: talk.look.framed ? Kirigami.Units.smallSpacing : 0

            delegate: Item {
                id: line
                required property var modelData
                required property int index
                readonly property string kind: String(line.modelData.kind || "")
                readonly property real gap: Math.round(talk.body * (Talk.opens(detail.items, line.index) ? 1.15 : 0.45))
                width: talk.width - Kirigami.Units.largeSpacing
                height: content.implicitHeight + line.gap
                // The agent's words as rich text; drawn again when a formula arrives.
                readonly property string rich: {
                    if (line.kind !== "assistant")
                        return "";
                    detail.daemon.mathRev;
                    const look = Object.assign({}, talk.look, { maxWidth: line.width - talk.gutter - Kirigami.Units.largeSpacing });
                    return Md.render(String(line.modelData.text || ""), look,
                                     // Formulas a little larger than the words: Computer Modern is small beside a sans.
                                     (tex, display) => detail.daemon.mathFor(tex, display, talk.look.text, talk.look.size * 12));
                }

                // What the user asked: a band, with the prompt's mark.
                Rectangle {
                    visible: line.kind === "user"
                    x: 0; y: line.gap - 3
                    width: parent.width
                    height: content.implicitHeight + 6
                    radius: 4
                    color: Qt.alpha(talk.look.text, 0.08)
                }

                // The mark in the gutter.
                Text {
                    x: Math.round(talk.gutter * 0.28)
                    y: line.gap + 1
                    visible: line.kind !== "note" && line.kind !== "question" && line.kind !== "plan"
                    text: line.kind === "user" ? "❯" : "●"
                    font.pixelSize: line.kind === "user" ? talk.body : Math.round(talk.body * 0.72)
                    font.bold: true
                    color: {
                        if (line.kind === "user") return talk.look.user;
                        if (line.kind === "assistant") return talk.look.text;
                        const d = Talk.dot(line.modelData);
                        return d === "error" ? talk.look.bad : d === "running" ? talk.look.warn : talk.look.ok;
                    }
                }

                ColumnLayout {
                    id: content
                    x: line.kind === "note" ? 0 : talk.gutter
                    y: line.gap
                    width: parent.width - x - Kirigami.Units.smallSpacing
                    spacing: 2

                    // Said: the user's words plain, the agent's as Markdown.
                    TextEdit {
                        Layout.fillWidth: true
                        visible: line.kind === "user" || line.kind === "assistant"
                        // A finished answer is expensive to shape and does not
                        // change; keep it as one cached texture while the rest
                        // of the page is redrawn around it.
                        layer.enabled: line.kind === "assistant" && detail.session !== null
                                       && detail.session.state !== "working"
                        layer.smooth: true
                        text: !visible ? "" : line.kind === "assistant" ? line.rich : String(line.modelData.text || "")
                        textFormat: line.kind === "assistant" ? TextEdit.RichText : TextEdit.PlainText
                        readOnly: true
                        selectByMouse: true
                        activeFocusOnPress: false
                        wrapMode: TextEdit.Wrap
                        color: talk.look.text
                        font.family: talk.look.font
                        font.pixelSize: talk.body
                        font.weight: line.kind === "user" ? Font.DemiBold : Font.Normal
                        selectionColor: Kirigami.Theme.highlightColor
                        selectedTextColor: Kirigami.Theme.highlightedTextColor
                        onLinkActivated: function (link) { Qt.openUrlExternally(link) }
                    }

                    // A tool call: Name(what it is about), on one line.
                    Text {
                        Layout.fillWidth: true
                        visible: line.kind === "tool"
                        textFormat: Text.StyledText
                        text: !visible ? ""
                              : String(line.modelData.tool || "") === ""
                                ? "<font color=\"" + talk.look.dim + "\">"
                                  + Talk.escape(String(line.modelData.text || "")) + "</font>"
                                : "<b>" + Talk.escape(String(line.modelData.tool)) + "</b>"
                                  + "<font color=\"" + talk.look.dim + "\">("
                                  + Talk.escape(String(line.modelData.text || "")) + ")</font>"
                        color: talk.look.text
                        font.family: talk.look.mono
                        font.pixelSize: talk.mono
                        elide: Text.ElideRight
                        maximumLineCount: 1
                    }
                    // The head of its result, hanging under it.
                    Repeater {
                        model: line.kind === "tool" || line.kind === "user"
                               ? (line.modelData.detail || []).slice(0, Math.max(0, detail.toolLines)) : []
                        Text {
                            required property var modelData
                            required property int index
                            readonly property string role: Talk.lineRole(modelData)
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            text: (index === 0 ? "⎿  " : "    ") + String(modelData)
                            color: role === "added" || role === "good" ? talk.look.ok
                                 : role === "removed" || role === "bad" || Talk.dot(line.modelData) === "error" ? talk.look.bad
                                 : talk.look.dim
                            opacity: 0.95
                            font.family: talk.look.mono
                            font.pixelSize: talk.mono
                            elide: Text.ElideRight
                            maximumLineCount: 1
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: (line.kind === "tool" || line.kind === "user") && detail.toolLines > 0
                                 && Talk.moreText(line.modelData) !== ""
                        text: visible ? "    " + Talk.moreText(line.modelData) : ""
                        color: talk.look.dim
                        font.family: talk.look.mono
                        font.pixelSize: talk.mono
                    }

                    // An edit, as its diff.
                    Rectangle {
                        id: diffBox
                        readonly property var diff: line.kind === "tool" && line.modelData.diff ? line.modelData.diff : null
                        Layout.fillWidth: true
                        visible: diffBox.diff !== null && detail.toolLines > 0
                        implicitHeight: diffColumn.implicitHeight + 8
                        radius: 4
                        color: talk.look.codeBg
                        Column {
                            id: diffColumn
                            x: 8; y: 4
                            width: parent.width - 16
                            Text {
                                text: Talk.diffNote(diffBox.diff)
                                color: talk.look.dim
                                font.family: talk.look.mono
                                font.pixelSize: talk.mono
                            }
                            Repeater {
                                model: diffBox.diff ? (diffBox.diff.lines || []) : []
                                Text {
                                    required property var modelData
                                    width: diffColumn.width
                                    textFormat: Text.PlainText
                                    text: String(modelData.sign) + " " + String(modelData.text)
                                    color: modelData.sign === "+" ? talk.look.ok : talk.look.bad
                                    font.family: talk.look.mono
                                    font.pixelSize: talk.mono
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                            }
                            Text {
                                visible: diffBox.diff !== null && Number(diffBox.diff.more || 0) > 0
                                text: diffBox.diff ? "… +" + Number(diffBox.diff.more || 0) + " more changed lines" : ""
                                color: talk.look.dim
                                font.family: talk.look.mono
                                font.pixelSize: talk.mono
                            }
                        }
                    }

                    // A question it asked the user, with what was answered.
                    Surface {
                        Layout.fillWidth: true
                        visible: line.kind === "question"
                        color: talk.look.codeBg
                        border.color: Qt.alpha(talk.look.text, 0.2)
                        implicitHeight: askColumn.implicitHeight + detail.s2 * 2
                        ColumnLayout {
                            id: askColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: detail.s2
                            spacing: detail.s2
                            Repeater {
                                model: line.kind === "question" ? (line.modelData.questions || []) : []
                                ColumnLayout {
                                    id: ask
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: detail.s1
                                    Text {
                                        Layout.fillWidth: true
                                        text: String(ask.modelData.question || "")
                                        textFormat: Text.PlainText
                                        color: talk.look.text
                                        font.family: talk.look.font
                                        font.pixelSize: talk.body
                                        font.weight: Font.DemiBold
                                        wrapMode: Text.Wrap
                                    }
                                    Flow {
                                        id: askOptions
                                        Layout.fillWidth: true
                                        spacing: detail.s1
                                        Repeater {
                                            model: ask.modelData.options || []
                                            Rectangle {
                                                id: option
                                                required property var modelData
                                                // The option that was chosen is the one in full ink.
                                                readonly property bool chosen: String(line.modelData.answer || "").indexOf('"' + String(option.modelData) + '"') >= 0
                                                width: Math.min(optionText.implicitWidth + detail.s2 * 2, askOptions.width)
                                                height: optionText.implicitHeight + detail.s1 * 2
                                                radius: 4
                                                color: "transparent"
                                                border.width: 1
                                                border.color: option.chosen ? talk.look.text : Qt.alpha(talk.look.text, 0.2)
                                                Text {
                                                    id: optionText
                                                    anchors.centerIn: parent
                                                    width: Math.min(implicitWidth, askOptions.width - detail.s2 * 2)
                                                    text: String(option.modelData)
                                                    textFormat: Text.PlainText
                                                    color: option.chosen ? talk.look.text : talk.look.dim
                                                    font.family: talk.look.font
                                                    font.pixelSize: talk.mono
                                                    font.weight: option.chosen ? Font.DemiBold : Font.Normal
                                                    elide: Text.ElideRight
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: line.kind === "question"
                                text: line.kind !== "question" ? ""
                                      : String(line.modelData.answer || "") === "" ? i18n("Waiting for an answer")
                                      : String(line.modelData.answer)
                                textFormat: Text.PlainText
                                color: talk.look.dim
                                font.family: talk.look.font
                                font.pixelSize: talk.mono
                                wrapMode: Text.Wrap
                                maximumLineCount: 4
                                elide: Text.ElideRight
                            }
                        }
                    }

                    // A plan it proposed.
                    Surface {
                        Layout.fillWidth: true
                        visible: line.kind === "plan"
                        color: talk.look.codeBg
                        border.color: Qt.alpha(talk.look.text, 0.2)
                        implicitHeight: planColumn.implicitHeight + detail.s2 * 2
                        ColumnLayout {
                            id: planColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: detail.s2
                            spacing: detail.s1
                            Text {
                                text: i18n("Plan")
                                color: talk.look.text
                                font.family: talk.look.font
                                font.pixelSize: talk.body
                                font.weight: Font.DemiBold
                            }
                            Text {
                                Layout.fillWidth: true
                                textFormat: Text.RichText
                                wrapMode: Text.Wrap
                                text: line.kind === "plan" ? Md.render(String(line.modelData.text || ""), talk.look, null) : ""
                                color: talk.look.text
                                font.family: talk.look.font
                                font.pixelSize: talk.body
                                onLinkActivated: function (link) { Qt.openUrlExternally(link) }
                            }
                        }
                    }

                    // A note: a quiet rule across.
                    RowLayout {
                        Layout.fillWidth: true
                        visible: line.kind === "note"
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Qt.alpha(talk.look.text, 0.2) }
                        Text {
                            Layout.maximumWidth: content.width * 0.8
                            text: String(line.modelData.text || "")
                            color: talk.look.dim
                            font.family: talk.look.font
                            font.pixelSize: talk.mono
                            elide: Text.ElideRight
                        }
                        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Qt.alpha(talk.look.text, 0.2) }
                    }
                }
            }

            // A little room under the newest line.
            footer: Item {
                width: talk.width
                height: detail.s2
            }

            // A way down when the reader is up in the past.
            PlasmaComponents.Button {
                visible: !talk.follow && !talk.atYEnd
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.margins: detail.s2
                text: i18n("Newest")
                icon.name: "go-down"
                onClicked: { talk.follow = true; talk.positionViewAtEnd(); }
            }
        }

        // ── No conversation to read: the screen ─────────────────────────────
        Surface {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !detail.talking && !detail.changesOpen
            color: Kirigami.Theme.alternateBackgroundColor
            clip: true

            Flickable {
                id: screenFlick
                anchors.fill: parent
                anchors.margins: detail.s2
                contentHeight: screenText.contentHeight
                contentY: Math.max(0, contentHeight - height)
                clip: true
                TextEdit {
                    id: screenText
                    width: screenFlick.width
                    text: detail.daemon && detail.daemon.screenSession === detail.sessionId
                          ? detail.daemon.screenText.replace(/\s+$/, "")
                          : ""
                    readOnly: true
                    selectByMouse: true
                    activeFocusOnPress: false
                    wrapMode: TextEdit.WrapAnywhere
                    textFormat: TextEdit.PlainText
                    font.family: "monospace"
                    font.pixelSize: detail.monoSize
                    color: Kirigami.Theme.textColor
                    selectionColor: Kirigami.Theme.highlightColor
                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                }
            }
            PlasmaComponents.Label {
                anchors.centerIn: parent
                width: Math.min(implicitWidth, parent.width - detail.s4 * 2)
                horizontalAlignment: Text.AlignHCenter
                visible: screenText.text === ""
                text: detail.session === null ? i18n("This session is gone")
                      : detail.daemon !== null && detail.daemon.screenError !== ""
                        ? i18n("Screen unavailable: %1", detail.daemon.screenError) : i18n("Nothing on its screen yet")
                wrapMode: Text.Wrap
                opacity: 0.6
            }
        }

        // ── The whole change set ────────────────────────────────────────────
        DiffView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: detail.changesOpen
            daemon: detail.daemon
            sessionId: detail.sessionId
            look: detail.look
        }

        // ── The keys a prompt in the terminal understands, when it waits ────
        RowLayout {
            Layout.fillWidth: true
            visible: detail.blocked
            spacing: detail.s1

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: detail.s1
                text: i18n("Send a key")
                color: Kirigami.Theme.textColor
                opacity: 0.65
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
            Repeater {
                model: detail.blocked ? [
                    { key: "up", label: "↑" }, { key: "down", label: "↓" },
                    { key: "enter", label: "Enter" }, { key: "esc", label: "Esc" },
                    { key: "y", label: "y" }, { key: "n", label: "n" }
                ] : []
                PlasmaComponents.ToolButton {
                    required property var modelData
                    text: modelData.label
                    onClicked: if (detail.daemon && detail.sessionId !== "") detail.daemon.sendKey(detail.sessionId, modelData.key)
                }
            }
        }

        // ── A reply ─────────────────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: detail.s2

            PlasmaComponents.TextField {
                id: replyField
                Layout.fillWidth: true
                placeholderText: detail.blocked ? i18n("It is waiting for you: reply and press Enter")
                                                : i18n("Reply and press Enter")
                onAccepted: detail.sendReply()
            }
            PlasmaComponents.Button {
                text: i18n("Send")
                icon.name: "document-send"
                enabled: replyField.text.trim() !== ""
                onClicked: detail.sendReply()
            }
        }
    }
}
