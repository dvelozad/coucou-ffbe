// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// One session, opened from the tree: its steps, the tail of its screen, a reply
// box, the keys a blocked prompt understands, and its diffs. The screen tail is
// asked for again every four seconds while the page is open, as plain text.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: detail

    property var daemon: null
    property string sessionId: ""
    readonly property var session: (daemon !== null && sessionId !== "" && daemon.byId[sessionId] !== undefined)
                                    ? daemon.byId[sessionId] : null

    signal back()
    signal sounded(string kind)

    property string seenFor: ""
    property string actionError: ""

    function refresh() {
        if (daemon === null || sessionId === "")
            return;
        detail.actionError = "";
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

    // The screen tail, refreshed while this page is up.
    Timer {
        interval: 4000
        repeat: true
        running: detail.visible && detail.sessionId !== "" && detail.daemon !== null
                 && detail.daemon.registered
        // The first read is Component.onCompleted / onSessionIdChanged; this
        // timer is the four-second refresh, not a second start.
        triggeredOnStart: false
        onTriggered: detail.refresh()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.ToolButton {
                icon.name: "go-previous"
                text: i18n("Back")
                display: PlasmaComponents.AbstractButton.IconOnly
                onClicked: detail.back()
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: detail.session ? String(detail.session.title || "") : i18n("This session is gone")
                    font.bold: true
                    elide: Text.ElideRight
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: detail.session !== null
                    text: {
                        if (!detail.session)
                            return "";
                        const parts = [];
                        parts.push(String(detail.session.harnessLabel || detail.session.harness || ""));
                        if (detail.session.model)
                            parts.push(String(detail.session.model));
                        parts.push(String(detail.session.state || ""));
                        return parts.join(" · ");
                    }
                    opacity: 0.75
                    elide: Text.ElideRight
                }
            }

            PlasmaComponents.Button {
                visible: detail.session !== null && detail.session.pane !== undefined && detail.session.pane !== null
                text: i18n("Open in herdr")
                icon.name: "window-new"
                onClicked: {
                    if (detail.daemon && detail.sessionId !== "")
                        detail.daemon.focusSession(detail.sessionId);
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

        PlasmaComponents.ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
                // Cards wrap; a horizontal scroll bar here only fights the vertical one.
                Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

            ColumnLayout {
                width: scroll.availableWidth
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: detail.session !== null && detail.session.cwd
                    text: detail.session ? String(detail.session.cwd) : ""
                    font.family: "monospace"
                    opacity: 0.65
                    elide: Text.ElideMiddle
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Steps")
                    font.bold: true
                }

                Repeater {
                    model: detail.session && detail.session.steps ? detail.session.steps : []

                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            text: {
                                const at = Date.parse(String(modelData.at || ""));
                                return isNaN(at) ? "" : Qt.formatTime(new Date(at), "hh:mm");
                            }
                            opacity: 0.55
                            font.family: "monospace"
                        }
                        PlasmaComponents.Label {
                            text: String(modelData.kind || "")
                            opacity: 0.55
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: String(modelData.text || "")
                            wrapMode: Text.Wrap
                        }
                    }
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: detail.daemon !== null && detail.daemon.screenError !== ""
                    text: detail.daemon ? i18n("Screen unavailable: %1", detail.daemon.screenError) : ""
                    opacity: 0.7
                    wrapMode: Text.Wrap
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Screen")
                    font.bold: true
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: screenText.height + Kirigami.Units.smallSpacing * 2
                    radius: Kirigami.Units.smallSpacing
                    color: Kirigami.Theme.alternateBackgroundColor
                    border.width: 1
                    border.color: Kirigami.Theme.disabledTextColor

                    TextEdit {
                        id: screenText
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Kirigami.Units.smallSpacing
                        text: detail.daemon && detail.daemon.screenSession === detail.sessionId
                              ? detail.daemon.screenText : ""
                        readOnly: true
                        selectByMouse: true
                        activeFocusOnPress: false
                        wrapMode: TextEdit.WrapAnywhere
                        textFormat: TextEdit.PlainText
                        font.family: "monospace"
                        color: Kirigami.Theme.textColor
                        selectionColor: Kirigami.Theme.highlightColor
                        selectedTextColor: Kirigami.Theme.highlightedTextColor
                        height: Math.min(Math.max(contentHeight, font.pixelSize * 1.5),
                                         Kirigami.Units.gridUnit * 12)
                    }
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Reply")
                    font.bold: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.TextField {
                        id: replyField
                        Layout.fillWidth: true
                        placeholderText: i18n("Type a reply and press Enter")
                        onAccepted: detail.sendReply()
                    }
                    PlasmaComponents.Button {
                        text: i18n("Send")
                        enabled: replyField.text.trim() !== ""
                        onClicked: detail.sendReply()
                    }
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Answer keys")
                    font.bold: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: [
                            { key: "up", label: "↑" },
                            { key: "down", label: "↓" },
                            { key: "enter", label: "Enter" },
                            { key: "esc", label: "Esc" },
                            { key: "y", label: "y" },
                            { key: "n", label: "n" }
                        ]

                        PlasmaComponents.Button {
                            required property var modelData
                            text: modelData.label
                            enabled: detail.daemon !== null
                            onClicked: {
                                if (detail.daemon && detail.sessionId !== "")
                                    detail.daemon.sendKey(detail.sessionId, modelData.key);
                            }
                        }
                    }
                }

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: detail.session !== null && detail.session.diffs
                             && detail.session.diffs.length > 0
                    text: i18n("Diffs")
                    font.bold: true
                }

                Repeater {
                    model: detail.session && detail.session.diffs ? detail.session.diffs : []

                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: String(modelData.file || "")
                            font.family: "monospace"
                            elide: Text.ElideMiddle
                        }
                        PlasmaComponents.Label {
                            text: "+" + String(modelData.added || 0)
                            color: Kirigami.Theme.positiveTextColor
                        }
                        PlasmaComponents.Label {
                            text: "−" + String(modelData.removed || 0)
                            color: Kirigami.Theme.negativeTextColor
                        }
                    }
                }

                Item { Layout.preferredHeight: Kirigami.Units.smallSpacing }
            }
        }
    }
}
