// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// New session: pick a harness from the registry, a machine, a workspace, a
// project folder and a prompt; the daemon starts it in a new herdr pane.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/chat.js" as Chat

Item {
    id: newSession

    property var daemon: null
    // The companion who does the summoning.
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true
    // As tall as its form.
    readonly property real wantedHeight: form_.implicitHeight + Kirigami.Units.largeSpacing * 2
    // The folder was filled in from a project (and may be replaced by the next one picked).
    property bool folderFromProject: true
    readonly property bool ready: daemon !== null && daemon.registered && Logic.launchRequest(newSession.form()) !== ""

    function pickProject(index) {
        newSession.projectIndex = index;
        if (index < 0 || !(newSession.folderFromProject || cwdField.text === ""))
            return;
        const p = newSession.projects[index];
        cwdField.text = String(p && p.folders && p.folders.length ? p.folders[0] : "");
        newSession.folderFromProject = true;
    }

    signal back()
    signal launched()

    property int harnessIndex: 0
    property int machineIndex: 0
    // -1: none.
    property int workspaceIndex: -1
    property int projectIndex: -1
    property string problem: ""

    readonly property var harnesses: Chat.shownHarnesses(daemon !== null && daemon.harnesses ? daemon.harnesses : [])
    // The model it is started with ("" is the harness's own default).
    property string model: ""
    readonly property string kind: harnessIndex >= 0 && harnessIndex < harnesses.length ? String(harnesses[harnessIndex].kind || "") : ""
    readonly property bool takesModel: kind === "claude" || kind === "codex" || kind === "opencode"
    onKindChanged: { newSession.model = ""; modelField.text = ""; }
    readonly property var machines: daemon !== null && daemon.machines ? daemon.machines : []
    readonly property var workspaces: {
        if (machines.length === 0 || machineIndex < 0 || machineIndex >= machines.length)
            return [];
        return machines[machineIndex].workspaces || [];
    }
    readonly property var projects: daemon !== null && daemon.projects ? daemon.projects : []

    function idAt(list, index) {
        return (index >= 0 && index < list.length) ? String(list[index].id || "") : "";
    }

    function labelAt(list, index, fallback) {
        return (index >= 0 && index < list.length) ? String(list[index].label || fallback) : fallback;
    }

    function form() {
        return {
            harness: idAt(harnesses, harnessIndex),
            machine: idAt(machines, machineIndex),
            project: idAt(projects, projectIndex),
            workspace: idAt(workspaces, workspaceIndex),
            cwd: cwdField.text,
            model: newSession.takesModel ? newSession.model : "",
            prompt: promptField.text
        };
    }

    function launch() {
        const request = Logic.launchRequest(newSession.form());
        if (request === "") {
            newSession.problem = i18n("Choose a harness, a machine, a folder and a prompt first.");
            return;
        }
        newSession.problem = "";
        newSession.daemon.launch(request);
    }

    onMachineIndexChanged: newSession.workspaceIndex = -1

    Component.onCompleted: {
        if (newSession.daemon !== null) {
            newSession.daemon.loadHarnesses();
            if (newSession.projects.length > 0 && cwdField.text === "")
                newSession.pickProject(0);
        }
    }

    Connections {
        target: newSession.daemon
        function onLaunched(session) { newSession.launched() }
        function onLaunchFailed(message) { newSession.problem = message }
    }

    // A choice among a few: a chip, lit when it is the one.
    component Choice: Rectangle {
        id: choice
        property string label: ""
        property string note: ""
        property bool on: false
        property bool usable: true
        signal picked()
        width: choiceRow.implicitWidth + Kirigami.Units.largeSpacing * 1.6
        height: Math.round(Kirigami.Units.gridUnit * 1.6)
        radius: height / 2
        opacity: choice.usable ? 1 : 0.4
        color: choice.on ? Qt.alpha("#f5c542", 0.22)
             : choiceHover.hovered && choice.usable ? Qt.alpha(Kirigami.Theme.textColor, 0.14) : Qt.alpha(Kirigami.Theme.textColor, 0.06)
        border.width: choice.on ? 1.5 : 1
        border.color: choice.on ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.16)
        Behavior on color { ColorAnimation { duration: 120 } }
        Row {
            id: choiceRow
            anchors.centerIn: parent
            spacing: 5
            Text {
                text: choice.label
                color: Kirigami.Theme.textColor
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                font.weight: choice.on ? Font.Bold : Font.Normal
                anchors.verticalCenter: parent.verticalCenter
            }
            Text {
                visible: choice.note !== ""
                text: choice.note
                color: Kirigami.Theme.textColor
                opacity: 0.5
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                anchors.verticalCenter: parent.verticalCenter
            }
        }
        HoverHandler { id: choiceHover; cursorShape: choice.usable ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { onTapped: if (choice.usable) choice.picked() }
        Accessible.role: Accessible.RadioButton
        Accessible.name: choice.label
        Accessible.checked: choice.on
    }

    // A step's name, as the game's menu headers are.
    component Step: RowLayout {
        property string label: ""
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing
        Text {
            text: parent.label
            color: "#f5c542"
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
            font.weight: Font.Bold
            font.capitalization: Font.AllUppercase
            font.letterSpacing: 0.8
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.alpha("#f5c542", 0.6) }
                GradientStop { position: 1; color: Qt.alpha("#f5c542", 0.05) }
            }
        }
    }

    ColumnLayout {
        id: form_
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        spacing: Kirigami.Units.smallSpacing * 1.5

        // ── The summoner ────────────────────────────────────────────────────
        Item {
            Layout.fillWidth: true
            implicitHeight: Kirigami.Units.gridUnit * 4.6

            Actor {
                id: summoner
                x: Kirigami.Units.gridUnit * 0.8
                anchors.bottom: parent.bottom
                unit: newSession.units ? newSession.units.unitFor(newSession.companionDir) : null
                density: 0.85
                // It gathers itself once the form can be sent.
                state_: newSession.ready ? "working" : "idle"
                level: newSession.animationLevel
                playing: newSession.playing && newSession.visible
                interactive: true
            }
            FFWindow {
                anchors.left: summoner.right
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                height: Math.round(Kirigami.Units.gridUnit * 3.4)
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    x: Kirigami.Units.largeSpacing
                    width: parent.width - Kirigami.Units.largeSpacing * 2
                    spacing: 2
                    Text {
                        width: parent.width
                        text: i18n("Summon a session")
                        color: "#ffffff"
                        style: Text.Outline
                        styleColor: "#0a1030"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.9)
                        font.weight: Font.DemiBold
                    }
                    Text {
                        width: parent.width
                        text: {
                            const who = newSession.labelAt(newSession.harnesses, newSession.harnessIndex, i18n("an agent"));
                            const where = newSession.labelAt(newSession.machines, newSession.machineIndex, i18n("this computer"));
                            const space = newSession.workspaceIndex >= 0
                                ? " · " + newSession.labelAt(newSession.workspaces, newSession.workspaceIndex, "") : "";
                            return i18n("%1 on %2%3", who, where, space);
                        }
                        color: "#ffe9a3"
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                        elide: Text.ElideRight
                    }
                }
            }
        }

        // ── Who ─────────────────────────────────────────────────────────────
        Step { label: i18n("Who") }
        Flow {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Repeater {
                model: newSession.harnesses
                Choice {
                    required property var modelData
                    required property int index
                    label: String(modelData.label || modelData.id)
                    note: modelData.installed === false ? i18n("not installed") : ""
                    usable: modelData.installed !== false
                    on: newSession.harnessIndex === index
                    onPicked: { newSession.harnessIndex = index; newSession.problem = ""; }
                }
            }
        }

        // The model, where the harness takes one: a few names, or any other typed in.
        Flow {
            Layout.fillWidth: true
            visible: newSession.takesModel
            spacing: Kirigami.Units.smallSpacing
            Text {
                text: i18n("Model")
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                height: Math.round(Kirigami.Units.gridUnit * 1.6)
                verticalAlignment: Text.AlignVCenter
            }
            Repeater {
                model: Chat.modelChoices(newSession.kind)
                Choice {
                    required property string modelData
                    label: modelData === "" ? i18n("Its default") : modelData
                    on: newSession.model === modelData && modelField.text === ""
                    onPicked: { modelField.text = ""; newSession.model = modelData; }
                }
            }
            Rectangle {
                width: Kirigami.Units.gridUnit * 11
                height: Math.round(Kirigami.Units.gridUnit * 1.6)
                radius: height / 2
                color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
                border.width: modelField.text !== "" ? 1.5 : 1
                border.color: modelField.text !== "" ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.16)
                Controls.TextField {
                    id: modelField
                    anchors.fill: parent
                    anchors.leftMargin: Kirigami.Units.smallSpacing * 1.5
                    anchors.rightMargin: Kirigami.Units.smallSpacing
                    background: null
                    verticalAlignment: TextInput.AlignVCenter
                    color: Kirigami.Theme.textColor
                    placeholderTextColor: Qt.alpha(Kirigami.Theme.textColor, 0.45)
                    font.family: "monospace"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                    placeholderText: i18n("another model…")
                    onTextEdited: newSession.model = text.trim()
                }
            }
        }

        // ── Where ───────────────────────────────────────────────────────────
        Step { label: i18n("Where") }
        Flow {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Repeater {
                model: newSession.machines
                Choice {
                    required property var modelData
                    required property int index
                    label: String(modelData.label || modelData.id)
                    note: modelData.reachable === false ? i18n("offline") : ""
                    usable: modelData.reachable !== false
                    on: newSession.machineIndex === index
                    onPicked: { newSession.machineIndex = index; newSession.problem = ""; }
                }
            }
        }
        Flow {
            Layout.fillWidth: true
            visible: newSession.workspaces.length > 0
            spacing: Kirigami.Units.smallSpacing
            Text {
                text: i18n("Space")
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                height: Math.round(Kirigami.Units.gridUnit * 1.6)
                verticalAlignment: Text.AlignVCenter
            }
            Choice {
                label: i18n("A new one")
                on: newSession.workspaceIndex < 0
                onPicked: newSession.workspaceIndex = -1
            }
            Repeater {
                model: newSession.workspaces
                Choice {
                    required property var modelData
                    required property int index
                    label: String(modelData.label || modelData.id)
                    on: newSession.workspaceIndex === index
                    onPicked: newSession.workspaceIndex = index
                }
            }
        }
        Flow {
            Layout.fillWidth: true
            visible: newSession.projects.length > 0
            spacing: Kirigami.Units.smallSpacing
            Text {
                text: i18n("Project")
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                height: Math.round(Kirigami.Units.gridUnit * 1.6)
                verticalAlignment: Text.AlignVCenter
            }
            Choice {
                label: i18n("None")
                on: newSession.projectIndex < 0
                onPicked: newSession.projectIndex = -1
            }
            Repeater {
                model: newSession.projects
                Choice {
                    required property var modelData
                    required property int index
                    label: String(modelData.label || modelData.id)
                    on: newSession.projectIndex === index
                    onPicked: newSession.pickProject(index)
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 2.3)
            radius: 8
            color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
            border.width: cwdField.activeFocus ? 1.5 : 1
            border.color: cwdField.activeFocus ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.2)
            Kirigami.Icon {
                id: folderIcon
                x: Kirigami.Units.largeSpacing
                anchors.verticalCenter: parent.verticalCenter
                source: "folder"
                width: Kirigami.Units.iconSizes.small
                height: width
            }
            Controls.TextField {
                id: cwdField
                anchors.left: folderIcon.right
                anchors.right: parent.right
                anchors.leftMargin: Kirigami.Units.smallSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                anchors.verticalCenter: parent.verticalCenter
                background: null
                color: Kirigami.Theme.textColor
                placeholderTextColor: Qt.alpha(Kirigami.Theme.textColor, 0.45)
                font.family: "monospace"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                placeholderText: i18n("The folder it works in")
                onTextEdited: { newSession.folderFromProject = false; newSession.problem = ""; }
            }
        }

        // ── What ────────────────────────────────────────────────────────────
        Step { label: i18n("What") }
        Rectangle {
            id: promptBox
            Layout.fillWidth: true
            implicitHeight: Math.min(Math.max(promptField.contentHeight + Kirigami.Units.gridUnit * 1.4,
                                              Kirigami.Units.gridUnit * 5), Kirigami.Units.gridUnit * 11)
            radius: 12
            color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
            border.width: promptField.activeFocus ? 1.5 : 1
            border.color: promptField.activeFocus ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.2)
            Controls.ScrollView {
                anchors.fill: parent
                anchors.margins: 2
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
                Controls.TextArea {
                    id: promptField
                    background: null
                    wrapMode: TextEdit.Wrap
                    color: Kirigami.Theme.textColor
                    placeholderTextColor: Qt.alpha(Kirigami.Theme.textColor, 0.45)
                    selectionColor: Kirigami.Theme.highlightColor
                    selectedTextColor: Kirigami.Theme.highlightedTextColor
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.76)
                    topPadding: Kirigami.Units.smallSpacing * 2
                    leftPadding: 0
                    placeholderText: i18n("What should it do?")
                    onTextChanged: newSession.problem = ""
                }
            }
        }

        // ── Go ──────────────────────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            Text {
                Layout.fillWidth: true
                text: newSession.problem !== "" ? newSession.problem
                    : newSession.ready ? "" : i18n("It needs someone to call, a folder and something to do.")
                color: newSession.problem !== "" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                opacity: newSession.problem !== "" ? 1 : 0.55
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                wrapMode: Text.Wrap
            }
            Rectangle {
                id: go
                implicitWidth: goText.implicitWidth + Kirigami.Units.gridUnit * 2.4
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 2.2)
                radius: 8
                opacity: newSession.ready ? 1 : 0.4
                scale: goTap.pressed && newSession.ready ? 0.96 : 1
                Behavior on scale { NumberAnimation { duration: 80 } }
                border.width: 1.5
                border.color: "#fff2b8"
                gradient: Gradient {
                    GradientStop { position: 0; color: goHover.hovered && newSession.ready ? "#ffe07a" : "#f7d060" }
                    GradientStop { position: 0.55; color: "#d9a02a" }
                    GradientStop { position: 1; color: "#b97c0a" }
                }
                Text {
                    id: goText
                    anchors.centerIn: parent
                    text: i18n("Summon")
                    color: "#2a1c00"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.82)
                    font.weight: Font.Bold
                }
                HoverHandler { id: goHover; cursorShape: newSession.ready ? Qt.PointingHandCursor : Qt.ArrowCursor }
                TapHandler { id: goTap; onTapped: if (newSession.ready) newSession.launch() }
                Accessible.role: Accessible.Button
                Accessible.name: goText.text
            }
        }
    }
}
