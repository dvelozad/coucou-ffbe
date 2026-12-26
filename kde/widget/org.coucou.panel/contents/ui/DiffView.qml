// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// A session's whole change set: every file git differs from the last commit,
// its status, +/− counts, and, folded open, its hunks. "Refresh" reads it again
// and "Open in editor" hands the folder to VS Code (or the desktop's handler).
//
// The file list is one virtualized ListView over flat rows (code/changes.js):
// a 400 KB diff is thousands of lines and a Repeater would build every one.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/changes.js" as Changes

Item {
    id: view

    property var daemon: null
    property string sessionId: ""
    // The conversation's colours and fonts (Look.qml): ok, bad, dim, codeBg,
    // mono, monoSize are the keys this view reads.
    property var look: null

    property var diff: null
    // path -> true for every file showing its hunks.
    property var open: ({})
    property bool loading: false
    property string errorText: ""
    // The daemon does not serve Changes1 (an older build): say so, do not retry.
    property bool unavailable: false

    readonly property bool repo: Changes.isRepo(view.diff)
    readonly property var rows: Changes.rows(view.diff, view.open)
    readonly property var counts: Changes.summary(view.diff)
    readonly property string rootPath: Changes.root(view.diff)
    readonly property string branchName: Changes.branch(view.diff)
    readonly property bool cut: Changes.truncated(view.diff)
    readonly property real wantedHeight: Kirigami.Units.gridUnit * 44

    // The spacing scale (4, 8, 12) and the divider, as on Home.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)

    function refresh() {
        if (view.daemon === null || view.sessionId === "" || view.unavailable)
            return;
        if (typeof view.daemon.call !== "function")
            return;
        view.loading = true;
        view.errorText = "";
        view.daemon.call("org.coucou.Changes1", "Diff", [view.sessionId], function (json) {
            view.loading = false;
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                data = null;
            }
            if (data === null || typeof data !== "object") {
                view.errorText = i18n("The daemon sent changes that are not JSON.");
                return;
            }
            view.diff = data;
        }, function (error, message) {
            view.loading = false;
            if (view.daemon !== null && view.daemon.isUnknownInterface(error, message)) {
                view.unavailable = true;
                view.diff = null;
                return;
            }
            view.errorText = String(message || error || "");
        });
    }

    function openEditor() {
        if (view.daemon === null || view.sessionId === "" || view.unavailable)
            return;
        if (typeof view.daemon.call !== "function")
            return;
        view.errorText = "";
        view.daemon.call("org.coucou.Changes1", "OpenEditor", [view.sessionId], function () {
        }, function (error, message) {
            if (view.daemon !== null && view.daemon.isUnknownInterface(error, message)) {
                view.unavailable = true;
                return;
            }
            view.errorText = String(message || error || "");
        });
    }

    function toggle(path) {
        view.open = Changes.toggle(view.open, path);
    }

    function mono() {
        return view.look !== null && view.look.mono ? String(view.look.mono) : "monospace";
    }

    function monoSize() {
        return view.look !== null && view.look.monoSize
            ? Number(view.look.monoSize) : Math.round(Kirigami.Units.gridUnit * 0.66);
    }

    function codeBg() {
        if (view.look !== null && view.look.codeBg)
            return view.look.codeBg;
        return Qt.alpha(Kirigami.Theme.textColor, 0.05);
    }

    function toneColor(tone) {
        if (view.look !== null) {
            if (tone === "ok" && view.look.ok)
                return view.look.ok;
            if (tone === "bad" && view.look.bad)
                return view.look.bad;
            if (tone === "warn")
                return view.look.warn ? view.look.warn : view.look.dim;
            if (tone === "link")
                return view.look.link ? view.look.link : view.look.text;
            if (tone === "plain" && view.look.text)
                return view.look.text;
            if (view.look.dim)
                return view.look.dim;
        }
        if (tone === "ok")
            return Kirigami.Theme.positiveTextColor;
        if (tone === "bad")
            return Kirigami.Theme.negativeTextColor;
        return Kirigami.Theme.textColor;
    }

    function dimColor() {
        if (view.look !== null && view.look.dim)
            return view.look.dim;
        return Qt.alpha(Kirigami.Theme.textColor, 0.6);
    }

    function noteLabel(key) {
        switch (String(key)) {
        case "notARepo":
            return i18n("This folder is not a git repository.");
        case "noChanges":
            return i18n("No changes.");
        case "binary":
            return i18n("Binary file: there are no lines to show.");
        case "noLines":
            return i18n("No line changes (mode or metadata only).");
        case "fileCut":
            return i18n("This file is too large to show in full.");
        case "diffCut":
            return i18n("The diff is too large: the rest is not shown.");
        default:
            return "";
        }
    }

    function summaryLine() {
        if (!view.repo)
            return "";
        const count = view.counts.files;
        if (count === 0)
            return i18n("No changes");
        return i18np("%1 file", "%1 files", count)
            + ", +" + view.counts.added + " −" + view.counts.removed;
    }

    onSessionIdChanged: {
        view.diff = null;
        view.open = ({});
        view.errorText = "";
        view.unavailable = false;
        if (view.sessionId !== "")
            view.refresh();
    }

    onVisibleChanged: if (view.visible && view.sessionId !== "" && view.diff === null) view.refresh()

    Component.onCompleted: if (view.sessionId !== "" && view.diff === null) view.refresh()

    // The daemon may come back while this view is open; ask again then.
    Connections {
        target: view.daemon
        ignoreUnknownSignals: true
        function onRegisteredChanged() {
            if (view.daemon !== null && view.daemon.registered === true && view.visible && view.diff === null)
                view.refresh();
        }
    }

    // The fold mark of a file, drawn as on Home.
    component Chevron: Shape {
        id: chevron
        property bool down: false
        width: 10
        height: 10
        preferredRendererType: Shape.CurveRenderer
        rotation: chevron.down ? 90 : 0
        ShapePath {
            strokeColor: Kirigami.Theme.textColor
            strokeWidth: 1.6
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            fillColor: "transparent"
            PathMove { x: 3.5; y: 1.5 }
            PathLine { x: 7; y: 5 }
            PathLine { x: 3.5; y: 8.5 }
        }
    }

    ColumnLayout {
        id: column
        anchors.fill: parent
        spacing: 0

        // ── What this is, on which branch, and the two things to do ──────────
        RowLayout {
            Layout.fillWidth: true
            spacing: view.s2

            Text {
                Layout.leftMargin: view.s1
                text: i18n("Changes")
                color: Kirigami.Theme.textColor
                font.family: Kirigami.Theme.defaultFont.family
                font.pointSize: Kirigami.Theme.defaultFont.pointSize
                font.weight: Font.DemiBold
                textFormat: Text.PlainText
            }
            // The branch, as its name.
            Text {
                Layout.fillWidth: true
                text: view.branchName
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                opacity: 0.6
                elide: Text.ElideMiddle
                font.family: view.mono()
                font.pixelSize: view.monoSize()
            }

            PlasmaComponents.ToolButton {
                text: i18n("Refresh")
                icon.name: "view-refresh"
                display: PlasmaComponents.AbstractButton.IconOnly
                enabled: view.daemon !== null && view.sessionId !== "" && !view.unavailable
                onClicked: view.refresh()
                PlasmaComponents.ToolTip.text: text
                PlasmaComponents.ToolTip.visible: hovered
                PlasmaComponents.ToolTip.delay: 500
            }
            PlasmaComponents.Button {
                text: i18n("Open in editor")
                icon.name: "document-open"
                enabled: view.daemon !== null && view.sessionId !== "" && !view.unavailable
                onClicked: view.openEditor()
            }
        }

        // Where the repository is, then how much changed.
        Text {
            Layout.fillWidth: true
            Layout.topMargin: view.s1
            Layout.leftMargin: view.s1
            Layout.rightMargin: view.s1
            visible: view.rootPath !== ""
            text: view.rootPath
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            color: Kirigami.Theme.textColor
            opacity: 0.6
            font.family: view.mono()
            font.pixelSize: view.monoSize()
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: view.s1
            Layout.leftMargin: view.s1
            Layout.rightMargin: view.s1
            // With nothing changed, the list below says so.
            visible: view.repo && view.counts.files > 0
            spacing: view.s2
            Accessible.role: Accessible.StaticText
            Accessible.name: view.summaryLine()

            Text {
                text: i18np("%1 file", "%1 files", view.counts.files)
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font: Kirigami.Theme.smallFont
            }
            Text {
                text: "+" + view.counts.added
                textFormat: Text.PlainText
                color: view.toneColor("ok")
                font.family: view.mono()
                font.pixelSize: view.monoSize()
            }
            Text {
                text: "−" + view.counts.removed
                textFormat: Text.PlainText
                color: view.toneColor("bad")
                font.family: view.mono()
                font.pixelSize: view.monoSize()
            }
            Item { Layout.fillWidth: true }
        }

        Notice {
            Layout.fillWidth: true
            Layout.topMargin: view.s2
            visible: view.unavailable
            kind: "info"
            text: i18n("This Coucou does not show a session's changes yet.")
        }

        Notice {
            Layout.fillWidth: true
            Layout.topMargin: view.s2
            visible: view.errorText !== ""
            kind: "error"
            text: view.errorText
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            Layout.topMargin: view.s2
            Layout.leftMargin: view.s1
            visible: view.loading && view.diff === null
            text: i18n("Reading the changes…")
            textFormat: Text.PlainText
            opacity: 0.6
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: view.s2
            visible: view.diff !== null
            clip: true
            model: view.rows
            boundsBehavior: Flickable.StopAtBounds
            Controls.ScrollBar.vertical: PlasmaComponents.ScrollBar {}

            delegate: Item {
                id: row
                required property var modelData
                required property int index

                readonly property string kind: String(row.modelData.kind || "")
                readonly property var entry: row.modelData
                width: list.width
                height: content.implicitHeight

                ColumnLayout {
                    id: content
                    width: parent.width
                    spacing: 0

                    // ── One file: fold, status, path, counts ─────────────────
                    Rectangle {
                        Layout.fillWidth: true
                        visible: row.kind === "file"
                        implicitHeight: Math.max(Math.round(Kirigami.Units.gridUnit * 1.75),
                                                 fileRow.implicitHeight + view.s2)
                        color: fileHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                        Behavior on color { ColorAnimation { duration: 120 } }

                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            height: 1
                            color: view.line
                        }
                        RowLayout {
                            id: fileRow
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: view.s1
                            anchors.rightMargin: view.s2
                            spacing: view.s2

                            Chevron {
                                down: row.entry.open === true
                                opacity: 0.7
                            }
                            Text {
                                // M / A / D / R / ?
                                text: String(row.entry.letter || "")
                                textFormat: Text.PlainText
                                color: view.toneColor(row.entry.tone)
                                font.family: view.mono()
                                font.pixelSize: view.monoSize()
                                font.weight: Font.DemiBold
                                horizontalAlignment: Text.AlignHCenter
                                Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 0.9)
                            }
                            Text {
                                Layout.fillWidth: true
                                text: String(row.entry.path || "")
                                textFormat: Text.PlainText
                                elide: Text.ElideMiddle
                                color: Kirigami.Theme.textColor
                                font.family: view.mono()
                                font.pixelSize: view.monoSize()
                            }
                            Text {
                                visible: row.entry.binary === true
                                text: i18n("binary")
                                textFormat: Text.PlainText
                                color: Kirigami.Theme.textColor
                                opacity: 0.6
                                font: Kirigami.Theme.smallFont
                            }
                            Text {
                                visible: Number(row.entry.added || 0) > 0
                                text: "+" + Number(row.entry.added || 0)
                                textFormat: Text.PlainText
                                color: view.toneColor("ok")
                                font.family: view.mono()
                                font.pixelSize: view.monoSize()
                            }
                            Text {
                                visible: Number(row.entry.removed || 0) > 0
                                text: "−" + Number(row.entry.removed || 0)
                                textFormat: Text.PlainText
                                color: view.toneColor("bad")
                                font.family: view.mono()
                                font.pixelSize: view.monoSize()
                            }
                        }

                        HoverHandler {
                            id: fileHover
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler { onTapped: view.toggle(row.entry.path) }
                        Accessible.role: Accessible.Button
                        Accessible.name: String(row.entry.path || "")
                        Accessible.checkable: true
                        Accessible.checked: row.entry.open === true
                    }

                    // ── A hunk's @@ line ────────────────────────────────────
                    Text {
                        Layout.fillWidth: true
                        Layout.leftMargin: view.s1
                        Layout.rightMargin: view.s1
                        Layout.topMargin: view.s1
                        Layout.bottomMargin: view.s1
                        visible: row.kind === "hunk"
                        text: String(row.entry.header || "")
                        textFormat: Text.PlainText
                        color: view.dimColor()
                        elide: Text.ElideRight
                        font.family: view.mono()
                        font.pixelSize: view.monoSize()
                    }

                    // ── One line of the diff, in its monospace block ────────
                    Rectangle {
                        Layout.fillWidth: true
                        visible: row.kind === "line"
                        implicitHeight: lineText.implicitHeight + 2
                        color: row.entry.sign === "+"
                            ? Qt.alpha(view.toneColor("ok"), 0.14)
                            : row.entry.sign === "-"
                                ? Qt.alpha(view.toneColor("bad"), 0.14) : view.codeBg()

                        Text {
                            id: lineText
                            x: view.s1
                            y: 1
                            width: parent.width - view.s1 * 2
                            text: String(row.entry.sign || " ") + "  " + String(row.entry.text || "")
                            textFormat: Text.PlainText
                            wrapMode: Text.WrapAnywhere
                            color: row.entry.tone === "plain"
                                ? view.dimColor() : view.toneColor(row.entry.tone)
                            font.family: view.mono()
                            font.pixelSize: view.monoSize()
                        }
                    }

                    // ── A note: binary, cut, not a repository ───────────────
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.margins: view.s2
                        Layout.leftMargin: view.s1
                        Layout.rightMargin: view.s1
                        visible: row.kind === "note"
                        text: view.noteLabel(row.entry.text)
                        textFormat: Text.PlainText
                        color: view.dimColor()
                        wrapMode: Text.Wrap
                        font: Kirigami.Theme.smallFont
                    }
                }
            }
        }

        // Before the first answer there is no list: the heading stays on top.
        Item {
            Layout.fillHeight: true
            visible: !list.visible
        }
    }
}
