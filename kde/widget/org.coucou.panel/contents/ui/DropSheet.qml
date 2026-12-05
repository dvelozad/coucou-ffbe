// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// The drop sheet: files that were dragged onto the widget (or picked here) and
// the five things one can do with them. A transfer's refusals are shown with
// the one confirmation that would let it through, and a share link is created
// only by an explicit click.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Dialogs as Dialogs
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/drop.js" as Drop

Item {
    id: sheet

    property var daemon: null
    property var files: []
    // The companion who carries the files.
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true
    // As tall as what is on it.
    readonly property real wantedHeight: column.implicitHeight + Kirigami.Units.largeSpacing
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

    ColumnLayout {
        id: column
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing * 1.5

        // ── Where files land: the companion waits by a marked spot ───────────
        Item {
            id: landing
            Layout.fillWidth: true
            implicitHeight: Kirigami.Units.gridUnit * (sheet.files.length === 0 ? 7.5 : 4.6)
            Behavior on implicitHeight { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }

            Rectangle {
                id: spot
                anchors.fill: parent
                radius: 8
                color: sheet.dragging ? Qt.alpha("#f5c542", 0.16) : Qt.alpha(Kirigami.Theme.textColor, 0.045)
                Behavior on color { ColorAnimation { duration: 140 } }
            }
            // A dashed edge, walking while something is held over it. ShapePath
            // draws it on the GPU; the dash pattern is in pen widths, so the
            // 7/5 pixel dashes of the Canvas are divided by the pen each time.
            Shape {
                id: dashes
                anchors.fill: parent
                // The curve renderer has no dashed stroke; the geometry one does.
                preferredRendererType: Shape.GeometryRenderer
                property real walk: 0
                readonly property real pen: sheet.dragging ? 2 : 1.5
                ShapePath {
                    strokeColor: sheet.dragging ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.35)
                    strokeWidth: dashes.pen
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [7 / dashes.pen, 5 / dashes.pen]
                    dashOffset: -dashes.walk / dashes.pen
                    fillColor: "transparent"
                    PathMove { x: 9; y: 1 }
                    PathLine { x: dashes.width - 9; y: 1 }
                    PathAngleArc {
                        centerX: dashes.width - 9; centerY: 9; radiusX: 8; radiusY: 8
                        startAngle: 270; sweepAngle: 90
                    }
                    PathLine { x: dashes.width - 1; y: dashes.height - 9 }
                    PathAngleArc {
                        centerX: dashes.width - 9; centerY: dashes.height - 9
                        radiusX: 8; radiusY: 8
                        startAngle: 0; sweepAngle: 90
                    }
                    PathLine { x: 9; y: dashes.height - 1 }
                    PathAngleArc {
                        centerX: 9; centerY: dashes.height - 9; radiusX: 8; radiusY: 8
                        startAngle: 90; sweepAngle: 90
                    }
                    PathLine { x: 1; y: 9 }
                    PathAngleArc {
                        centerX: 9; centerY: 9; radiusX: 8; radiusY: 8
                        startAngle: 180; sweepAngle: 90
                    }
                }
                NumberAnimation on walk {
                    running: sheet.dragging && sheet.playing && sheet.animationLevel !== "off"
                    from: 0; to: 24; duration: 700; loops: Animation.Infinite
                }
            }
            Actor {
                id: porter
                x: Kirigami.Units.gridUnit * 1.2
                anchors.bottom: parent.bottom
                anchors.bottomMargin: Kirigami.Units.smallSpacing * 1.5
                unit: sheet.units ? sheet.units.unitFor(sheet.companionDir) : null
                density: sheet.files.length === 0 ? 1.0 : 0.72
                // It cheers for what it is handed, and readies itself while you hold something over it.
                state_: sheet.dragging ? "waiting" : sheet.transferState === "done" ? "success" : "idle"
                level: sheet.animationLevel
                playing: sheet.playing && sheet.visible
                interactive: true
            }
            ColumnLayout {
                anchors.left: porter.right
                anchors.leftMargin: Kirigami.Units.largeSpacing * 1.5
                anchors.right: parent.right
                anchors.rightMargin: Kirigami.Units.largeSpacing
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3

                Text {
                    Layout.fillWidth: true
                    text: sheet.dragging ? i18n("Let go, kupo!")
                        : sheet.files.length === 0 ? i18n("Drop files here")
                        : i18np("%1 file ready", "%1 files ready", sheet.files.length)
                    color: sheet.dragging ? "#f5c542" : Kirigami.Theme.textColor
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.95)
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                Text {
                    Layout.fillWidth: true
                    visible: sheet.files.length === 0
                    text: i18n("Then send them to a session, the chat, a project folder or your Drive. Nothing leaves this computer until you choose where.")
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                    wrapMode: Text.Wrap
                }
                PlasmaComponents.Button {
                    text: sheet.files.length === 0 ? i18n("Choose files…") : i18n("Add more…")
                    icon.name: "document-open"
                    onClicked: picker.open()
                }
            }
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
                    radius: 5
                    color: Qt.alpha(Kirigami.Theme.textColor, 0.07)
                    border.width: 1
                    border.color: Qt.alpha("#f5c542", 0.35)

                    RowLayout {
                        id: chipRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing / 2

                        Kirigami.Icon {
                            source: Drop.iconFor(String(fileChip.modelData.name))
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

        // ── Where to: four doors ─────────────────────────────────────────────
        GridLayout {
            Layout.fillWidth: true
            columns: width > Kirigami.Units.gridUnit * 30 ? 4 : 2
            columnSpacing: Kirigami.Units.smallSpacing * 1.5
            rowSpacing: Kirigami.Units.smallSpacing * 1.5

            Repeater {
                model: [
                    { key: "session", icon: "utilities-terminal", title: i18n("A session"),
                      note: i18np("%1 open", "%1 open", sheet.sessionRows.length),
                      ready: sheet.files.length > 0 && sheet.sessionRows.length > 0 },
                    { key: "chat", icon: "comment", title: i18n("The chat"),
                      note: i18n("Ask about them"),
                      ready: sheet.daemon !== null && sheet.daemon.chatAvailable && sheet.files.length > 0 },
                    { key: "project", icon: "folder-cloud", title: i18n("A project"),
                      note: i18np("%1 project", "%1 projects", sheet.projectRows.length),
                      ready: sheet.daemon !== null && sheet.daemon.storageAvailable
                             && sheet.files.length > 0 && sheet.projectRows.length > 0 },
                    { key: "drive", icon: "cloud-upload", title: i18n("Your Drive"),
                      note: sheet.driveRows.length > 0 ? String(sheet.driveRows[0].label || sheet.driveRows[0].remote || "") : i18n("Not set up"),
                      ready: sheet.daemon !== null && sheet.daemon.storageAvailable
                             && sheet.files.length > 0 && sheet.driveRows.length > 0 }
                ]

                FFWindow {
                    id: door
                    required property var modelData
                    readonly property bool ready: door.modelData.ready === true
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 4.2)
                    lit: sheet.mode === String(door.modelData.key)
                    hot: doorHover.hovered && door.ready
                    opacity: door.ready ? 1 : 0.45
                    scale: doorTap.pressed && door.ready ? 0.97 : 1
                    Behavior on scale { ScaleAnimator { duration: 80 } }

                    Column {
                        anchors.centerIn: parent
                        width: parent.width - Kirigami.Units.largeSpacing
                        spacing: 2
                        Kirigami.Icon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            source: String(door.modelData.icon)
                            width: Kirigami.Units.iconSizes.medium
                            height: width
                            color: "#ffffff"
                            isMask: true
                        }
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: String(door.modelData.title)
                            color: "#ffffff"
                            style: Text.Outline
                            styleColor: "#0a1030"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: String(door.modelData.note)
                            color: "#c9d3e6"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                            elide: Text.ElideRight
                        }
                    }
                    HoverHandler { id: doorHover; cursorShape: door.ready ? Qt.PointingHandCursor : Qt.ArrowCursor }
                    TapHandler {
                        id: doorTap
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
