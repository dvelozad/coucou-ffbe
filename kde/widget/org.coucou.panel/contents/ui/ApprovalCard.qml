// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// The approval card, the most important piece of the widget.
//
// It follows CONTRACT.md exactly: the card is announced with Shown as soon as it
// is on screen, no Decide or Answer is sent until 600 ms after that, every
// decision carries a real ClickEvidence, and the card disappears the moment the
// daemon emits Resolved (from here or from any other surface). The command is
// shown verbatim, selectable and in a monospace font. Y and N work only while
// this card holds the keyboard focus, which is why the hint is only shown then.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/approvals.js" as Approvals
import "../code/markdown.js" as Md

FocusScope {
    id: card
    objectName: "approvalCard"

    property var request: null
    property var session: null
    property bool popupOpen: false
    property int queueIndex: 0
    property int queueCount: 0
    // Several cards can be on screen; only the oldest takes the keyboard, so
    // Y and N always mean the request that has waited longest.
    property bool keyboardCard: false
    // The widget's colour scheme (main.qml's Look). A card still draws a plan
    // without it, with the desktop's own colours.
    property var look: null

    signal showed(string requestId)
    signal decision(string requestId, string decision, string evidence)
    signal answered(string requestId, string answers, string evidence)
    signal handBackRequested(string requestId)
    // Always allow: the click's evidence and the typed answer travel as their
    // own signals; main.qml passes them to DecideAlways / AnswerText.
    signal alwaysAllowRequested(string requestId, string evidence)
    signal answeredText(string requestId, string text, string evidence)

    readonly property bool isQuestion: request !== null && String(request.kind) === "question"
    // A plan is decided like a permission request but never becomes a rule.
    readonly property bool isPlan: request !== null && String(request.kind) === "plan"
    readonly property bool isPermission: request !== null && String(request.kind) === "permission"
    readonly property bool singleQuestion: Approvals.singleQuestion(request)
    readonly property var effectiveLook: look !== null ? look : systemLook.look

    // What "Always allow" would remember, before it is remembered: the
    // daemon's own pattern (first two words for Bash; whole command for an
    // interpreter and for other tools) and the project folder. Null when there
    // is no permission request, no command or no folder to bind.
    readonly property var ruleDraft: Approvals.ruleDraft(request,
        session !== null ? session.harness : "",
        session !== null ? session.cwd : "")
    readonly property string ruleMatch: ruleDraft !== null ? String(ruleDraft.match) : ""
    readonly property string ruleFolder: ruleDraft !== null ? String(ruleDraft.cwd) : ""
    readonly property string planHtml: isPlan && request !== null
        ? Md.render(Approvals.planText(request), effectiveLook, null) : ""

    property bool alwaysOpen: false
    property bool otherOpen: false
    property string otherText: ""

    readonly property bool armed: guardDone
    readonly property string answers: (request !== null && isQuestion)
        ? Logic.answersJson(request.questions, picks) : ""

    // The colours a plan's Markdown is drawn with, when the host gave none.
    Look {
        id: systemLook
    }

    // When Shown was first called for this request (Daemon keeps it). A card
    // rebuilt because the queue changed inherits the original moment instead
    // of starting a fresh 600 ms guard.
    property real shownAtMs: 0

    // The moment this card went on screen: the click guard counts from here,
    // and it is the evidence's msSinceShown.
    property real shownMs: 0
    property bool guardDone: false
    property bool armedNoted: false
    property string begunFor: ""
    property string lastRequestId: ""
    property var picks: ({})

    // Inside a session's row on Home: the row already names the session, so
    // the card has no frame and no heading of its own.
    property bool embedded: false
    readonly property real pad: card.embedded ? 0 : Kirigami.Units.largeSpacing
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.2)

    visible: request !== null && popupOpen
    focus: visible
    implicitHeight: visible ? content.implicitHeight + card.pad * 2 : 0
    implicitWidth: content.implicitWidth + card.pad * 2

    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    function markArmed() {
        if (armedNoted)
            return;
        armedNoted = true;
        note({ ev: "card_armed", id: request ? request.id : "",
               ms: shownMs ? Math.round(Date.now() - shownMs) : 0,
               queue: queueCount, index: queueIndex + 1 });
    }

    /** Off screen: the request was resolved (from here or elsewhere) or the
        popup closed. Logged so the scenario tests can see the card leave. */
    function finish() {
        if (lastRequestId === "")
            return;
        note({ ev: "card", id: lastRequestId, visible: false });
        lastRequestId = "";
    }

    /** Shown once per request, when the card is really on screen. */
    function begin() {
        if (!visible || request === null)
            return;
        if (begunFor === request.id)
            return;
        begunFor = request.id;
        lastRequestId = request.id;
        shownMs = shownAtMs > 0 ? shownAtMs : Date.now();
        guardDone = Logic.clickAllowed(Date.now(), shownMs);
        if (guardDone) {
            guard.stop();
            markArmed();
        } else {
            armedNoted = false;
            guard.restart();
        }
        picks = ({});
        alwaysOpen = false;
        otherOpen = false;
        otherText = "";
        if (keyboardCard)
            forceActiveFocus();
        card.showed(request.id);
        note({ ev: "card", id: request.id, visible: true, kind: String(request.kind || "") });
    }

    onRequestChanged: {
        if (request === null) {
            finish();
            begunFor = "";
            guard.stop();
            guardDone = false;
            armedNoted = false;
            return;
        }
        // A delegate reused for the next request in the queue: the old card is
        // gone even though this item stayed.
        if (lastRequestId !== "" && lastRequestId !== request.id) {
            note({ ev: "card", id: lastRequestId, visible: false });
            lastRequestId = "";
        }
        begin();
    }
    onPopupOpenChanged: begin()
    onVisibleChanged: {
        if (visible)
            begin();
        else
            finish();
    }

    Timer {
        id: guard
        interval: Logic.CLICK_GUARD_MS
        onTriggered: {
            card.guardDone = true;
            card.markArmed();
        }
    }

    /** The only path to a decision: a real click or a focused key press. */
    function perform(decision_, x, y, pointer) {
        if (request === null)
            return;
        const now = Date.now();
        if (!Logic.clickAllowed(now, shownMs)) {
            card.note({ ev: "card_ignored", id: request.id,
                        ms: shownMs ? Math.round(now - shownMs) : -1 });
            return;
        }
        decision(request.id, decision_, Logic.clickEvidence(now, shownMs, x, y, pointer));
    }

    function submitAnswer(x, y, pointer) {
        if (request === null || answers === "")
            return;
        const now = Date.now();
        if (!Logic.clickAllowed(now, shownMs)) {
            card.note({ ev: "card_ignored", id: request.id,
                        ms: shownMs ? Math.round(now - shownMs) : -1 });
            return;
        }
        answered(request.id, answers, Logic.clickEvidence(now, shownMs, x, y, pointer));
    }

    function toggle(question, label) {
        const next = Object.assign({}, picks);
        if (question.multiSelect) {
            const current = Array.isArray(next[question.question]) ? next[question.question].slice() : [];
            const at = current.indexOf(label);
            if (at >= 0)
                current.splice(at, 1);
            else
                current.push(label);
            next[question.question] = current;
        } else {
            next[question.question] = label;
        }
        picks = next;
    }

    function picked(question, label) {
        const pick = picks[question.question];
        return Array.isArray(pick) ? pick.indexOf(label) >= 0 : pick === label;
    }

    /** "Other…": the one free-text answer a one-question card accepts. */
    function toggleOther() {
        otherOpen = !otherOpen;
        if (!otherOpen)
            otherText = "";
    }

    /**
     * The typed answer. Same guard and evidence as every other decision: a
     * TextField's Enter is a keyboard click, the Send button carries its own
     * pointer. The daemon bounds and cleans the text again.
     */
    function submitOther(x, y, pointer) {
        if (request === null || !singleQuestion || !otherOpen)
            return;
        const text = Approvals.cleanAnswer(otherText);
        if (text === "")
            return;
        const now = Date.now();
        if (!Logic.clickAllowed(now, shownMs)) {
            card.note({ ev: "card_ignored", id: request.id,
                        ms: shownMs ? Math.round(now - shownMs) : -1 });
            return;
        }
        otherOpen = false;
        card.note({ ev: "card_other", id: request.id, chars: text.length });
        answeredText(request.id, text, Logic.clickEvidence(now, shownMs, x, y, pointer));
    }

    /**
     * "Remember and allow": the same click rules as Allow. The request is
     * allowed here; whether it is also remembered is the daemon's answer,
     * which main.qml shows for a few seconds.
     */
    function performAlways(x, y, pointer) {
        if (request === null || !isPermission || ruleMatch === "")
            return;
        const now = Date.now();
        if (!Logic.clickAllowed(now, shownMs)) {
            card.note({ ev: "card_ignored", id: request.id,
                        ms: shownMs ? Math.round(now - shownMs) : -1 });
            return;
        }
        alwaysOpen = false;
        card.note({ ev: "card_always", id: request.id, matchChars: ruleMatch.length });
        alwaysAllowRequested(request.id, Logic.clickEvidence(now, shownMs, x, y, pointer));
    }

    // Y and N, only while this card itself holds the keyboard and the guard is
    // over. A read-only TextEdit below never takes focus, so no typing is
    // mistaken for a decision; an open "Always allow" panel wants an explicit
    // choice of its own.
    Keys.onPressed: function (event) {
        if (!card.armed || card.request === null || card.isQuestion || card.alwaysOpen)
            return;
        if (event.isAutoRepeat)
            return;
        if (event.key === Qt.Key_Y) {
            card.perform("allow", 0, 0, "keyboard");
            event.accepted = true;
        } else if (event.key === Qt.Key_N) {
            card.perform("deny", 0, 0, "keyboard");
            event.accepted = true;
        }
    }

    Rectangle {
        id: frame
        anchors.fill: parent
        radius: 6
        color: card.embedded ? "transparent" : Kirigami.Theme.backgroundColor
        border.width: card.embedded ? 0 : 1
        border.color: card.line

        ColumnLayout {
            id: content
            anchors.fill: parent
            anchors.margins: card.pad
            spacing: Kirigami.Units.smallSpacing * 2

            // Which session asks, for a card that stands on its own.
            RowLayout {
                Layout.fillWidth: true
                visible: !card.embedded
                spacing: Kirigami.Units.smallSpacing * 2

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: {
                        if (!card.session)
                            return "";
                        const who = String(card.session.harnessLabel || card.session.harness || "");
                        const title = String(card.session.title || "");
                        return who !== "" && title !== "" ? who + ", " + title : who + title;
                    }
                    textFormat: Text.PlainText
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                PlasmaComponents.Label {
                    visible: card.queueCount > 1
                    text: i18n("%1 of %2", card.queueIndex + 1, card.queueCount)
                    opacity: 0.65
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: card.isQuestion ? i18n("Asks")
                    : card.isPlan ? i18n("Has a plan")
                    : card.request && String(card.request.tool || "") !== ""
                      ? i18n("Wants to run %1", String(card.request.tool))
                      : i18n("Wants to run")
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                opacity: 0.65
                elide: Text.ElideRight
            }

            Rectangle {
                Layout.fillWidth: true
                visible: card.isPermission
                implicitHeight: commandText.height + Kirigami.Units.smallSpacing * 4
                radius: 6
                color: Kirigami.Theme.alternateBackgroundColor
                border.width: 1
                border.color: card.line

                TextEdit {
                    id: commandText
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Kirigami.Units.smallSpacing * 2
                    // Verbatim, selectable, wrapped: what is being authorised.
                    text: card.request ? String(card.request.command || "") : ""
                    readOnly: true
                    selectByMouse: true
                    activeFocusOnPress: false
                    wrapMode: TextEdit.WrapAnywhere
                    textFormat: TextEdit.PlainText
                    font.family: "monospace"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                    color: Kirigami.Theme.textColor
                    selectionColor: Kirigami.Theme.highlightColor
                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                    height: Math.min(Math.max(contentHeight, font.pixelSize * 1.5),
                                     Kirigami.Units.gridUnit * 8)
                    clip: true
                }
            }

            // A plan is Markdown a person reads and then approves or refuses.
            // The box is capped at 14 grid units and scrolls inside; a long
            // plan never turns a card into a wall.
            Rectangle {
                Layout.fillWidth: true
                visible: card.isPlan
                implicitHeight: Math.min(
                    Math.max(planArea.contentHeight + Kirigami.Units.smallSpacing * 2,
                             Kirigami.Units.gridUnit * 3),
                    Kirigami.Units.gridUnit * 14)
                radius: 6
                color: Kirigami.Theme.alternateBackgroundColor
                border.width: 1
                border.color: card.line

                PlasmaComponents.ScrollView {
                    anchors.fill: parent
                    anchors.margins: 1
                    clip: true

                    PlasmaComponents.TextArea {
                        id: planArea
                        objectName: "planText"
                        readOnly: true
                        selectByMouse: true
                        activeFocusOnPress: false
                        textFormat: TextEdit.RichText
                        text: card.planHtml
                        color: Kirigami.Theme.textColor
                        background: null
                        padding: Kirigami.Units.smallSpacing * 2
                        wrapMode: TextEdit.Wrap
                        selectionColor: Kirigami.Theme.highlightColor
                        selectedTextColor: Kirigami.Theme.highlightedTextColor
                    }
                }
            }

            // Always allow opens its confirmation here, in the card, so the
            // exact rule is read before it is made. Nothing is remembered until
            // "Remember and allow"; the daemon may still refuse a risky command.
            Rectangle {
                id: alwaysPanel
                objectName: "alwaysPanel"
                Layout.fillWidth: true
                visible: card.isPermission && card.alwaysOpen
                implicitHeight: alwaysBox.implicitHeight + Kirigami.Units.smallSpacing * 4
                radius: 6
                color: "transparent"
                border.width: 1
                border.color: card.line

                ColumnLayout {
                    id: alwaysBox
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Kirigami.Units.smallSpacing * 2
                    spacing: Kirigami.Units.smallSpacing * 2

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: i18n("Allow “%1” in %2 from now on, without asking",
                                   card.ruleMatch,
                                   card.ruleFolder !== "" ? card.ruleFolder : i18n("this folder"))
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        opacity: 0.65
                        font: Kirigami.Theme.smallFont
                        text: i18n("Coucou may still refuse to remember a risky command; this request would then be allowed once, and the reason shown.")
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing * 2

                        CardButton {
                            objectName: "rememberButton"
                            text: i18n("Remember and allow")
                            kind: "primary"
                            enabled: card.armed
                            onTapped: function (x, y, pointer) {
                                card.performAlways(x, y, Logic.pointerName(pointer));
                            }
                        }
                        CardButton {
                            objectName: "alwaysCancelButton"
                            text: i18n("Cancel")
                            kind: "normal"
                            enabled: card.armed
                            onTapped: card.alwaysOpen = false
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            // Questions: every option is a button; multi-select ones toggle.
            ColumnLayout {
                Layout.fillWidth: true
                visible: card.isQuestion
                spacing: Kirigami.Units.smallSpacing * 2

                Repeater {
                    model: card.request && card.isQuestion ? card.request.questions : []

                    ColumnLayout {
                        id: questionBlock
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: String(questionBlock.modelData.question || "")
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            Repeater {
                                model: Logic.optionsOf(questionBlock.modelData)

                                CardButton {
                                    required property var modelData
                                    objectName: "optionButton"
                                    Layout.fillWidth: true
                                    text: modelData.label
                                    kind: card.picked(questionBlock.modelData, modelData.label) ? "selected" : "normal"
                                    enabled: card.armed
                                    onTapped: function (x, y, pointer) {
                                        card.toggle(questionBlock.modelData, modelData.label);
                                    }
                                }
                            }

                            // One question can also be answered in words the
                            // agent did not offer. Several cannot: one text
                            // would answer questions the user never saw.
                            CardButton {
                                objectName: "otherButton"
                                visible: card.singleQuestion && questionBlock.index === 0
                                Layout.fillWidth: true
                                text: i18n("Other…")
                                kind: card.otherOpen ? "selected" : "normal"
                                enabled: card.armed
                                onTapped: if (card.armed) card.toggleOther()
                            }

                            PlasmaComponents.Label {
                                visible: otherField.visible
                                text: i18n("Your answer")
                                font: Kirigami.Theme.smallFont
                                opacity: 0.65
                            }
                            PlasmaComponents.TextField {
                                id: otherField
                                objectName: "otherField"
                                visible: card.singleQuestion && questionBlock.index === 0 && card.otherOpen
                                Layout.fillWidth: true
                                enabled: card.armed
                                maximumLength: Approvals.MAX_ANSWER
                                text: card.otherText
                                // The field is inside a delegate: only items in
                                // this scope can focus it.
                                onVisibleChanged: if (visible) Qt.callLater(function () { otherField.forceActiveFocus() })
                                onTextChanged: card.otherText = text
                                onAccepted: card.submitOther(0, 0, "keyboard")
                            }
                        }
                    }
                }
            }

            // The action that goes ahead is first; the refusal is apart, at the
            // far end.
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing * 2

                CardButton {
                    objectName: "allowButton"
                    visible: !card.isQuestion
                    text: card.isPlan ? i18n("Approve plan") : i18n("Allow")
                    kind: "primary"
                    enabled: card.armed
                    onTapped: function (x, y, pointer) {
                        card.perform("allow", x, y, Logic.pointerName(pointer));
                    }
                }

                CardButton {
                    objectName: "answerButton"
                    visible: card.isQuestion && !(card.singleQuestion && card.otherOpen)
                    text: i18n("Answer")
                    kind: "primary"
                    enabled: card.armed && card.answers !== ""
                    onTapped: function (x, y, pointer) {
                        card.submitAnswer(x, y, Logic.pointerName(pointer));
                    }
                }

                CardButton {
                    objectName: "otherAnswerButton"
                    visible: card.singleQuestion && card.otherOpen
                    text: i18n("Send answer")
                    kind: "primary"
                    enabled: card.armed && Approvals.cleanAnswer(card.otherText) !== ""
                    onTapped: function (x, y, pointer) {
                        card.submitOther(x, y, Logic.pointerName(pointer));
                    }
                }

                CardButton {
                    objectName: "alwaysAllowButton"
                    visible: card.isPermission && card.ruleMatch !== ""
                    text: i18n("Always allow…")
                    kind: card.alwaysOpen ? "selected" : "normal"
                    enabled: card.armed
                    onTapped: if (card.armed) card.alwaysOpen = !card.alwaysOpen
                }

                CardButton {
                    objectName: "handBackButton"
                    visible: card.request !== null && card.request.canHandBack === true
                    text: i18n("Reply in terminal")
                    kind: "normal"
                    enabled: card.armed
                    onTapped: function (x, y, pointer) {
                        if (!card.armed)
                            return;
                        card.handBackRequested(card.request.id);
                    }
                }

                Item { Layout.fillWidth: true }

                CardButton {
                    objectName: "denyButton"
                    visible: !card.isQuestion
                    text: card.isPlan ? i18n("Keep planning") : i18n("Deny")
                    kind: "destructive"
                    enabled: card.armed
                    onTapped: function (x, y, pointer) {
                        card.perform("deny", x, y, Logic.pointerName(pointer));
                    }
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: card.armed && card.activeFocus && card.keyboardCard && !card.isQuestion
                text: card.isPlan ? i18n("Press Y to approve, N to keep planning")
                                  : i18n("Press Y to allow, N to deny")
                font: Kirigami.Theme.smallFont
                opacity: 0.65
            }
        }
    }
}
