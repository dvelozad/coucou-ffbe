// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Chat: the conversation with the daemon's chat interface, streamed into place.
// Assistant output is drawn as plain text and monospace code blocks built from
// the text itself — never HTML, never a web engine. Text is selectable and each
// answer has its own copy button.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/chat.js" as Chat
import "../code/markdown.js" as Md
import "../code/drop.js" as Drop

Item {
    id: chat

    property var daemon: null
    // The conversation's look (Look.qml), and the companion who keeps this page.
    property var look: null
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true
    // Short while there is nothing said; then as tall as the talk, to a limit.
    readonly property real wantedHeight: chat.turns.length === 0
        ? Kirigami.Units.gridUnit * 21
        : Kirigami.Units.gridUnit * 10 + conversation.contentHeight
    readonly property var starters: [
        i18n("What needs me right now?"),
        i18n("Summarise what my sessions did today"),
        i18n("Which sessions are stuck, and why?")
    ]
    signal sounded(string kind)

    readonly property var models: daemon !== null ? daemon.chatModels : []
    readonly property string modelId: daemon !== null ? String(daemon.chatModel || "") : ""
    readonly property bool streaming: daemon !== null
        && (String(daemon.chatStreamTurn || "") !== "" || Chat.streamingTurn(chat.turns) !== "")
    readonly property var turns: daemon !== null ? daemon.chatTurns : []
    readonly property string draft: daemon !== null ? String(daemon.chatDraftText || "") : ""
    readonly property var modelRowList: Chat.modelRows(chat.models)

    property bool copied: false

    function groupLabel(kind) {
        if (kind === "subscription")
            return i18n("Your subscriptions");
        if (kind === "harness")
            return i18n("Your plans");
        if (kind === "api")
            return i18n("API keys");
        if (kind === "local")
            return i18n("Local models");
        return i18n("Other");
    }

    function copyText(text) {
        clipboard.text = String(text === undefined || text === null ? "" : text);
        clipboard.selectAll();
        clipboard.copy();
        chat.copied = true;
        copiedTimer.restart();
    }

    function send() {
        if (chat.daemon === null || chat.streaming)
            return;
        if (Chat.cleanMessage(chat.draft) === "")
            return;
        if (chat.daemon.chatSend())
            chat.sounded("send");
    }

    function chooseModel(id) {
        if (chat.daemon !== null)
            chat.daemon.chatSetModel(String(id));
    }

    // A page switch destroys this Item; the draft lives in the daemon so it is
    // not lost on the way to Home and back.
    Component.onCompleted: input.text = chat.draft
    Connections {
        target: chat.daemon
        function onChatDraftTextChanged() {
            if (input.text !== chat.daemon.chatDraftText)
                input.text = chat.daemon.chatDraftText;
        }
        function onChatTurnsChanged() {
            if (conversation.atYEnd)
                conversation.positionViewAtEnd();
        }
        function onChatStreamTurnChanged() {
            if (conversation.atYEnd)
                conversation.positionViewAtEnd();
        }
    }

    Timer {
        id: copiedTimer
        interval: 1800
        onTriggered: chat.copied = false
    }

    // Copying needs a TextEdit to own the selection; it is never shown.
    TextEdit {
        id: clipboard
        visible: false
        width: 1
        height: 1
    }

    PlasmaComponents.Label {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 2
        visible: chat.daemon !== null && !chat.daemon.chatAvailable
        text: i18n("This Coucou does not have chat yet.")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        opacity: 0.7
    }

    ColumnLayout {
        anchors.fill: parent
        visible: chat.daemon === null || chat.daemon.chatAvailable
        spacing: Kirigami.Units.smallSpacing

        // ── The model and the conversation's own controls ────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            FFWindow {
                id: modelButton
                lit: false
                hot: modelHover.hovered
                opacity: !chat.streaming && chat.models.length > 0 ? 1 : 0.6
                implicitWidth: modelRow.implicitWidth + Kirigami.Units.gridUnit * 1.2
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.7)
                Row {
                    id: modelRow
                    anchors.centerIn: parent
                    spacing: 6
                    Text {
                        text: chat.modelId !== "" ? Chat.modelLabel(chat.models, chat.modelId) : i18n("Choose a model")
                        color: "#ffffff"
                        style: Text.Outline
                        styleColor: "#0a1030"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                        font.weight: Font.DemiBold
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: "▾"
                        color: "#ffe9a3"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
                HoverHandler { id: modelHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: if (!chat.streaming && chat.models.length > 0) modelMenu.open() }
                Accessible.role: Accessible.Button
                Accessible.name: i18n("Model")
            }

            Item { Layout.fillWidth: true }

            PlasmaComponents.Label {
                visible: chat.copied
                text: i18n("Copied")
                color: Kirigami.Theme.positiveTextColor
            }

            PlasmaComponents.ToolButton {
                id: historyButton
                icon.name: "view-history"
                text: i18n("Chats")
                display: PlasmaComponents.AbstractButton.TextBesideIcon
                enabled: chat.daemon !== null
                onClicked: { chat.daemon.chatList(); chat.deleting = ""; historyMenu.open(); }
            }
            PlasmaComponents.ToolButton {
                icon.name: "document-new"
                text: i18n("New chat")
                display: PlasmaComponents.AbstractButton.TextBesideIcon
                enabled: chat.daemon !== null && !chat.streaming && chat.turns.length > 0
                onClicked: chat.daemon.chatNew()
            }
        }

        Notice {
            Layout.fillWidth: true
            visible: chat.daemon !== null && chat.daemon.chatError !== ""
            kind: "error"
            text: chat.daemon !== null ? String(chat.daemon.chatError) : ""
        }

        // ── The conversation ────────────────────────────────────────────────
        Controls.ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: chat.turns.length > 0
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

            ListView {
                id: conversation
                clip: true
                spacing: Kirigami.Units.largeSpacing
                model: chat.turns

                delegate: Column {
                    id: turnItem
                    required property var modelData
                    width: conversation.width
                    spacing: Kirigami.Units.smallSpacing

                    readonly property bool mine: String(turnItem.modelData.role || "") === "user"
                    readonly property string body: String(turnItem.modelData.text || "")

                    TextMetrics {
                        id: userMetrics
                        font: userText.font
                        text: turnItem.body
                    }

                    // What was asked: a band with the prompt's mark, as on a session's page.
                    Rectangle {
                        visible: turnItem.mine
                        width: turnItem.width
                        height: turnItem.mine ? userText.height + Kirigami.Units.smallSpacing * 2.5 : 0
                        radius: 6
                        color: Qt.alpha(chat.look.text, 0.08)

                        Text {
                            x: Kirigami.Units.smallSpacing * 1.5
                            y: Kirigami.Units.smallSpacing * 1.25
                            text: "❯"
                            color: chat.look.user
                            font.pixelSize: chat.look.size
                            font.bold: true
                        }
                        TextEdit {
                            id: userText
                            x: Math.round(Kirigami.Units.gridUnit * 1.3)
                            y: Kirigami.Units.smallSpacing * 1.25
                            width: parent.width - x - Kirigami.Units.smallSpacing * 2
                            text: turnItem.body
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnPress: false
                            wrapMode: TextEdit.Wrap
                            textFormat: TextEdit.PlainText
                            color: chat.look.text
                            font.family: chat.look.font
                            font.pixelSize: chat.look.size
                            font.weight: Font.DemiBold
                            selectionColor: Kirigami.Theme.highlightColor
                            selectedTextColor: Kirigami.Theme.highlightedTextColor
                            height: Math.max(contentHeight, font.pixelSize * 1.4)
                        }
                    }

                    // The answer: formatted as a session's conversation is
                    // (paragraphs, lists, code, equations), then who answered.
                    Column {
                        id: answer
                        visible: !turnItem.mine
                        width: turnItem.width
                        spacing: Kirigami.Units.smallSpacing

                        TextEdit {
                            x: Kirigami.Units.smallSpacing
                            width: answer.width - Kirigami.Units.smallSpacing * 2
                            height: Math.max(contentHeight, font.pixelSize * 1.4)
                            visible: !turnItem.mine
                            text: {
                                if (turnItem.mine)
                                    return "";
                                chat.daemon.mathRev;
                                const look = Object.assign({}, chat.look, { maxWidth: answer.width - Kirigami.Units.gridUnit * 2 });
                                return Md.render(turnItem.body, look,
                                                 (tex, display) => chat.daemon.mathFor(tex, display, chat.look.text, chat.look.size * 12));
                            }
                            textFormat: TextEdit.RichText
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnPress: false
                            wrapMode: TextEdit.Wrap
                            color: chat.look.text
                            font.family: chat.look.font
                            font.pixelSize: chat.look.size
                            selectionColor: Kirigami.Theme.highlightColor
                            selectedTextColor: Kirigami.Theme.highlightedTextColor
                            onLinkActivated: function (link) { Qt.openUrlExternally(link) }
                        }

                        RowLayout {
                            visible: !turnItem.mine
                            width: answer.width
                            spacing: Kirigami.Units.smallSpacing

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: {
                                    if (!turnItem.modelData)
                                        return "";
                                    const model = String(turnItem.modelData.model || "");
                                    let line = Chat.modelLabel(chat.models, model);
                                    if (turnItem.modelData.error !== undefined
                                            && String(turnItem.modelData.error) !== "")
                                        line = String(turnItem.modelData.error);
                                    else if (turnItem.modelData.stopped === true)
                                        line = i18n("Stopped · %1", line);
                                    else if (turnItem.modelData.done === false)
                                        line = i18n("Answering…");
                                    return line;
                                }
                                readonly property bool busy: turnItem.modelData && turnItem.modelData.done === false
                                color: busy ? "#d97757" : Kirigami.Theme.textColor
                                font.weight: busy ? Font.DemiBold : Font.Normal
                                opacity: busy ? 1 : 0.6
                                elide: Text.ElideRight
                                SequentialAnimation on opacity {
                                    running: turnItem.modelData && turnItem.modelData.done === false
                                             && chat.playing && chat.animationLevel !== "off"
                                    loops: Animation.Infinite
                                    NumberAnimation { to: 0.5; duration: 800 }
                                    NumberAnimation { to: 1; duration: 800 }
                                }
                            }
                            PlasmaComponents.ToolButton {
                                icon.name: "edit-copy"
                                text: i18n("Copy answer")
                                display: PlasmaComponents.AbstractButton.IconOnly
                                onClicked: chat.copyText(turnItem.body)
                            }
                        }
                    }

                    Item {
                        width: 1
                        height: turnItem.mine ? 0 : Kirigami.Units.smallSpacing
                        visible: false
                    }
                }
            }
        }

        // Nothing said yet: the companion asks, with a few ways to start.
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: chat.turns.length === 0

            Actor {
                id: host
                x: Kirigami.Units.gridUnit * 1.2
                anchors.bottom: speech.bottom
                unit: chat.units ? chat.units.unitFor(chat.companionDir) : null
                density: 1.1
                state_: "idle"
                level: chat.animationLevel
                playing: chat.playing && chat.visible
                interactive: true
            }
            FFWindow {
                id: speech
                anchors.left: host.right
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                height: speechColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
                Column {
                    id: speechColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.smallSpacing * 1.5
                    Text {
                        width: parent.width
                        text: i18n("Kupo! What shall we look into?")
                        color: "#ffffff"
                        style: Text.Outline
                        styleColor: "#0a1030"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.86)
                        font.weight: Font.DemiBold
                        wrapMode: Text.Wrap
                    }
                    Text {
                        width: parent.width
                        text: i18n("Ask about your sessions, or about a file you dropped here.")
                        color: "#c9d3e6"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                        wrapMode: Text.Wrap
                    }
                    // The game's menu: pick a line to start from.
                    Repeater {
                        model: chat.starters
                        Item {
                            id: starter
                            required property string modelData
                            width: speechColumn.width
                            height: Math.round(Kirigami.Units.gridUnit * 1.35)
                            Rectangle {
                                anchors.fill: parent
                                radius: 4
                                color: starterHover.hovered ? Qt.rgba(1, 1, 1, 0.16) : "transparent"
                            }
                            Text {
                                x: starterHover.hovered ? 8 : 4
                                anchors.verticalCenter: parent.verticalCenter
                                text: "▸  " + starter.modelData
                                color: starterHover.hovered ? "#ffe9a3" : "#eef2fb"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                                Behavior on x { NumberAnimation { duration: 100 } }
                            }
                            HoverHandler { id: starterHover; cursorShape: Qt.PointingHandCursor }
                            TapHandler {
                                onTapped: {
                                    input.text = starter.modelData;
                                    input.forceActiveFocus();
                                    input.cursorPosition = input.text.length;
                                }
                            }
                        }
                    }
                }
            }
        }

        // ── Attachments from a drop ──────────────────────────────────────────
        Flow {
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? implicitHeight : 0
            visible: chat.daemon !== null && chat.daemon.chatAttachments.length > 0
            spacing: Kirigami.Units.smallSpacing

            Repeater {
                model: chat.daemon !== null ? chat.daemon.chatAttachments : []

                Rectangle {
                    id: chip
                    required property var modelData
                    width: chipRow.implicitWidth + Kirigami.Units.smallSpacing * 2
                    height: chipRow.implicitHeight + Kirigami.Units.smallSpacing
                    radius: height / 2
                    color: Kirigami.Theme.alternateBackgroundColor

                    RowLayout {
                        id: chipRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing / 2

                        Kirigami.Icon {
                            source: "mail-attachment"
                            implicitWidth: Kirigami.Units.iconSizes.small
                            implicitHeight: implicitWidth
                        }
                        PlasmaComponents.Label {
                            text: Drop.basename(String(chip.modelData))
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "dialog-close"
                            text: i18n("Remove")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            onClicked: chat.daemon.chatDetach(String(chip.modelData))
                        }
                    }
                }
            }
        }

        // ── The field: one box, the words centred in it, the send mark inside ──
        Rectangle {
            id: composer
            Layout.fillWidth: true
            implicitHeight: Math.min(Math.max(input.contentHeight + Kirigami.Units.gridUnit * 1.5,
                                              Kirigami.Units.gridUnit * 3.2),
                                     Kirigami.Units.gridUnit * 9)
            radius: 12
            color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
            border.width: input.activeFocus ? 1.5 : 1
            border.color: input.activeFocus ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.2)
            Behavior on border.color { ColorAnimation { duration: 140 } }

            Controls.ScrollView {
                anchors.left: parent.left
                anchors.right: sendMark.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                anchors.topMargin: 2
                anchors.bottomMargin: 2
                Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

                Controls.TextArea {
                    id: input
                    background: null
                    wrapMode: TextEdit.Wrap
                    color: Kirigami.Theme.textColor
                    selectionColor: Kirigami.Theme.highlightColor
                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                    placeholderTextColor: Qt.alpha(Kirigami.Theme.textColor, 0.45)
                    font.pixelSize: chat.look ? chat.look.size : Math.round(Kirigami.Units.gridUnit * 0.78)
                    font.family: chat.look ? chat.look.font : Kirigami.Theme.defaultFont.family
                    // One line sits in the middle of the box; more lines start at the top.
                    topPadding: Math.max(Kirigami.Units.smallSpacing * 1.5,
                                         (composer.implicitHeight - 4 - contentHeight) / 2)
                    bottomPadding: Kirigami.Units.smallSpacing * 1.5
                    leftPadding: 0
                    rightPadding: 0
                    placeholderText: i18n("Ask me anything…  (Enter sends, Shift+Enter for a new line)")
                    Keys.onPressed: function (event) {
                        const action = Chat.enterAction(
                            event.key === Qt.Key_Return ? "return"
                            : (event.key === Qt.Key_Enter ? "enter" : ""),
                            (event.modifiers & Qt.ShiftModifier) !== 0);
                        if (action === "send") {
                            event.accepted = true;
                            chat.send();
                        } else if (action === "newline") {
                            event.accepted = false;
                        }
                    }
                    onTextChanged: {
                        if (chat.daemon !== null)
                            chat.daemon.chatDraftText = text;
                    }
                }
            }

            // Send, or stop while it answers: one round mark.
            Rectangle {
                id: sendMark
                readonly property bool ready: chat.streaming || Chat.cleanMessage(chat.draft) !== ""
                anchors.right: parent.right
                anchors.rightMargin: Kirigami.Units.smallSpacing * 1.5
                anchors.bottom: parent.bottom
                anchors.bottomMargin: (Math.min(composer.implicitHeight, Kirigami.Units.gridUnit * 3.2) - height) / 2
                width: Math.round(Kirigami.Units.gridUnit * 2.1)
                height: width
                radius: width / 2
                color: chat.streaming ? "#e0484c" : sendMark.ready ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.14)
                scale: sendTap.pressed && sendMark.ready ? 0.92 : sendHover.hovered && sendMark.ready ? 1.06 : 1
                Behavior on scale { NumberAnimation { duration: 90 } }
                Behavior on color { ColorAnimation { duration: 140 } }

                Canvas {
                    anchors.centerIn: parent
                    width: parent.width * 0.5
                    height: width
                    property bool stop: chat.streaming
                    property bool lit: sendMark.ready
                    onStopChanged: requestPaint()
                    onLitChanged: requestPaint()
                    onPaint: {
                        const c = getContext("2d"), w = width;
                        c.reset();
                        if (stop) {
                            c.fillStyle = "#ffffff";
                            c.fillRect(w * 0.18, w * 0.18, w * 0.64, w * 0.64);
                            return;
                        }
                        c.strokeStyle = lit ? "#2a1c00" : "#888888";
                        c.lineWidth = Math.max(2, w * 0.14);
                        c.lineCap = "round";
                        c.lineJoin = "round";
                        c.beginPath();
                        c.moveTo(w / 2, w * 0.9); c.lineTo(w / 2, w * 0.12);
                        c.moveTo(w * 0.14, w * 0.48); c.lineTo(w / 2, w * 0.1); c.lineTo(w * 0.86, w * 0.48);
                        c.stroke();
                    }
                }
                HoverHandler { id: sendHover; cursorShape: sendMark.ready ? Qt.PointingHandCursor : Qt.ArrowCursor }
                TapHandler {
                    id: sendTap
                    onTapped: {
                        if (chat.streaming) {
                            if (chat.daemon !== null)
                                chat.daemon.chatStop();
                        } else if (sendMark.ready) {
                            chat.send();
                        }
                    }
                }
                Accessible.role: Accessible.Button
                Accessible.name: chat.streaming ? i18n("Stop") : i18n("Send")
            }
        }
    }

    // Every saved chat, newest first: open one, or delete it (asked twice).
    property string deleting: ""
    Controls.Popup {
        id: historyMenu
        parent: chat
        x: Math.max(0, chat.width - width)
        y: historyButton.mapToItem(chat, 0, historyButton.height).y
        width: Math.min(chat.width, Kirigami.Units.gridUnit * 26)
        height: Math.min(Kirigami.Units.gridUnit * 22,
                         Math.max(Kirigami.Units.gridUnit * 5, historyList.contentHeight + Kirigami.Units.largeSpacing))
        padding: Kirigami.Units.smallSpacing
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside

        contentItem: ListView {
            id: historyList
            clip: true
            spacing: 2
            model: chat.daemon !== null ? chat.daemon.chatConversations : []

            PlasmaComponents.Label {
                anchors.centerIn: parent
                visible: historyList.count === 0
                text: i18n("No saved chats yet")
                opacity: 0.6
            }

            delegate: Rectangle {
                id: saved
                required property var modelData
                readonly property bool open: chat.daemon !== null && String(chat.daemon.chatConversation) === String(saved.modelData.id)
                width: historyList.width
                height: Math.round(Kirigami.Units.gridUnit * 2.5)
                radius: 6
                color: saved.open ? Qt.alpha("#f5c542", 0.16)
                     : savedHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.1) : "transparent"

                Column {
                    anchors.left: parent.left
                    anchors.right: savedTools.left
                    anchors.leftMargin: Kirigami.Units.largeSpacing
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 1
                    Text {
                        width: parent.width
                        text: String(saved.modelData.title || i18n("(no question yet)"))
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                        font.weight: saved.open ? Font.Bold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Text {
                        width: parent.width
                        text: i18np("%1 message", "%1 messages", Number(saved.modelData.turns || 0)) + "  ·  "
                              + Chat.since(saved.modelData.updatedAt, Date.now())
                        color: Kirigami.Theme.textColor
                        opacity: 0.55
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
                    }
                }
                HoverHandler { id: savedHover; cursorShape: Qt.PointingHandCursor }
                TapHandler {
                    onTapped: {
                        chat.daemon.chatOpen(String(saved.modelData.id));
                        historyMenu.close();
                    }
                }
                Row {
                    id: savedTools
                    anchors.right: parent.right
                    anchors.rightMargin: Kirigami.Units.smallSpacing
                    anchors.verticalCenter: parent.verticalCenter
                    PlasmaComponents.ToolButton {
                        readonly property bool sure: chat.deleting === String(saved.modelData.id)
                        icon.name: sure ? "" : "edit-delete"
                        text: sure ? i18n("Delete?") : i18n("Delete")
                        display: sure ? PlasmaComponents.AbstractButton.TextOnly : PlasmaComponents.AbstractButton.IconOnly
                        onClicked: {
                            if (sure) {
                                chat.daemon.chatDelete(String(saved.modelData.id));
                                chat.deleting = "";
                            } else {
                                chat.deleting = String(saved.modelData.id);
                            }
                        }
                    }
                }
            }
        }
    }

    // The picker: grouped by kind, unavailable models greyed with their reason.
    Controls.Popup {
        id: modelMenu
        parent: chat
        x: modelButton.mapToItem(chat, 0, modelButton.height).x
        y: modelButton.mapToItem(chat, 0, modelButton.height).y
        width: Kirigami.Units.gridUnit * 22
        height: Math.min(Kirigami.Units.gridUnit * 26,
                         Math.max(Kirigami.Units.gridUnit * 7,
                                  chat.modelRowList.length * Kirigami.Units.gridUnit * 1.9))
        padding: Kirigami.Units.smallSpacing
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside

        contentItem: ListView {
            id: modelList
            clip: true
            model: chat.modelRowList

            delegate: Controls.ItemDelegate {
                id: modelItem
                required property var modelData
                width: modelList.width
                height: modelData.kind === "header"
                        ? Math.round(implicitHeight * 0.75) : implicitHeight
                enabled: modelData.kind === "model" && modelData.available === true
                text: {
                    if (modelData.kind === "header")
                        return chat.groupLabel(String(modelData.group));
                    let line = String(modelData.label || modelData.id);
                    if (modelData.current === true)
                        line = "✓ " + line;
                    if (modelData.available !== true && String(modelData.why || "") !== "")
                        line = line + " · " + String(modelData.why);
                    return line;
                }
                font.bold: modelData.kind === "header" || modelData.current === true
                onClicked: {
                    chat.chooseModel(String(modelData.id));
                    modelMenu.close();
                }
            }
        }
    }
}
