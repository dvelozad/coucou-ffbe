// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// One session. On top, its battle, larger than on Home and still going: every
// step the agent takes is a strike, and the foe's bar is how much of the
// context is left. Under it, the conversation as the harness's own terminal
// shows it: what was asked, what the agent said, each tool call on one line
// with the head of its result. No thinking, no machinery. At the bottom, a
// reply. Anything more belongs in the terminal: "Continue in terminal".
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
    property real stripOpacity: 1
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

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        // ── The battle ──────────────────────────────────────────────────────
        Item {
            Layout.fillWidth: true
            implicitHeight: Kirigami.Units.gridUnit * 7.4

            BattleStrip {
                anchors.fill: parent
                instant: true
                interactive: false
                backdrop: detail.stripOpacity
                textInset: Kirigami.Units.gridUnit * 2
                session: detail.session
                units: detail.units
                unitDir: detail.session !== null && detail.daemon !== null
                         ? detail.daemon.unitFor(detail.session, Anim.localUnit(detail.session.id)) : ""
                level: detail.animationLevel
                playing: detail.playing && detail.visible
                foeHp: detail.contextPct >= 0 ? 1 - detail.contextPct / 100 : -1
            }
            // The way back, on the window's edge.
            FFWindow {
                x: Kirigami.Units.smallSpacing * 1.5
                anchors.verticalCenter: parent.verticalCenter
                width: Kirigami.Units.gridUnit * 1.7
                height: width
                lit: false
                hot: backHover.hovered
                Shape {
                    id: backMark
                    anchors.centerIn: parent
                    width: parent.width * 0.34
                    height: parent.height * 0.42
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        fillColor: "#ffffff"
                        strokeWidth: -1
                        PathMove { x: backMark.width; y: 0 }
                        PathLine { x: 0; y: backMark.height / 2 }
                        PathLine { x: backMark.width; y: backMark.height }
                        PathLine { x: backMark.width; y: 0 }
                    }
                }
                HoverHandler { id: backHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: detail.back() }
                Accessible.role: Accessible.Button
                Accessible.name: i18n("Back")
            }
            // The whole change set, and the way out to the editor.
            FFWindow {
                visible: detail.session !== null
                anchors.right: goWindow.left
                anchors.rightMargin: Kirigami.Units.smallSpacing
                anchors.top: parent.top
                anchors.topMargin: Kirigami.Units.smallSpacing * 1.5
                width: changesLabel.implicitWidth + Kirigami.Units.gridUnit * 1.2
                height: Kirigami.Units.gridUnit * 1.6
                lit: detail.changesOpen || changesHover.hovered
                Text {
                    id: changesLabel
                    anchors.centerIn: parent
                    text: i18n("Changes")
                    color: "#ffffff"
                    style: Text.Outline
                    styleColor: "#0a1030"
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                    font.weight: Font.DemiBold
                }
                HoverHandler { id: changesHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: detail.changesOpen = !detail.changesOpen }
                Accessible.role: Accessible.Button
                Accessible.name: changesLabel.text
                Accessible.checkable: true
                Accessible.checked: detail.changesOpen
            }
            // More than a widget should hold: go on where the session lives.
            FFWindow {
                id: goWindow
                visible: detail.session !== null && detail.session.pane !== undefined && detail.session.pane !== null
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.smallSpacing * 1.5
                width: goLabel.implicitWidth + Kirigami.Units.gridUnit * 1.2
                height: Kirigami.Units.gridUnit * 1.6
                lit: goHover.hovered
                Text {
                    id: goLabel
                    anchors.centerIn: parent
                    text: i18n("Continue in terminal")
                    color: "#ffffff"
                    style: Text.Outline
                    styleColor: "#0a1030"
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                    font.weight: Font.DemiBold
                }
                HoverHandler { id: goHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: if (detail.daemon && detail.sessionId !== "") detail.daemon.focusSession(detail.sessionId) }
                Accessible.role: Accessible.Button
                Accessible.name: goLabel.text
            }
        }

        // What its status lines say, the same way for every harness.
        Flow {
            Layout.fillWidth: true
            visible: chips.count > 0
            spacing: Kirigami.Units.smallSpacing
            Repeater {
                id: chips
                model: Talk.chips(detail.status, detail.contextPct)
                Rectangle {
                    id: chip
                    required property var modelData
                    width: chipRow.implicitWidth + Kirigami.Units.largeSpacing
                    height: Math.round(Kirigami.Units.gridUnit * 1.25)
                    radius: height / 2
                    color: Qt.alpha(chip.modelData.tone === "warn" ? "#f5c542"
                                    : chip.modelData.tone === "bad" ? Kirigami.Theme.negativeTextColor
                                    : Kirigami.Theme.textColor, chip.modelData.tone === "plain" ? 0.07 : 0.16)
                    Row {
                        id: chipRow
                        anchors.centerIn: parent
                        spacing: 4
                        Text {
                            text: String(chip.modelData.label)
                            color: Kirigami.Theme.textColor
                            opacity: 0.55
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                            font.capitalization: Font.AllUppercase
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            text: String(chip.modelData.value)
                            color: Kirigami.Theme.textColor
                            font.family: chip.modelData.mono ? "monospace" : Kirigami.Theme.defaultFont.family
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                            font.weight: Font.DemiBold
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }
            }
        }

        // ── The task list the agent keeps, as a part of the page ────────────
        Rectangle {
            id: quest
            Layout.fillWidth: true
            visible: detail.tasks !== null && Number(detail.tasks.total || 0) > 0
            readonly property var shown: Talk.taskRows(detail.tasks, 2)
            implicitHeight: questColumn.implicitHeight + Kirigami.Units.smallSpacing * 2.5
            radius: 6
            color: Qt.alpha(Kirigami.Theme.textColor, 0.05)
            border.width: 1
            border.color: Qt.alpha("#f5c542", 0.35)

            ColumnLayout {
                id: questColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.smallSpacing * 1.25
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.rightMargin: Kirigami.Units.largeSpacing
                spacing: 3

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing
                    Text {
                        text: i18n("Tasks")
                        color: "#f5c542"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                        font.weight: Font.Bold
                        font.capitalization: Font.AllUppercase
                        font.letterSpacing: 0.6
                    }
                    Text {
                        text: detail.tasks ? Number(detail.tasks.done || 0) + " / " + Number(detail.tasks.total || 0) : ""
                        color: Kirigami.Theme.textColor
                        font.family: "monospace"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                    }
                    // How far along, as the game's gauge.
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 7
                        radius: 3.5
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.12)
                        Rectangle {
                            height: parent.height
                            radius: 3.5
                            width: parent.width * Talk.taskProgress(detail.tasks)
                            gradient: Gradient {
                                orientation: Gradient.Horizontal
                                GradientStop { position: 0; color: "#f5c542" }
                                GradientStop { position: 1; color: "#7dffb0" }
                            }
                            Behavior on width { NumberAnimation { duration: 500; easing.type: Easing.OutCubic } }
                        }
                    }
                    Text {
                        text: detail.tasksOpen ? "▾" : "▸"
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                    }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: detail.tasksOpen = !detail.tasksOpen }
                }
                Repeater {
                    model: detail.tasksOpen ? quest.shown.rows : []
                    RowLayout {
                        id: taskRow
                        required property var modelData
                        readonly property string status: String(taskRow.modelData.status || "pending")
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing
                        Text {
                            Layout.alignment: Qt.AlignTop
                            text: taskRow.status === "done" ? "✔" : taskRow.status === "active" ? "◼" : "◻"
                            color: taskRow.status === "done" ? Kirigami.Theme.positiveTextColor
                                 : taskRow.status === "active" ? "#f5c542" : Kirigami.Theme.textColor
                            opacity: taskRow.status === "pending" ? 0.55 : 1
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                            SequentialAnimation on opacity {
                                running: taskRow.status === "active" && detail.playing && detail.animationLevel !== "off"
                                loops: Animation.Infinite
                                OpacityAnimator { to: 0.35; duration: 700 }
                                OpacityAnimator { to: 1; duration: 700 }
                            }
                        }
                        Text {
                            Layout.fillWidth: true
                            text: String(taskRow.modelData.text || "")
                            textFormat: Text.PlainText
                            color: Kirigami.Theme.textColor
                            opacity: taskRow.status === "done" ? 0.5 : taskRow.status === "active" ? 1 : 0.8
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                            font.weight: taskRow.status === "active" ? Font.DemiBold : Font.Normal
                            font.strikeout: taskRow.status === "done"
                            wrapMode: Text.Wrap
                            maximumLineCount: 2
                            elide: Text.ElideRight
                        }
                    }
                }
                Text {
                    visible: detail.tasksOpen && quest.shown.hidden > 0
                    text: i18np("+ %1 more done", "+ %1 more done", quest.shown.hidden)
                    color: Kirigami.Theme.textColor
                    opacity: 0.45
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                }
            }
        }

        // ── The sub-agents it started ───────────────────────────────────────
        Flow {
            Layout.fillWidth: true
            visible: detail.agents.length > 0
            spacing: Kirigami.Units.smallSpacing
            Repeater {
                model: detail.agents.slice(-8)
                Rectangle {
                    id: member
                    required property var modelData
                    readonly property string state_: String(member.modelData.state || "running")
                    width: Math.min(memberRow.implicitWidth + Kirigami.Units.largeSpacing, Kirigami.Units.gridUnit * 16)
                    height: Math.round(Kirigami.Units.gridUnit * 1.25)
                    radius: 4
                    color: Qt.alpha(member.state_ === "running" ? "#7dffb0" : Kirigami.Theme.textColor, member.state_ === "running" ? 0.13 : 0.06)
                    border.width: 1
                    border.color: Qt.alpha(member.state_ === "error" ? Kirigami.Theme.negativeTextColor
                                           : member.state_ === "running" ? "#7dffb0" : Kirigami.Theme.textColor, 0.35)
                    Row {
                        id: memberRow
                        anchors.verticalCenter: parent.verticalCenter
                        x: Kirigami.Units.smallSpacing * 1.5
                        spacing: 5
                        Text {
                            text: member.state_ === "running" ? "◆" : member.state_ === "error" ? "✕" : "✔"
                            color: member.state_ === "error" ? Kirigami.Theme.negativeTextColor
                                 : member.state_ === "running" ? "#7dffb0" : Kirigami.Theme.textColor
                            opacity: member.state_ === "done" ? 0.5 : 1
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 13)
                            text: String(member.modelData.name || member.modelData.type || i18n("Sub-agent"))
                            textFormat: Text.PlainText
                            color: Kirigami.Theme.textColor
                            opacity: member.state_ === "done" ? 0.6 : 0.95
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                            elide: Text.ElideRight
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }
            }
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: detail.actionError !== ""
            text: detail.actionError
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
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
                    radius: 5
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
                    SequentialAnimation on opacity {
                        running: line.kind === "tool" && Talk.dot(line.modelData) === "running"
                                 && detail.playing && detail.animationLevel !== "off"
                        loops: Animation.Infinite
                        OpacityAnimator { to: 0.25; duration: 500 }
                        OpacityAnimator { to: 1; duration: 500 }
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
                        // change; keep it as one cached texture while the dots,
                        // the battle and the rest of the page move around it.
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
                        color: talk.look.text
                        opacity: 0.4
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
                            x: 6; y: 4
                            width: parent.width - 12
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
                    FFWindow {
                        Layout.fillWidth: true
                        visible: line.kind === "question"
                        lit: true
                        implicitHeight: askColumn.implicitHeight + Kirigami.Units.largeSpacing * 1.5
                        ColumnLayout {
                            id: askColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.largeSpacing * 0.75
                            anchors.leftMargin: Kirigami.Units.largeSpacing
                            anchors.rightMargin: Kirigami.Units.largeSpacing
                            spacing: 4
                            Repeater {
                                model: line.kind === "question" ? (line.modelData.questions || []) : []
                                ColumnLayout {
                                    id: ask
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: 3
                                    Text {
                                        Layout.fillWidth: true
                                        text: String(ask.modelData.question || "")
                                        textFormat: Text.PlainText
                                        color: "#ffffff"
                                        font.pixelSize: talk.body
                                        font.weight: Font.DemiBold
                                        wrapMode: Text.Wrap
                                    }
                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: 5
                                        Repeater {
                                            model: ask.modelData.options || []
                                            Rectangle {
                                                required property var modelData
                                                // The option that was chosen is the lit one.
                                                readonly property bool chosen: String(line.modelData.answer || "").indexOf('"' + String(modelData) + '"') >= 0
                                                width: optionText.implicitWidth + 14
                                                height: optionText.implicitHeight + 6
                                                radius: 4
                                                color: chosen ? "#f5c542" : Qt.rgba(1, 1, 1, 0.12)
                                                Text {
                                                    id: optionText
                                                    anchors.centerIn: parent
                                                    text: String(modelData)
                                                    textFormat: Text.PlainText
                                                    color: parent.chosen ? "#2a1c00" : "#dfe7fb"
                                                    font.pixelSize: talk.mono
                                                    font.weight: parent.chosen ? Font.Bold : Font.Normal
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
                                color: "#c9d3e6"
                                font.pixelSize: talk.mono
                                wrapMode: Text.Wrap
                                maximumLineCount: 4
                                elide: Text.ElideRight
                            }
                        }
                    }

                    // A plan it proposed.
                    Rectangle {
                        Layout.fillWidth: true
                        visible: line.kind === "plan"
                        implicitHeight: planColumn.implicitHeight + Kirigami.Units.largeSpacing * 1.5
                        radius: 6
                        color: Qt.alpha(talk.look.user, 0.08)
                        border.width: 1
                        border.color: Qt.alpha(talk.look.user, 0.5)
                        ColumnLayout {
                            id: planColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.largeSpacing * 0.75
                            anchors.leftMargin: Kirigami.Units.largeSpacing
                            anchors.rightMargin: Kirigami.Units.largeSpacing
                            spacing: 4
                            Text {
                                text: i18n("Plan")
                                color: talk.look.user
                                font.pixelSize: talk.mono
                                font.weight: Font.Bold
                                font.capitalization: Font.AllUppercase
                                font.letterSpacing: 0.6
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
                            text: String(line.modelData.text || "")
                            color: talk.look.text
                            opacity: 0.55
                            font.pixelSize: talk.mono
                        }
                        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Qt.alpha(talk.look.text, 0.2) }
                    }
                }
            }

            // What it is doing right now, as its terminal says it: the turning
            // mark, the verb, how long and how many tokens.
            footer: Item {
                id: busy
                readonly property bool working: (detail.activity !== null && detail.activity.kind === "working")
                                                || (detail.session !== null && detail.session.state === "working")
                readonly property string words: detail.activity !== null && String(detail.activity.text || "") !== ""
                                                ? String(detail.activity.text) : (busy.working ? i18n("Working…") : "")
                readonly property var marks: ["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶", "✳", "✢"]
                property int tick: 0
                width: talk.width
                height: busy.words !== "" ? busyRow.implicitHeight + Math.round(talk.body * 1.6) : Kirigami.Units.smallSpacing

                Timer {
                    interval: 130
                    repeat: true
                    running: busy.working && busy.visible && detail.playing && detail.animationLevel !== "off"
                    onTriggered: busy.tick = (busy.tick + 1) % busy.marks.length
                }
                Row {
                    id: busyRow
                    visible: busy.words !== ""
                    x: Math.round(talk.gutter * 0.2)
                    y: Math.round(talk.body * 0.9)
                    spacing: Math.round(talk.body * 0.45)
                    Text {
                        width: talk.body
                        horizontalAlignment: Text.AlignHCenter
                        text: busy.working ? busy.marks[busy.tick] : "✻"
                        color: busy.working ? "#d97757" : talk.look.dim
                        font.pixelSize: Math.round(talk.body * 1.05)
                        font.bold: true
                    }
                    Text {
                        width: busy.width - talk.body * 2.4
                        text: busy.words
                        textFormat: Text.PlainText
                        color: busy.working ? "#d97757" : talk.look.dim
                        font.family: talk.look.font
                        font.pixelSize: talk.body
                        font.weight: busy.working ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                        // A slow breath on the words while it works.
                        SequentialAnimation on opacity {
                            running: busy.working && detail.playing && detail.animationLevel !== "off"
                            loops: Animation.Infinite
                            OpacityAnimator { to: 0.6; duration: 900; easing.type: Easing.InOutSine }
                            OpacityAnimator { to: 1; duration: 900; easing.type: Easing.InOutSine }
                        }
                    }
                }
            }

            // A way down when the reader is up in the past.
            FFWindow {
                visible: !talk.follow && !talk.atYEnd
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.margins: Kirigami.Units.largeSpacing
                width: newest.implicitWidth + Kirigami.Units.gridUnit
                height: Kirigami.Units.gridUnit * 1.5
                Text {
                    id: newest
                    anchors.centerIn: parent
                    text: i18n("Newest ↓")
                    color: "#ffffff"
                    font.pixelSize: talk.mono
                    font.weight: Font.DemiBold
                }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: { talk.follow = true; talk.positionViewAtEnd(); } }
            }
        }

        // ── No conversation to read: the screen ─────────────────────────────
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !detail.talking && !detail.changesOpen
            radius: 6
            color: Qt.alpha(Kirigami.Theme.textColor, 0.05)
            border.width: 1
            border.color: Qt.alpha(Kirigami.Theme.textColor, 0.12)
            clip: true

            Flickable {
                id: screenFlick
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing * 1.5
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
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                    color: Kirigami.Theme.textColor
                    selectionColor: Kirigami.Theme.highlightColor
                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                }
            }
            PlasmaComponents.Label {
                anchors.centerIn: parent
                visible: screenText.text === ""
                text: detail.session === null ? i18n("This session is gone")
                      : detail.daemon !== null && detail.daemon.screenError !== ""
                        ? i18n("Screen unavailable: %1", detail.daemon.screenError) : i18n("Nothing on its screen yet")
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

        // ── What changed, and a reply ───────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            Text {
                visible: text !== ""
                text: detail.session ? Talk.diffLine(detail.session.diffs) : ""
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font.family: "monospace"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
            }
            Item { Layout.fillWidth: true }
            // The keys a prompt in the terminal understands, when it waits for one.
            Repeater {
                model: detail.blocked ? [
                    { key: "up", label: "↑" }, { key: "down", label: "↓" },
                    { key: "enter", label: "Enter" }, { key: "esc", label: "Esc" },
                    { key: "y", label: "y" }, { key: "n", label: "n" }
                ] : []
                PlasmaComponents.ToolButton {
                    required property var modelData
                    text: modelData.label
                    implicitHeight: Kirigami.Units.gridUnit * 1.5
                    onClicked: if (detail.daemon && detail.sessionId !== "") detail.daemon.sendKey(detail.sessionId, modelData.key)
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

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
