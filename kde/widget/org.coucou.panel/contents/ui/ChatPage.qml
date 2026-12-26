// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Chat: the conversation with the daemon's chat interface, streamed into place.
// The page is read from the top: which model answers and the saved chats, the
// conversation, then the message being written and Send. Assistant output is
// drawn as plain text and monospace code blocks built from the text itself,
// never HTML, never a web engine. Text is selectable and each answer has its
// own copy button.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/chat.js" as Chat
import "../code/markdown.js" as Md
import "../code/drop.js" as Drop

Item {
    id: chat

    property var daemon: null
    // The conversation's look (Look.qml). The page draws no companion; main.qml
    // still sets these, and animationLevel and playing decide whether the
    // "answering" indicator turns.
    property var look: null
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true

    // The spacing scale: 4, 8, 12, 16.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)
    // A narrow dashboard: the toolbar's buttons keep their icon and lose their words.
    readonly property bool compact: chat.width < Kirigami.Units.gridUnit * 22
    // The conversation has a colour scheme of its own (not the desktop's).
    readonly property bool framed: chat.look !== null && chat.look.framed === true
    // Its ground, as on a session's page: each message stands on the colour its
    // text was made for, and the page's own controls stay on the desktop's.
    readonly property color ground: chat.framed ? Qt.alpha(chat.look.bg, chat.look.groundAlpha) : "transparent"

    // What stands above and below the conversation, then the opening lines
    // while nothing is said, or the talk itself (the popup caps the height).
    readonly property real wantedHeight: head.implicitHeight + foot.implicitHeight + chat.s2 * 2
        + (chat.turns.length === 0
           ? opening.implicitHeight + chat.s4
           : conversation.contentHeight)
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
    // 1.8: the provider whose models are unfolded in the picker, the lists
    // ModelsOf has returned so far, and the names it gave them.
    property string expandedId: ""
    property var modelLists: ({})
    property var subLabels: ({})
    property string extraError: ""
    property bool personaOpen: false
    property string personaText: ""
    property bool personaLoading: false
    property bool personaSaving: false
    readonly property var pickerRows: Chat.extendedModelRows(
        chat.models, chat.expandedId, chat.modelLists, chat.subLabels)
    // The chosen model's name: what ModelsOf called it first, because Models
    // appends a catalogue row labelled with the raw id for a chosen submodel.
    readonly property string modelName: {
        const id = chat.modelId;
        if (id === "")
            return "";
        const learned = chat.subLabels[id];
        if (learned !== undefined && String(learned) !== "")
            return String(learned);
        return Chat.modelLabel(chat.models, id);
    }
    // Regenerate belongs to the conversation's last answer only.
    readonly property string lastAnswerId: {
        const last = Chat.lastAssistant(chat.turns);
        return last !== null ? String(last.id || "") : "";
    }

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

    /** Open the picker on the current provider's row and read its models. */
    function openModelMenu() {
        if (chat.daemon === null || chat.streaming || chat.models.length === 0)
            return;
        chat.extraError = "";
        chat.loadModelsOf(Chat.providerFor(chat.models, chat.modelId), chat.modelId);
        modelMenu.open();
    }

    /**
     * Read one provider's models (ModelsOf) once and unfold that row. A list
     * already read stays; a failed one keeps its row and says why.
     */
    function loadModelsOf(provider, expandId) {
        const id = String(provider === undefined || provider === null ? "" : provider);
        if (id === "")
            return;
        chat.expandedId = String(expandId === undefined || expandId === null ? "" : expandId);
        const existing = chat.modelLists[id];
        if (existing !== undefined && existing.items !== null && existing.error === "")
            return;
        // Already reading this provider: one request is enough.
        if (existing !== undefined && existing.items === null && existing.error === "")
            return;
        const pending = {};
        for (const key in chat.modelLists)
            pending[key] = chat.modelLists[key];
        pending[id] = { items: null, error: "" };
        chat.modelLists = pending;
        extras.modelsOf(id, function (list) {
            const labels = {};
            for (const key in chat.subLabels)
                labels[key] = chat.subLabels[key];
            list.forEach(function (row) { labels[row.id] = row.label; });
            chat.subLabels = labels;
            const maps = {};
            for (const key in chat.modelLists)
                maps[key] = chat.modelLists[key];
            maps[id] = { items: list, error: "" };
            chat.modelLists = maps;
        }, function (name, message) {
            const maps = {};
            for (const key in chat.modelLists)
                maps[key] = chat.modelLists[key];
            maps[id] = { items: [], error: String(message || name || "") };
            chat.modelLists = maps;
            chat.extraError = Chat.errorText(name, message);
        });
    }

    /** A provider row: unfold or fold it. Choosing happens one level down. */
    function toggleProvider(row) {
        if (row === null || row === undefined || row.kind !== "model")
            return;
        if (chat.expandedId === String(row.id)) {
            chat.expandedId = "";
            return;
        }
        chat.loadModelsOf(String(row.provider), String(row.id));
    }

    function chooseSubmodel(row) {
        if (row === null || row === undefined || row.kind !== "submodel"
                || row.available !== true || chat.streaming)
            return;
        const labels = {};
        for (const key in chat.subLabels)
            labels[key] = chat.subLabels[key];
        labels[String(row.id)] = String(row.label);
        chat.subLabels = labels;
        chat.chooseModel(String(row.id));
        modelMenu.close();
    }

    /** The persona sheet: read the current text, then let it be edited. */
    function openPersona() {
        modelMenu.close();
        chat.extraError = "";
        chat.personaText = "";
        chat.personaLoading = true;
        chat.personaOpen = true;
        personaDialog.open();
        extras.persona(function (text) {
            chat.personaLoading = false;
            chat.personaText = text;
        }, function (name, message) {
            chat.personaLoading = false;
            personaDialog.close();
            chat.extraError = Chat.errorText(name, message);
        });
    }

    function savePersona() {
        if (chat.personaSaving)
            return;
        chat.extraError = "";
        chat.personaSaving = true;
        extras.savePersona(chat.personaText, function (text) {
            chat.personaSaving = false;
            chat.personaText = text;
            personaDialog.close();
            chat.sounded("send");
        }, function (name, message) {
            chat.personaSaving = false;
            chat.extraError = Chat.errorText(name, message);
        });
    }

    function clearPersona() {
        chat.personaText = "";
        chat.savePersona();
    }

    /** Answer the last question again; nothing changes if the daemon refuses. */
    function regenerate() {
        if (chat.daemon === null || chat.streaming)
            return;
        chat.extraError = "";
        extras.regenerate(chat.daemon.chatConversation, function () {
            chat.daemon.chatHistory();
            chat.sounded("send");
        }, function (name, message) {
            chat.extraError = Chat.errorText(name, message);
        });
    }

    ChatExtras {
        id: extras
        daemon: chat.daemon
    }

    Connections {
        target: extras
        function onFailed(where, name, message) {
            chat.extraError = Chat.errorText(name, message);
        }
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

    // A small drawn mark: a chevron that points right, or down when open.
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

    // The mark beside the model in use.
    component Tick: Shape {
        id: tick
        property color ink: Kirigami.Theme.textColor
        width: 12
        height: 10
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: tick.ink
            strokeWidth: 1.6
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            fillColor: "transparent"
            PathMove { x: 1.5; y: 5.5 }
            PathLine { x: 4.5; y: 8.5 }
            PathLine { x: 10.5; y: 1.5 }
        }
    }

    PlasmaComponents.Label {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 2
        visible: chat.daemon !== null && !chat.daemon.chatAvailable
        text: i18n("This Coucou does not have chat yet.")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        opacity: 0.6
    }

    ColumnLayout {
        anchors.fill: parent
        visible: chat.daemon === null || chat.daemon.chatAvailable
        spacing: chat.s2

        // ── The model, the saved chats, a new chat ───────────────────────────
        ColumnLayout {
            id: head
            Layout.fillWidth: true
            spacing: chat.s2

            RowLayout {
                Layout.fillWidth: true
                spacing: chat.s1

                // The model in use; a click opens the list of them.
                Rectangle {
                    id: modelButton
                    readonly property bool usable: !chat.streaming && chat.models.length > 0
                    Layout.fillWidth: true
                    Layout.maximumWidth: implicitWidth
                    implicitWidth: Math.ceil(modelName.implicitWidth) + chat.s2 * 3 + modelChevron.width
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.6)
                    radius: 6
                    opacity: modelButton.usable ? 1 : 0.6
                    color: modelHover.hovered && modelButton.usable ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent"
                    border.width: 1
                    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.25)
                    Behavior on color { ColorAnimation { duration: 120 } }

                    Text {
                        id: modelName
                        anchors.left: parent.left
                        anchors.leftMargin: chat.s2
                        anchors.right: modelChevron.left
                        anchors.rightMargin: chat.s2
                        anchors.verticalCenter: parent.verticalCenter
                        text: chat.modelId !== "" ? chat.modelName : i18n("Choose a model")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        elide: Text.ElideRight
                    }
                    Chevron {
                        id: modelChevron
                        down: true
                        anchors.right: parent.right
                        anchors.rightMargin: chat.s2
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    HoverHandler { id: modelHover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: chat.openModelMenu() }
                    Accessible.role: Accessible.Button
                    Accessible.name: i18n("Model")
                }

                Item { Layout.fillWidth: true }

                PlasmaComponents.Label {
                    visible: chat.copied
                    text: i18n("Copied")
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.positiveTextColor
                }

                PlasmaComponents.ToolButton {
                    id: historyButton
                    icon.name: "view-history"
                    text: i18n("Chats")
                    display: chat.compact ? PlasmaComponents.AbstractButton.IconOnly
                                          : PlasmaComponents.AbstractButton.TextBesideIcon
                    enabled: chat.daemon !== null
                    onClicked: { chat.daemon.chatList(); chat.deleting = ""; historyMenu.open(); }
                    PlasmaComponents.ToolTip.text: i18n("Saved chats")
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
                PlasmaComponents.ToolButton {
                    icon.name: "document-new"
                    text: i18n("New chat")
                    display: chat.compact ? PlasmaComponents.AbstractButton.IconOnly
                                          : PlasmaComponents.AbstractButton.TextBesideIcon
                    enabled: chat.daemon !== null && !chat.streaming && chat.turns.length > 0
                    onClicked: chat.daemon.chatNew()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered && chat.compact
                    PlasmaComponents.ToolTip.delay: 500
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: chat.line
            }

            Notice {
                Layout.fillWidth: true
                visible: chat.daemon !== null && chat.daemon.chatError !== ""
                kind: "error"
                text: chat.daemon !== null ? String(chat.daemon.chatError) : ""
            }

            Notice {
                Layout.fillWidth: true
                visible: chat.extraError !== ""
                kind: "error"
                text: chat.extraError
            }
        }

        // ── The conversation ────────────────────────────────────────────────
        PlasmaComponents.ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: chat.turns.length > 0
            PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

            ListView {
                id: conversation
                clip: true
                spacing: chat.s3
                model: chat.turns
                boundsBehavior: Flickable.StopAtBounds

                delegate: Column {
                    id: turnItem
                    required property var modelData
                    width: conversation.width
                    spacing: chat.s1

                    readonly property bool mine: String(turnItem.modelData.role || "") === "user"
                    readonly property string body: String(turnItem.modelData.text || "")
                    readonly property bool busy: !turnItem.mine && turnItem.modelData.done === false

                    // What was asked: the same words on a quiet band.
                    Rectangle {
                        visible: turnItem.mine
                        width: turnItem.width
                        height: turnItem.mine ? userText.height + chat.s2 * 2 : 0
                        radius: 6
                        color: chat.ground

                        Rectangle {
                            anchors.fill: parent
                            radius: 6
                            color: Qt.alpha(chat.look.text, 0.08)
                        }
                        TextEdit {
                            id: userText
                            x: chat.s3
                            y: chat.s2
                            width: parent.width - chat.s3 * 2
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
                        spacing: chat.s1

                        Rectangle {
                            width: answer.width
                            height: answerText.height + answerText.y * 2
                            radius: 6
                            color: chat.ground

                            TextEdit {
                                id: answerText
                                x: chat.framed ? chat.s3 : chat.s1
                                y: chat.framed ? chat.s2 : 0
                                width: answer.width - x * 2
                                height: Math.max(contentHeight, font.pixelSize * 1.4)
                                visible: !turnItem.mine
                                // A finished answer is shaped once and cached as a
                                // texture; a streaming one changes every delta and is
                                // left alone.
                                layer.enabled: !turnItem.mine && turnItem.modelData !== null
                                               && turnItem.modelData.done === true
                                layer.smooth: true
                                text: {
                                    if (turnItem.mine)
                                        return "";
                                    chat.daemon.mathRev;
                                    const look = Object.assign({}, chat.look, { maxWidth: answerText.width + chat.s2 - Kirigami.Units.gridUnit * 2 });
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
                        }

                        RowLayout {
                            visible: !turnItem.mine
                            x: chat.s1
                            width: answer.width - chat.s1
                            spacing: chat.s1

                            // A model is answering: the one thing here that moves.
                            PlasmaComponents.BusyIndicator {
                                visible: turnItem.busy && chat.playing && chat.animationLevel !== "off"
                                running: visible
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: Kirigami.Units.iconSizes.small
                            }
                            Text {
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
                                        line = i18n("Stopped, %1", line);
                                    else if (turnItem.modelData.done === false)
                                        line = i18n("Answering…");
                                    return line;
                                }
                                textFormat: Text.PlainText
                                color: Kirigami.Theme.textColor
                                opacity: turnItem.busy ? 1 : 0.6
                                font: Kirigami.Theme.smallFont
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.ToolButton {
                                visible: turnItem.modelData !== undefined && turnItem.modelData !== null
                                         && String(turnItem.modelData.id || "") === chat.lastAnswerId
                                icon.name: "view-refresh"
                                text: i18n("Regenerate")
                                display: PlasmaComponents.AbstractButton.IconOnly
                                enabled: chat.daemon !== null && !chat.streaming
                                onClicked: chat.regenerate()
                                PlasmaComponents.ToolTip.text: text
                                PlasmaComponents.ToolTip.visible: hovered
                                PlasmaComponents.ToolTip.delay: 500
                            }
                            PlasmaComponents.ToolButton {
                                icon.name: "edit-copy"
                                text: i18n("Copy answer")
                                display: PlasmaComponents.AbstractButton.IconOnly
                                onClicked: chat.copyText(turnItem.body)
                                PlasmaComponents.ToolTip.text: text
                                PlasmaComponents.ToolTip.visible: hovered
                                PlasmaComponents.ToolTip.delay: 500
                            }
                        }
                    }
                }
            }
        }

        // Nothing said yet: what the chat is for, and a few ways to start. It
        // sits just above the field its lines are put into.
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: opening.implicitHeight
            visible: chat.turns.length === 0

            Column {
                id: opening
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                spacing: 0

                Text {
                    width: parent.width
                    text: i18n("New chat")
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                Text {
                    width: parent.width
                    topPadding: chat.s1
                    bottomPadding: chat.s3
                    text: i18n("Ask about your sessions, or about a file you dropped here.")
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font: Kirigami.Theme.smallFont
                    wrapMode: Text.Wrap
                }
                // A line to start from: a click puts it in the field, nothing is sent.
                Repeater {
                    model: chat.starters
                    Item {
                        id: starter
                        required property string modelData
                        width: opening.width
                        height: Math.max(Math.round(Kirigami.Units.gridUnit * 2), starterText.implicitHeight + chat.s2 * 2)

                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            height: 1
                            color: chat.line
                        }
                        Rectangle {
                            anchors.fill: parent
                            anchors.topMargin: 1
                            color: starterHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                            Behavior on color { ColorAnimation { duration: 120 } }
                        }
                        Text {
                            id: starterText
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: chat.s1
                            anchors.rightMargin: chat.s1
                            anchors.verticalCenter: parent.verticalCenter
                            text: starter.modelData
                            color: Kirigami.Theme.textColor
                            font: Kirigami.Theme.defaultFont
                            wrapMode: Text.Wrap
                        }
                        HoverHandler { id: starterHover; cursorShape: Qt.PointingHandCursor }
                        TapHandler {
                            onTapped: {
                                input.text = starter.modelData;
                                input.forceActiveFocus();
                                input.cursorPosition = input.text.length;
                            }
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: starter.modelData
                    }
                }
            }
        }

        // ── What is attached, the message, and Send ──────────────────────────
        ColumnLayout {
            id: foot
            Layout.fillWidth: true
            spacing: chat.s2

            // Files from a drop: each one named, each one removable.
            Flow {
                id: attachments
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? implicitHeight : 0
                visible: chat.daemon !== null && chat.daemon.chatAttachments.length > 0
                spacing: chat.s1

                Repeater {
                    model: chat.daemon !== null ? chat.daemon.chatAttachments : []

                    Rectangle {
                        id: chip
                        required property var modelData
                        width: Math.min(chipRow.implicitWidth + chat.s2 + 2, attachments.width)
                        height: chipRow.implicitHeight + 2
                        radius: 6
                        color: Kirigami.Theme.alternateBackgroundColor
                        border.width: 1
                        border.color: chat.line

                        RowLayout {
                            id: chipRow
                            anchors.fill: parent
                            anchors.leftMargin: chat.s2
                            anchors.rightMargin: 2
                            spacing: chat.s1

                            Kirigami.Icon {
                                source: "mail-attachment"
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: Kirigami.Units.iconSizes.small
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: Drop.basename(String(chip.modelData))
                                textFormat: Text.PlainText
                                elide: Text.ElideMiddle
                            }
                            PlasmaComponents.ToolButton {
                                icon.name: "dialog-close"
                                text: i18n("Remove")
                                display: PlasmaComponents.AbstractButton.IconOnly
                                onClicked: chat.daemon.chatDetach(String(chip.modelData))
                                PlasmaComponents.ToolTip.text: text
                                PlasmaComponents.ToolTip.visible: hovered
                                PlasmaComponents.ToolTip.delay: 500
                            }
                        }
                    }
                }
            }

            // The message: the desktop's own text field, which grows with what
            // is typed, to a limit.
            PlasmaComponents.ScrollView {
                id: composer
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(Math.max(input.contentHeight + input.topPadding + input.bottomPadding,
                                                          Math.round(Kirigami.Units.gridUnit * 3)),
                                                 Kirigami.Units.gridUnit * 9)
                PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

                PlasmaComponents.TextArea {
                    id: input
                    wrapMode: TextEdit.Wrap
                    font.pixelSize: chat.look ? chat.look.size : Math.round(Kirigami.Units.gridUnit * 0.78)
                    font.family: chat.look ? chat.look.font : Kirigami.Theme.defaultFont.family
                    placeholderText: i18n("Write a message")
                    Accessible.name: i18n("Message")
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

            RowLayout {
                Layout.fillWidth: true
                spacing: chat.s2

                Text {
                    Layout.fillWidth: true
                    text: i18n("Enter sends, Shift+Enter starts a new line")
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }
                // Send, or Stop while it answers: the page's one main action.
                CardButton {
                    id: sendMark
                    readonly property bool ready: chat.streaming || Chat.cleanMessage(chat.draft) !== ""
                    text: chat.streaming ? i18n("Stop") : i18n("Send")
                    kind: chat.streaming ? "destructive" : "primary"
                    enabled: sendMark.ready
                    onTapped: {
                        if (chat.streaming) {
                            if (chat.daemon !== null)
                                chat.daemon.chatStop();
                        } else if (sendMark.ready) {
                            chat.send();
                        }
                    }
                    Accessible.role: Accessible.Button
                    Accessible.name: sendMark.text
                }
            }
        }
    }

    // Every saved chat, newest first: open one, or delete it (asked twice).
    property string deleting: ""
    Controls.Popup {
        id: historyMenu
        objectName: "historyMenu"
        parent: chat
        x: Math.max(0, chat.width - width)
        y: historyButton.mapToItem(chat, 0, historyButton.height).y
        width: Math.min(chat.width, Kirigami.Units.gridUnit * 26)
        height: Math.min(Kirigami.Units.gridUnit * 22, Math.max(Kirigami.Units.gridUnit * 5, chat.height - y),
                         Math.max(Kirigami.Units.gridUnit * 5, historyList.contentHeight + chat.s1 * 2))
        padding: chat.s1
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside

        contentItem: ListView {
            id: historyList
            clip: true
            spacing: 2
            model: chat.daemon !== null ? chat.daemon.chatConversations : []
            boundsBehavior: Flickable.StopAtBounds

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
                height: Math.round(Kirigami.Units.gridUnit * 2.6)
                radius: 6
                color: savedHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                // The chat on show is the chosen one of the list.
                border.width: saved.open ? 1 : 0
                border.color: Kirigami.Theme.highlightColor
                Behavior on color { ColorAnimation { duration: 120 } }

                Column {
                    anchors.left: parent.left
                    anchors.right: savedTools.left
                    anchors.leftMargin: chat.s2
                    anchors.rightMargin: chat.s1
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2
                    Text {
                        width: parent.width
                        text: String(saved.modelData.title || i18n("(no question yet)"))
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pointSize: Kirigami.Theme.defaultFont.pointSize
                        font.weight: saved.open ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Text {
                        width: parent.width
                        text: i18n("%1, %2", i18np("%1 message", "%1 messages", Number(saved.modelData.turns || 0)),
                                   Chat.since(saved.modelData.updatedAt, Date.now()))
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font: Kirigami.Theme.smallFont
                        elide: Text.ElideRight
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
                    anchors.rightMargin: chat.s1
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
                        PlasmaComponents.ToolTip.text: i18n("Delete this chat")
                        PlasmaComponents.ToolTip.visible: hovered && !sure
                        PlasmaComponents.ToolTip.delay: 500
                    }
                }
            }
        }
    }

    // The picker: grouped by kind, unavailable models greyed with their reason.
    Controls.Popup {
        id: modelMenu
        objectName: "modelMenu"
        parent: chat
        x: modelButton.mapToItem(chat, 0, modelButton.height).x
        y: modelButton.mapToItem(chat, 0, modelButton.height).y + 2
        width: Math.min(chat.width, Kirigami.Units.gridUnit * 24)
        height: Math.min(Kirigami.Units.gridUnit * 26, Math.max(Kirigami.Units.gridUnit * 7, chat.height - y),
                         Math.max(Kirigami.Units.gridUnit * 7, modelList.contentHeight + chat.s1 * 2))
        padding: chat.s1
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside

        contentItem: ListView {
            id: modelList
            clip: true
            model: chat.pickerRows
            boundsBehavior: Flickable.StopAtBounds

            delegate: Controls.ItemDelegate {
                id: modelItem
                required property var modelData
                readonly property string rowKind: String(modelItem.modelData.kind || "")
                readonly property bool quiet: modelItem.rowKind === "header" || modelItem.rowKind === "sub-loading"
                                              || modelItem.rowKind === "sub-empty" || modelItem.rowKind === "sub-error"
                width: modelList.width
                height: modelItem.rowKind === "header" ? Math.round(Kirigami.Units.gridUnit * 1.6)
                                                       : Math.round(Kirigami.Units.gridUnit * 1.9)
                leftPadding: chat.s2
                rightPadding: chat.s2
                topPadding: 0
                bottomPadding: 0
                enabled: modelItem.rowKind === "model" || modelItem.rowKind === "persona"
                         || (modelItem.rowKind === "submodel" && modelItem.modelData.available === true)
                text: {
                    if (modelItem.rowKind === "header")
                        return chat.groupLabel(String(modelItem.modelData.group));
                    if (modelItem.rowKind === "sub-loading")
                        return i18n("Reading the models…");
                    if (modelItem.rowKind === "sub-empty")
                        return i18n("No models listed.");
                    if (modelItem.rowKind === "sub-error")
                        return i18n("Could not read this provider's models.");
                    if (modelItem.rowKind === "persona")
                        return i18n("Persona…");
                    return String(modelItem.modelData.label || modelItem.modelData.id);
                }
                Accessible.name: modelItem.text

                contentItem: RowLayout {
                    spacing: chat.s2

                    // A provider folds and unfolds; its models are one step in.
                    Item {
                        implicitWidth: 12
                        implicitHeight: 10
                        visible: modelItem.rowKind !== "header" && modelItem.rowKind !== "persona"
                        Layout.leftMargin: modelItem.rowKind === "model" ? 0 : chat.s4

                        Chevron {
                            anchors.centerIn: parent
                            visible: modelItem.rowKind === "model"
                            down: modelItem.modelData.expanded === true
                            opacity: 0.7
                        }
                        Tick {
                            anchors.centerIn: parent
                            visible: modelItem.rowKind === "submodel" && modelItem.modelData.current === true
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        text: modelItem.text
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: modelItem.quiet ? 0.6
                               : modelItem.rowKind === "submodel" && modelItem.modelData.available !== true ? 0.5 : 1
                        font.family: Kirigami.Theme.defaultFont.family
                        font.pointSize: modelItem.rowKind === "header" ? Kirigami.Theme.smallFont.pointSize
                                                                       : Kirigami.Theme.defaultFont.pointSize
                        font.weight: modelItem.modelData.current === true ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Tick {
                        visible: modelItem.rowKind === "model" && modelItem.modelData.current === true
                    }
                    // Why a provider cannot be used, in the daemon's words.
                    Text {
                        Layout.fillWidth: true
                        visible: modelItem.rowKind === "model" && modelItem.modelData.available !== true
                                 && String(modelItem.modelData.why || "") !== ""
                        text: String(modelItem.modelData.why || "")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font: Kirigami.Theme.smallFont
                        elide: Text.ElideRight
                    }
                    Item {
                        Layout.fillWidth: true
                        implicitWidth: 0
                    }
                }

                // The persona is not a model: a line sets it apart.
                Rectangle {
                    visible: modelItem.rowKind === "persona"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    height: 1
                    color: chat.line
                }

                onClicked: {
                    if (modelItem.rowKind === "model")
                        chat.toggleProvider(modelItem.modelData);
                    else if (modelItem.rowKind === "submodel")
                        chat.chooseSubmodel(modelItem.modelData);
                    else if (modelItem.rowKind === "persona")
                        chat.openPersona();
                }
            }
        }
    }

    // The persona: one paragraph every provider is given before the
    // conversation's first question. Its text is the user's and is never logged.
    Controls.Dialog {
        id: personaDialog
        objectName: "personaDialog"
        parent: Controls.Overlay.overlay
        anchors.centerIn: parent
        modal: true
        title: i18n("Persona")
        width: Math.min(Kirigami.Units.gridUnit * 30,
                        (parent ? parent.width : chat.width) - Kirigami.Units.gridUnit)
        closePolicy: chat.personaSaving ? Controls.Popup.NoAutoClose : Controls.Popup.CloseOnEscape
        standardButtons: Controls.Dialog.NoButton

        contentItem: ColumnLayout {
            spacing: chat.s2

            PlasmaComponents.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                opacity: 0.65
                text: i18n("Given to every provider before the conversation's first question. It applies to new conversations and to a regenerated answer; a provider that already holds a history keeps the persona it had.")
            }
            PlasmaComponents.Label {
                Layout.fillWidth: true
                Layout.topMargin: chat.s1
                text: chat.personaLoading ? i18n("Reading…") : i18n("How you want your agents to answer")
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
            PlasmaComponents.ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 8
                PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

                PlasmaComponents.TextArea {
                    id: personaField
                    objectName: "personaText"
                    wrapMode: TextEdit.Wrap
                    enabled: !chat.personaLoading && !chat.personaSaving
                    text: chat.personaText
                    Accessible.name: i18n("Persona")
                    onTextChanged: {
                        // TextArea has no maximumLength; keep the bound here.
                        if (personaField.text.length > 2000)
                            personaField.text = personaField.text.slice(0, 2000);
                        chat.personaText = personaField.text;
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: chat.s2
                PlasmaComponents.Label {
                    text: i18n("%1 / 2000", Array.from(chat.personaText).length)
                    font.family: "monospace"
                    font.pixelSize: chat.monoSize
                    opacity: 0.6
                }
                PlasmaComponents.Label {
                    visible: chat.extraError !== ""
                    Layout.fillWidth: true
                    text: chat.extraError
                    color: Kirigami.Theme.negativeTextColor
                    wrapMode: Text.Wrap
                }
            }
        }

        footer: Controls.DialogButtonBox {
            Controls.Button {
                text: i18n("Save")
                enabled: !chat.personaLoading && !chat.personaSaving && chat.personaOpen
                onClicked: chat.savePersona()
            }
            Controls.Button {
                text: i18n("Clear")
                enabled: !chat.personaLoading && !chat.personaSaving
                onClicked: chat.clearPersona()
            }
            Controls.Button {
                text: i18n("Cancel")
                enabled: !chat.personaSaving
                onClicked: personaDialog.close()
            }
        }

        onClosed: {
            if (!chat.personaSaving)
                chat.personaOpen = false;
        }
    }
}
