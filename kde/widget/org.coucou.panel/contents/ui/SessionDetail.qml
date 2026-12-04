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
    readonly property var session: (daemon !== null && sessionId !== "" && daemon.byId[sessionId] !== undefined)
                                    ? daemon.byId[sessionId] : null
    readonly property bool mine: daemon !== null && daemon.transcriptSession === sessionId
    readonly property bool talking: mine && daemon.transcriptSource !== "none" && daemon.transcriptSource !== ""
    readonly property var status: mine && daemon.transcriptStatus ? daemon.transcriptStatus : ({})
    readonly property var activity: mine ? daemon.transcriptActivity : null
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
                Canvas {
                    anchors.centerIn: parent
                    width: parent.width * 0.34; height: parent.height * 0.42
                    onPaint: {
                        const c = getContext("2d");
                        c.reset();
                        c.beginPath(); c.moveTo(width, 0); c.lineTo(0, height / 2); c.lineTo(width, height); c.closePath();
                        c.fillStyle = "#ffffff"; c.fill();
                    }
                }
                HoverHandler { id: backHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: detail.back() }
                Accessible.role: Accessible.Button
                Accessible.name: i18n("Back")
            }
            // More than a widget should hold: go on where the session lives.
            FFWindow {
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
            visible: detail.talking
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
                    visible: line.kind !== "note"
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
                        NumberAnimation { to: 0.25; duration: 500 }
                        NumberAnimation { to: 1; duration: 500 }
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
                            NumberAnimation { to: 0.6; duration: 900; easing.type: Easing.InOutSine }
                            NumberAnimation { to: 1; duration: 900; easing.type: Easing.InOutSine }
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
            visible: !detail.talking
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
