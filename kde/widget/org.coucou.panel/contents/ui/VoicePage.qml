// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Voice: Hex's state, the dictations Hex kept, and the recorded meetings that
// can be saved into a project. Dictation text stays hidden until a row is
// expanded: it is the user's speech, not something to display by default.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/voice.js" as Voice
import "../code/logic.js" as Logic

Item {
    id: voice

    property var daemon: null
    property var expanded: ({})
    property int projectIndex: 0

    signal back()

    readonly property var status: daemon !== null ? daemon.voiceStatus : ({})
    readonly property var meetings: daemon !== null ? daemon.meetings : []
    readonly property var dictations: daemon !== null ? daemon.dictations : []
    readonly property var projects: (daemon !== null ? daemon.storageProjects : []).filter(
        function (p) { return p && String(p.id || "") !== ""; })
    readonly property bool hexRunning: Voice.hexRunning(voice.status)

    function toggle(entry) {
        const key = String(entry.key || "");
        const next = {};
        for (const k in voice.expanded)
            next[k] = voice.expanded[k];
        const opening = next[key] !== true;
        next[key] = opening;
        voice.expanded = next;
        if (opening && voice.daemon !== null
                && voice.daemon.dictationText[key] === undefined)
            voice.daemon.voiceHistory(true);
    }

    function textFor(entry) {
        if (voice.daemon === null)
            return "";
        const text = voice.daemon.dictationText[String(entry.key || "")];
        return text === undefined ? "" : String(text);
    }

    function saveMeeting(meetingId) {
        if (voice.daemon === null || voice.projects.length === 0)
            return;
        const at = Math.max(0, Math.min(voice.projectIndex, voice.projects.length - 1));
        voice.daemon.meetingToProject(String(meetingId),
                                     String(voice.projects[at].id));
    }

    Controls.ScrollView {
        anchors.fill: parent
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

        ColumnLayout {
            width: parent.width
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.ToolButton {
                    icon.name: "go-previous"
                    text: i18n("Back")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: voice.back()
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Voice")
                    font.bold: true
                    font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.15)
                }
                PlasmaComponents.Button {
                    text: i18n("Open Hex settings")
                    icon.name: "configure"
                    enabled: voice.daemon !== null && voice.daemon.voiceAvailable
                    onClicked: voice.daemon.openHex()
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: voice.daemon !== null && !voice.daemon.voiceAvailable
                text: i18n("This Coucou does not have voice yet.")
                opacity: 0.7
                wrapMode: Text.Wrap
            }

            Notice {
                Layout.fillWidth: true
                visible: voice.daemon !== null && voice.daemon.voiceAvailable
                         && !voice.hexRunning
                kind: "warning"
                text: i18n("Hex is not running, so dictation is unavailable.")
                actionText: i18n("Open Hex")
                onActionTriggered: {
                    if (voice.daemon !== null)
                        voice.daemon.openHex();
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: voice.daemon !== null && voice.hexRunning
                text: {
                    const parts = [];
                    parts.push(i18n("Hex is running"));
                    if (String(voice.status.model || "") !== "")
                        parts.push(String(voice.status.model));
                    if (String(voice.status.shortcut || "") !== "")
                        parts.push(i18n("Key: %1", String(voice.status.shortcut)));
                    if (String(voice.status.state || "idle") !== "idle")
                        parts.push(String(voice.status.state));
                    return parts.join(" · ");
                }
                opacity: 0.75
                wrapMode: Text.Wrap
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: voice.daemon !== null && voice.daemon.voiceError !== ""
                text: voice.daemon !== null ? String(voice.daemon.voiceError) : ""
                color: Kirigami.Theme.negativeTextColor
                wrapMode: Text.Wrap
            }

            // ── Recent dictations ────────────────────────────────────────────
            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("Recent dictations")
                font.bold: true
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: voice.dictations.length === 0
                text: i18n("No dictations yet")
                opacity: 0.6
            }

            Repeater {
                model: voice.dictations

                ColumnLayout {
                    id: dictation
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing / 2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            text: Logic.agoText(String(dictation.modelData.at || ""), Date.now())
                            opacity: 0.6
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: {
                                const parts = [];
                                if (String(dictation.modelData.app || "") !== "")
                                    parts.push(String(dictation.modelData.app));
                                parts.push(i18n("%1 words",
                                                Number(dictation.modelData.words) || 0));
                                return parts.join(" · ");
                            }
                            elide: Text.ElideRight
                        }
                        PlasmaComponents.Button {
                            text: voice.expanded[String(dictation.modelData.key || "")] === true
                                  ? i18n("Hide text") : i18n("Show text")
                            onClicked: voice.toggle(dictation.modelData)
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        visible: voice.expanded[String(dictation.modelData.key || "")] === true
                        implicitHeight: textColumn.implicitHeight + Kirigami.Units.smallSpacing * 2
                        radius: Kirigami.Units.smallSpacing
                        color: Kirigami.Theme.alternateBackgroundColor

                        ColumnLayout {
                            id: textColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing / 2

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: voice.textFor(dictation.modelData)
                                visible: text !== ""
                                wrapMode: Text.Wrap
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                visible: voice.textFor(dictation.modelData) === ""
                                text: i18n("No text kept for this dictation")
                                opacity: 0.6
                            }
                        }
                    }
                }
            }

            // ── Meetings ─────────────────────────────────────────────────────
            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("Meetings")
                font.bold: true
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: String(voice.status.meeting
                                ? voice.status.meeting.state : "idle") === "recording"
                text: {
                    const meeting = voice.status.meeting || {};
                    return i18n("Recording: %1", String(meeting.title || ""));
                }
                color: Kirigami.Theme.negativeTextColor
            }

            RowLayout {
                Layout.fillWidth: true
                visible: voice.meetings.length > 0 && voice.projects.length > 0
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Label {
                    text: i18n("Save to project")
                    opacity: 0.7
                }
                PlasmaComponents.ComboBox {
                    id: projectBox
                    Layout.fillWidth: true
                    model: voice.projects
                    textRole: "label"
                    currentIndex: voice.projectIndex
                    onCurrentIndexChanged: voice.projectIndex = currentIndex
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: voice.meetings.length === 0
                text: i18n("No recorded meetings")
                opacity: 0.6
            }

            Repeater {
                model: voice.meetings

                RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: String(modelData.title || "")
                            font.bold: true
                            elide: Text.ElideRight
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: {
                                const parts = [];
                                const ago = Logic.agoText(String(modelData.startedAt || ""),
                                                          Date.now());
                                if (ago !== "")
                                    parts.push(ago);
                                const length = Voice.meetingLength(modelData);
                                if (length !== "")
                                    parts.push(length);
                                return parts.join(" · ");
                            }
                            opacity: 0.65
                        }
                    }

                    PlasmaComponents.Button {
                        text: i18n("Save to project")
                        enabled: voice.projects.length > 0
                        onClicked: voice.saveMeeting(String(modelData.id || ""))
                    }
                }
            }

            Item { Layout.preferredHeight: Kirigami.Units.smallSpacing }
        }
    }
}
