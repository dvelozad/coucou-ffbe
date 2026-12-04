// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// The drop sheet: files that were dragged onto the widget (or picked here) and
// the five things one can do with them. A transfer's refusals are shown with
// the one confirmation that would let it through, and a share link is created
// only by an explicit click.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs as Dialogs
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/drop.js" as Drop

Item {
    id: sheet

    property var daemon: null
    property var files: []

    // "" | session | project | drive
    property string mode: ""
    property int sessionIndex: 0
    property int projectIndex: 0
    property string subdir: ""
    property string target: "gdrive:"
    property string shareUrl: ""
    property string sharePath: ""

    signal picked(var paths)
    signal filesEdited(var paths)
    signal openChat()
    signal sounded(string kind)

    readonly property var providers: daemon !== null ? daemon.storageProviders : []
    readonly property var projects: daemon !== null ? daemon.storageProjects : []
    readonly property var sessions: (daemon !== null ? daemon.sessions : []).filter(
        function (s) { return s && s.state !== "gone"; })
    readonly property var sessionRows: Drop.sessionChoices(sheet.sessions)
    readonly property var projectRows: (sheet.projects || []).filter(
        function (p) { return p && String(p.id || "") !== ""; })
    readonly property var driveRows: (sheet.providers || []).filter(
        function (p) { return p && String(p.remote || "") !== ""; })
    readonly property var fileRows: Drop.fileChips(sheet.files)

    readonly property var transfer: daemon !== null ? daemon.transfer : ({})
    readonly property string transferState: String(sheet.transfer.state || "")

    function removeFile(path) {
        sheet.filesEdited(sheet.files.filter(function (p) { return p !== String(path); }));
    }

    function shareable(path) {
        const key = String(path || "");
        if (sheet.daemon === null)
            return false;
        return Drop.looksShared(key) || sheet.daemon.copiedTo[key] !== undefined;
    }

    function shareTarget(path) {
        const key = String(path || "");
        if (sheet.daemon !== null && sheet.daemon.copiedTo[key] !== undefined)
            return String(sheet.daemon.copiedTo[key]);
        return key;
    }

    function chosenSession() {
        if (sheet.sessionRows.length === 0)
            return "";
        const at = Math.max(0, Math.min(sheet.sessionIndex, sheet.sessionRows.length - 1));
        return String(sheet.sessionRows[at].id);
    }

    function chosenProject() {
        if (sheet.projectRows.length === 0)
            return "";
        const at = Math.max(0, Math.min(sheet.projectIndex, sheet.projectRows.length - 1));
        return String(sheet.projectRows[at].id);
    }

    function copyToProject() {
        const project = sheet.chosenProject();
        if (project === "" || sheet.daemon === null)
            return;
        if (sheet.daemon.fileTo(sheet.files, project, sheet.subdir,
                                 Drop.transferOptions()))
            sheet.mode = "";
    }

    function upload() {
        if (String(sheet.target).indexOf(":") < 0 || sheet.daemon === null)
            return;
        if (sheet.daemon.upload(sheet.files, sheet.target, Drop.transferOptions()))
            sheet.mode = "";
    }

    function sendToSession() {
        const id = sheet.chosenSession();
        if (id === "" || sheet.daemon === null)
            return;
        if (sheet.daemon.dropFiles(id, sheet.files)) {
            sheet.sounded("send");
            sheet.mode = "";
        }
    }

    function attachToChat() {
        if (sheet.daemon === null || sheet.files.length === 0)
            return;
        sheet.daemon.chatAttach(sheet.files);
        sheet.openChat();
    }

    Component.onCompleted: {
        if (sheet.driveRows.length > 0)
            sheet.target = Drop.uploadTarget(sheet.driveRows[0], "");
    }

    // The providers arrive after the page is built; fill the destination once
    // they do, and never overwrite a path the user has typed since.
    onDriveRowsChanged: {
        if ((sheet.target === "" || sheet.target === "gdrive:")
                && sheet.driveRows.length > 0)
            sheet.target = Drop.uploadTarget(sheet.driveRows[0], "");
    }

    Connections {
        target: sheet.daemon
        function onShareLinkReady(url, path) {
            sheet.shareUrl = String(url);
            sheet.sharePath = String(path);
        }
    }

    Dialogs.FileDialog {
        id: picker
        title: i18n("Choose files to send")
        fileMode: Dialogs.FileDialog.OpenFiles
        onAccepted: sheet.picked(selectedFiles)
    }

    DropArea {
        anchors.fill: parent
        onDropped: function (drop) {
            sheet.picked(Drop.pathsFromUrls(drop.urls));
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.Label {
                text: i18n("Drop")
                font.bold: true
                font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.15)
            }
            Item { Layout.fillWidth: true }
            PlasmaComponents.Button {
                text: i18n("Choose files…")
                icon.name: "document-open"
                onClicked: picker.open()
            }
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: sheet.files.length === 0
            text: i18n("Drag files here, or choose them above.")
            opacity: 0.6
            wrapMode: Text.Wrap
        }

        // ── The files, and what can be done with each ────────────────────────
        Flow {
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? implicitHeight : 0
            visible: sheet.files.length > 0
            spacing: Kirigami.Units.smallSpacing

            Repeater {
                model: sheet.fileRows

                Rectangle {
                    id: fileChip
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
                            text: String(fileChip.modelData.name)
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "dialog-close"
                            text: i18n("Remove")
                            display: PlasmaComponents.AbstractButton.IconOnly
                            onClicked: sheet.removeFile(String(fileChip.modelData.path))
                        }
                    }
                }
            }
        }

        // ── The five destinations ────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.Button {
                Layout.fillWidth: true
                text: i18n("Send to a session")
                icon.name: "utilities-terminal"
                enabled: sheet.files.length > 0 && sheet.sessionRows.length > 0
                onClicked: sheet.mode = sheet.mode === "session" ? "" : "session"
            }
            PlasmaComponents.Button {
                Layout.fillWidth: true
                text: i18n("Attach to chat")
                icon.name: "comment"
                enabled: sheet.daemon !== null && sheet.daemon.chatAvailable
                         && sheet.files.length > 0
                onClicked: sheet.attachToChat()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.Button {
                Layout.fillWidth: true
                text: i18n("File to project")
                icon.name: "folder-cloud"
                enabled: sheet.daemon !== null && sheet.daemon.storageAvailable
                         && sheet.files.length > 0 && sheet.projectRows.length > 0
                onClicked: sheet.mode = sheet.mode === "project" ? "" : "project"
            }
            PlasmaComponents.Button {
                Layout.fillWidth: true
                text: i18n("Upload to Drive")
                icon.name: "cloud-upload"
                enabled: sheet.daemon !== null && sheet.daemon.storageAvailable
                         && sheet.files.length > 0 && sheet.driveRows.length > 0
                onClicked: sheet.mode = sheet.mode === "drive" ? "" : "drive"
            }
        }

        // ── A destination's own form ─────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            visible: sheet.mode === "session"
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.ComboBox {
                id: sessionBox
                Layout.fillWidth: true
                model: sheet.sessionRows
                textRole: "label"
                currentIndex: sheet.sessionIndex
                onCurrentIndexChanged: sheet.sessionIndex = currentIndex
            }
            PlasmaComponents.Button {
                text: i18n("Send")
                enabled: sheet.sessionRows.length > 0
                onClicked: sheet.sendToSession()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: sheet.mode === "project"
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.ComboBox {
                id: projectBox
                Layout.fillWidth: true
                model: sheet.projectRows
                textRole: "label"
                currentIndex: sheet.projectIndex
                onCurrentIndexChanged: sheet.projectIndex = currentIndex
            }
            PlasmaComponents.TextField {
                Layout.fillWidth: true
                placeholderText: i18n("Folder inside the project (optional)")
                onTextChanged: sheet.subdir = text
            }
            PlasmaComponents.Button {
                text: i18n("Copy")
                enabled: sheet.projectRows.length > 0
                onClicked: sheet.copyToProject()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: sheet.mode === "drive"
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents.TextField {
                Layout.fillWidth: true
                text: sheet.target
                placeholderText: "gdrive:Shared/results"
                onTextChanged: sheet.target = text
            }
            PlasmaComponents.Button {
                text: i18n("Upload")
                enabled: String(sheet.target).indexOf(":") > 0
                onClicked: sheet.upload()
            }
        }

        // ── A transfer in flight, its result, or why it was refused ──────────
        ColumnLayout {
            Layout.fillWidth: true
            visible: sheet.transferState === "sending" || sheet.transferState === "running"
            spacing: Kirigami.Units.smallSpacing / 2

            RowLayout {
                Layout.fillWidth: true
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: String(sheet.transfer.file || "") !== ""
                          ? String(sheet.transfer.file) : i18n("Copying…")
                    elide: Text.ElideMiddle
                }
                PlasmaComponents.Label {
                    text: String(sheet.transfer.percent || 0) + " %"
                    opacity: 0.7
                }
            }
            PlasmaComponents.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: 100
                value: Number(sheet.transfer.percent || 0)
            }
        }

        Notice {
            Layout.fillWidth: true
            visible: sheet.transferState === "refused"
            kind: "warning"
            text: String(sheet.transfer.message || "")
            actionText: String(sheet.transfer.flag || "") === ""
                        ? "" : (String(sheet.transfer.flag) === "confirmRaw"
                                ? i18n("Send anyway (raw output)")
                                : i18n("Send anyway (large file)"))
            onActionTriggered: {
                if (sheet.daemon !== null)
                    sheet.daemon.retryTransfer(String(sheet.transfer.flag || ""));
            }
        }

        Notice {
            Layout.fillWidth: true
            visible: sheet.transferState === "error"
            kind: "error"
            text: String(sheet.transfer.message || i18n("The copy failed."))
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: sheet.transferState === "done"
            spacing: Kirigami.Units.smallSpacing / 2

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("Copied %1 file(s).",
                           sheet.transfer.done ? sheet.transfer.done.length : 0)
                color: Kirigami.Theme.positiveTextColor
                wrapMode: Text.Wrap
            }
            Repeater {
                model: sheet.transfer.done || []

                PlasmaComponents.Label {
                    required property var modelData
                    Layout.fillWidth: true
                    text: String(modelData.to || "")
                    font.family: "monospace"
                    opacity: 0.65
                    elide: Text.ElideMiddle
                }
            }
        }

        // ── Share links ──────────────────────────────────────────────────────
        ColumnLayout {
            Layout.fillWidth: true
            visible: sheet.files.length > 0
            spacing: Kirigami.Units.smallSpacing / 2

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("Share a file already in Dropbox")
                opacity: 0.7
            }

            Repeater {
                model: sheet.fileRows

                RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        text: String(modelData.name)
                        elide: Text.ElideMiddle
                    }
                    PlasmaComponents.Button {
                        text: i18n("Copy share link")
                        icon.name: "insert-link"
                        enabled: sheet.shareable(String(modelData.path))
                        onClicked: sheet.daemon.shareLink(
                                       sheet.shareTarget(String(modelData.path)))
                    }
                }
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: sheet.shareUrl !== ""
                text: i18n("Link copied. Anyone with the link may be able to open this file.")
                color: Kirigami.Theme.neutralTextColor
                wrapMode: Text.Wrap
            }
            TextEdit {
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? Math.max(contentHeight, font.pixelSize * 1.4) : 0
                visible: sheet.shareUrl !== ""
                text: sheet.shareUrl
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

        Item { Layout.fillHeight: true }
    }
}
