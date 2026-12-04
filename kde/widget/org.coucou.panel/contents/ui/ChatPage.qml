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
import "../code/drop.js" as Drop

Item {
    id: chat

    property var daemon: null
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

            PlasmaComponents.ToolButton {
                id: modelButton
                text: chat.modelId !== ""
                      ? Chat.modelLabel(chat.models, chat.modelId) : i18n("Choose a model")
                icon.name: "arrow-down"
                display: PlasmaComponents.AbstractButton.TextBesideIcon
                enabled: !chat.streaming && chat.models.length > 0
                onClicked: modelMenu.open()
            }

            Item { Layout.fillWidth: true }

            PlasmaComponents.Label {
                visible: chat.copied
                text: i18n("Copied")
                color: Kirigami.Theme.positiveTextColor
            }

            PlasmaComponents.ToolButton {
                icon.name: "document-new"
                text: i18n("New chat")
                display: PlasmaComponents.AbstractButton.TextBesideIcon
                enabled: chat.daemon !== null && !chat.streaming
                onClicked: chat.daemon.chatReset()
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
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

            ListView {
                id: conversation
                clip: true
                spacing: Kirigami.Units.smallSpacing * 2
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

                    // A user turn: their words, selectable, on the right.
                    Rectangle {
                        visible: turnItem.mine
                        x: turnItem.width - width
                        width: Math.min(turnItem.width * 0.85,
                                        userMetrics.width + Kirigami.Units.smallSpacing * 2)
                        height: turnItem.mine ? userText.height + Kirigami.Units.smallSpacing * 2 : 0
                        radius: Kirigami.Units.smallSpacing
                        color: Kirigami.Theme.alternateBackgroundColor

                        TextEdit {
                            id: userText
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.smallSpacing
                            text: turnItem.body
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnPress: false
                            wrapMode: TextEdit.Wrap
                            textFormat: TextEdit.PlainText
                            color: Kirigami.Theme.textColor
                            selectionColor: Kirigami.Theme.highlightColor
                            selectedTextColor: Kirigami.Theme.highlightedTextColor
                            height: Math.max(contentHeight, font.pixelSize * 1.4)
                        }
                    }

                    // An assistant turn: plain text and code blocks, then its
                    // own copy button and the model that answered.
                    Column {
                        id: answer
                        visible: !turnItem.mine
                        width: turnItem.width
                        spacing: Kirigami.Units.smallSpacing

                        Repeater {
                            model: Chat.splitBlocks(turnItem.body)

                            Column {
                                id: block
                                required property var modelData
                                width: answer.width
                                spacing: 0

                                TextEdit {
                                    visible: String(block.modelData.kind) !== "code"
                                    width: block.width
                                    height: visible ? Math.max(contentHeight, font.pixelSize * 1.4) : 0
                                    text: String(block.modelData.text || "")
                                    readOnly: true
                                    selectByMouse: true
                                    activeFocusOnPress: false
                                    wrapMode: TextEdit.Wrap
                                    textFormat: TextEdit.PlainText
                                    color: Kirigami.Theme.textColor
                                    selectionColor: Kirigami.Theme.highlightColor
                                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                                }

                                Rectangle {
                                    visible: String(block.modelData.kind) === "code"
                                    width: block.width
                                    height: visible
                                            ? codeColumn.implicitHeight + Kirigami.Units.smallSpacing * 2 : 0
                                    radius: Kirigami.Units.smallSpacing
                                    color: Kirigami.Theme.alternateBackgroundColor
                                    border.width: 1
                                    border.color: Kirigami.Theme.disabledTextColor

                                    Column {
                                        id: codeColumn
                                        x: Kirigami.Units.smallSpacing
                                        y: Kirigami.Units.smallSpacing
                                        width: parent.width - Kirigami.Units.smallSpacing * 2

                                        RowLayout {
                                            width: parent.width
                                            spacing: Kirigami.Units.smallSpacing

                                            PlasmaComponents.Label {
                                                Layout.fillWidth: true
                                                text: String(block.modelData.lang || "") !== ""
                                                      ? String(block.modelData.lang) : i18n("Code")
                                                font.family: "monospace"
                                                opacity: 0.6
                                            }
                                            PlasmaComponents.ToolButton {
                                                icon.name: "edit-copy"
                                                text: i18n("Copy")
                                                display: PlasmaComponents.AbstractButton.IconOnly
                                                onClicked: chat.copyText(block.modelData.text)
                                            }
                                        }

                                        TextEdit {
                                            id: codeText
                                            width: parent.width
                                            height: Math.max(contentHeight, font.pixelSize * 1.4)
                                            text: String(block.modelData.text || "")
                                            readOnly: true
                                            selectByMouse: true
                                            activeFocusOnPress: false
                                            wrapMode: TextEdit.WrapAnywhere
                                            textFormat: TextEdit.PlainText
                                            font.family: "monospace"
                                            color: Kirigami.Theme.textColor
                                            selectionColor: Kirigami.Theme.highlightColor
                                            selectedTextColor: Kirigami.Theme.highlightedTextColor
                                        }
                                    }
                                }
                            }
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
                                opacity: 0.6
                                elide: Text.ElideRight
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

        // Nothing said yet: say what this page is for.
        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: chat.turns.length === 0
            text: i18n("Ask about your sessions, or about a file you dropped here.")
            opacity: 0.6
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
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

        // ── The field ────────────────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.TextArea {
                id: input
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(
                    Math.max(contentHeight + topPadding + bottomPadding,
                             Kirigami.Units.gridUnit * 2.2),
                    Kirigami.Units.gridUnit * 6)
                placeholderText: i18n("Ask me anything…")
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

            PlasmaComponents.Button {
                text: i18n("Send")
                icon.name: "document-send"
                enabled: !chat.streaming && Chat.cleanMessage(chat.draft) !== ""
                onClicked: chat.send()
            }

            PlasmaComponents.Button {
                visible: chat.streaming
                text: i18n("Stop")
                icon.name: "process-stop"
                onClicked: {
                    if (chat.daemon !== null)
                        chat.daemon.chatStop();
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
