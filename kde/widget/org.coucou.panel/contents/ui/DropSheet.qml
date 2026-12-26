// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// The drop sheet: files that were dragged onto the widget (or picked here) and
// where they can go. It reads from the top: the files, the four places to send
// them, the chosen place's own form with its one button, then how the transfer
// went. A transfer's refusals are shown with the one confirmation that would
// let it through, and a share link is created only by an explicit click.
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
    // The sheet draws no companion and nothing on it moves but the progress
    // bar; main.qml still sets these.
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true
    // As tall as what is on it.
    readonly property real wantedHeight: column.implicitHeight + Kirigami.Units.largeSpacing

    // The spacing scale: 4, 8, 12, 16.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.72)
    // Side by side where there is room, one under the other in a narrow drawer.
    readonly property bool wide: sheet.width >= Kirigami.Units.gridUnit * 32
    readonly property bool dragging: dropZone.containsDrag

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
        id: dropZone
        anchors.fill: parent
        onDropped: function (drop) {
            sheet.picked(Drop.pathsFromUrls(drop.urls));
        }
    }

    // The label above an input, and above a group of choices.
    component FieldLabel: PlasmaComponents.Label {
        Layout.fillWidth: true
        font: Kirigami.Theme.smallFont
        opacity: 0.65
        elide: Text.ElideRight
    }

    PlasmaComponents.ScrollView {
        id: scroller
        anchors.fill: parent
        contentWidth: availableWidth
        contentHeight: column.implicitHeight
        PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

        ColumnLayout {
            id: column
            width: scroller.availableWidth
            spacing: sheet.s3

            // ── The files: dropped anywhere on this page, or chosen ──────────
            Surface {
                id: landing
                Layout.fillWidth: true
                // Something is held over the page: the line takes the highlight colour.
                selected: sheet.dragging
                implicitHeight: landingColumn.implicitHeight + sheet.s3 * 2

                ColumnLayout {
                    id: landingColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: sheet.s3
                    spacing: sheet.s2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: sheet.s2

                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: sheet.dragging ? i18n("Release to add the files")
                                : sheet.files.length === 0 ? i18n("Drop files here")
                                : i18np("%1 file", "%1 files", sheet.files.length)
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        PlasmaComponents.Button {
                            visible: sheet.files.length > 0
                            text: i18n("Add more…")
                            icon.name: "document-open"
                            onClicked: picker.open()
                        }
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        visible: sheet.files.length === 0
                        text: i18n("Then choose where they go: a session, the chat, a project folder or your Drive. Nothing leaves this computer until you choose.")
                        font: Kirigami.Theme.smallFont
                        opacity: 0.65
                        wrapMode: Text.Wrap
                    }
                    PlasmaComponents.Button {
                        visible: sheet.files.length === 0
                        text: i18n("Choose files…")
                        icon.name: "document-open"
                        onClicked: picker.open()
                    }

                    // One line per file: its name, a share link, and a way out.
                    ColumnLayout {
                        Layout.fillWidth: true
                        visible: sheet.files.length > 0
                        spacing: 0

                        Repeater {
                            model: sheet.fileRows

                            ColumnLayout {
                                id: fileRow
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 0

                                Rectangle {
                                    Layout.fillWidth: true
                                    implicitHeight: 1
                                    color: sheet.line
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: sheet.s1

                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: String(fileRow.modelData.name)
                                        textFormat: Text.PlainText
                                        elide: Text.ElideMiddle
                                    }
                                    PlasmaComponents.ToolButton {
                                        icon.name: "insert-link"
                                        text: i18n("Copy share link")
                                        display: PlasmaComponents.AbstractButton.IconOnly
                                        enabled: sheet.shareable(String(fileRow.modelData.path))
                                        onClicked: sheet.daemon.shareLink(
                                                       sheet.shareTarget(String(fileRow.modelData.path)))
                                        PlasmaComponents.ToolTip.text: text
                                        PlasmaComponents.ToolTip.visible: hovered
                                        PlasmaComponents.ToolTip.delay: 500
                                    }
                                    PlasmaComponents.ToolButton {
                                        icon.name: "dialog-close"
                                        text: i18n("Remove")
                                        display: PlasmaComponents.AbstractButton.IconOnly
                                        onClicked: sheet.removeFile(String(fileRow.modelData.path))
                                        PlasmaComponents.ToolTip.text: text
                                        PlasmaComponents.ToolTip.visible: hovered
                                        PlasmaComponents.ToolTip.delay: 500
                                    }
                                }
                            }
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 1
                            color: sheet.line
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: sheet.s2
                            text: i18n("A share link can be copied for a file that is already in Dropbox.")
                            font: Kirigami.Theme.smallFont
                            opacity: 0.65
                            wrapMode: Text.Wrap
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: sheet.s2
                            visible: sheet.shareUrl !== ""
                            text: i18n("Link copied. Anyone with the link may be able to open this file.")
                            color: Kirigami.Theme.neutralTextColor
                            wrapMode: Text.Wrap
                        }
                        TextEdit {
                            Layout.fillWidth: true
                            Layout.topMargin: sheet.s1
                            Layout.preferredHeight: visible ? Math.max(contentHeight, font.pixelSize * 1.4) : 0
                            visible: sheet.shareUrl !== ""
                            text: sheet.shareUrl
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnPress: false
                            wrapMode: TextEdit.WrapAnywhere
                            textFormat: TextEdit.PlainText
                            font.family: "monospace"
                            font.pixelSize: sheet.monoSize
                            color: Kirigami.Theme.textColor
                            selectionColor: Kirigami.Theme.highlightColor
                            selectedTextColor: Kirigami.Theme.highlightedTextColor
                        }
                    }
                }
            }

            // ── Where to: four places ────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: sheet.s1
                spacing: sheet.s1

                FieldLabel { text: i18n("Send to") }
                GridLayout {
                    Layout.fillWidth: true
                    columns: sheet.wide ? 4 : 2
                    columnSpacing: sheet.s2
                    rowSpacing: sheet.s2

                    Repeater {
                        model: [
                            { key: "session", title: i18n("A session"),
                              note: i18np("%1 open", "%1 open", sheet.sessionRows.length),
                              ready: sheet.files.length > 0 && sheet.sessionRows.length > 0 },
                            { key: "chat", title: i18n("The chat"),
                              note: i18n("Attach and open it"),
                              ready: sheet.daemon !== null && sheet.daemon.chatAvailable && sheet.files.length > 0 },
                            { key: "project", title: i18n("A project"),
                              note: i18np("%1 project", "%1 projects", sheet.projectRows.length),
                              ready: sheet.daemon !== null && sheet.daemon.storageAvailable
                                     && sheet.files.length > 0 && sheet.projectRows.length > 0 },
                            { key: "drive", title: i18n("Your Drive"),
                              note: sheet.driveRows.length > 0 ? String(sheet.driveRows[0].label || sheet.driveRows[0].remote || "") : i18n("Not set up"),
                              ready: sheet.daemon !== null && sheet.daemon.storageAvailable
                                     && sheet.files.length > 0 && sheet.driveRows.length > 0 }
                        ]

                        // A place: the chosen one has the highlight line; one
                        // that cannot take the files now is dimmed.
                        Surface {
                            id: door
                            required property var modelData
                            readonly property bool ready: door.modelData.ready === true
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: doorText.implicitHeight + sheet.s2 * 2
                            selected: sheet.mode === String(door.modelData.key)
                            hot: doorHover.hovered && door.ready
                            color: door.selected ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.highlightColor, 0.2))
                                 : door.hot ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.textColor, 0.06))
                                 : Kirigami.Theme.backgroundColor
                            opacity: door.ready ? 1 : 0.5

                            Column {
                                id: doorText
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.leftMargin: sheet.s3
                                anchors.rightMargin: sheet.s3
                                spacing: 2
                                Text {
                                    width: parent.width
                                    text: String(door.modelData.title)
                                    color: Kirigami.Theme.textColor
                                    font: Kirigami.Theme.defaultFont
                                    elide: Text.ElideRight
                                }
                                Text {
                                    width: parent.width
                                    text: String(door.modelData.note)
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.textColor
                                    opacity: 0.6
                                    font: Kirigami.Theme.smallFont
                                    elide: Text.ElideRight
                                }
                            }
                            HoverHandler { id: doorHover; cursorShape: door.ready ? Qt.PointingHandCursor : Qt.ArrowCursor }
                            TapHandler {
                                onTapped: {
                                    if (!door.ready)
                                        return;
                                    const key = String(door.modelData.key);
                                    if (key === "chat")
                                        sheet.attachToChat();
                                    else
                                        sheet.mode = sheet.mode === key ? "" : key;
                                }
                            }
                            Accessible.role: Accessible.Button
                            Accessible.name: String(door.modelData.title)
                        }
                    }
                }
            }

            // ── The chosen place's own form, and its one button ──────────────
            ColumnLayout {
                Layout.fillWidth: true
                visible: sheet.mode === "session"
                spacing: sheet.s1

                FieldLabel { text: i18n("Session") }
                PlasmaComponents.ComboBox {
                    id: sessionBox
                    Layout.fillWidth: true
                    model: sheet.sessionRows
                    textRole: "label"
                    currentIndex: sheet.sessionIndex
                    onCurrentIndexChanged: sheet.sessionIndex = currentIndex
                }
                CardButton {
                    Layout.topMargin: sheet.s2
                    text: i18n("Send")
                    kind: "primary"
                    enabled: sheet.sessionRows.length > 0
                    onTapped: sheet.sendToSession()
                    Accessible.role: Accessible.Button
                    Accessible.name: text
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: sheet.mode === "project"
                spacing: sheet.s1

                GridLayout {
                    Layout.fillWidth: true
                    columns: sheet.wide ? 2 : 1
                    columnSpacing: sheet.s4
                    rowSpacing: sheet.s3

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        spacing: sheet.s1

                        FieldLabel { text: i18n("Project") }
                        PlasmaComponents.ComboBox {
                            id: projectBox
                            Layout.fillWidth: true
                            model: sheet.projectRows
                            textRole: "label"
                            currentIndex: sheet.projectIndex
                            onCurrentIndexChanged: sheet.projectIndex = currentIndex
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        spacing: sheet.s1

                        FieldLabel { text: i18n("Folder inside the project (optional)") }
                        PlasmaComponents.TextField {
                            Layout.fillWidth: true
                            font.family: "monospace"
                            font.pixelSize: sheet.monoSize
                            onTextChanged: sheet.subdir = text
                        }
                    }
                }
                CardButton {
                    Layout.topMargin: sheet.s2
                    text: i18n("Copy")
                    kind: "primary"
                    enabled: sheet.projectRows.length > 0
                    onTapped: sheet.copyToProject()
                    Accessible.role: Accessible.Button
                    Accessible.name: text
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: sheet.mode === "drive"
                spacing: sheet.s1

                FieldLabel { text: i18n("Destination on the Drive") }
                PlasmaComponents.TextField {
                    Layout.fillWidth: true
                    text: sheet.target
                    font.family: "monospace"
                    font.pixelSize: sheet.monoSize
                    placeholderText: "gdrive:Shared/results"
                    onTextChanged: sheet.target = text
                }
                CardButton {
                    Layout.topMargin: sheet.s2
                    text: i18n("Upload")
                    kind: "primary"
                    enabled: String(sheet.target).indexOf(":") > 0
                    onTapped: sheet.upload()
                    Accessible.role: Accessible.Button
                    Accessible.name: text
                }
            }

            // ── A transfer in flight, its result, or why it was refused ──────
            ColumnLayout {
                Layout.fillWidth: true
                visible: sheet.transferState === "sending" || sheet.transferState === "running"
                spacing: sheet.s1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: sheet.s2
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        text: String(sheet.transfer.file || "") !== ""
                              ? String(sheet.transfer.file) : i18n("Copying…")
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                    }
                    PlasmaComponents.Label {
                        text: String(sheet.transfer.percent || 0) + " %"
                        font.family: "monospace"
                        font.pixelSize: sheet.monoSize
                        opacity: 0.65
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
                spacing: sheet.s1

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18np("Copied %1 file.", "Copied %1 files.",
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
                        textFormat: Text.PlainText
                        font.family: "monospace"
                        font.pixelSize: sheet.monoSize
                        opacity: 0.65
                        elide: Text.ElideMiddle
                    }
                }
            }
        }
    }
}
