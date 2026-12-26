// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// New session: a form. Pick a harness from the registry (and its model), a
// machine, a workspace, a project folder and a prompt; Start asks the daemon to
// open it in a new herdr pane. Every input has its label above it.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/logic.js" as Logic
import "../code/chat.js" as Chat

Item {
    id: newSession

    property var daemon: null
    // The form draws no companion and nothing on it moves; main.qml still sets these.
    property var units: null
    property string companionDir: ""
    property string animationLevel: "full"
    property bool playing: true
    // As tall as its form.
    readonly property real wantedHeight: form_.implicitHeight + Kirigami.Units.largeSpacing * 2

    // The spacing scale: 4, 8, 12, 16.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.72)
    // Two columns where there is room for them, one in a narrow drawer.
    readonly property bool wide: newSession.width >= Kirigami.Units.gridUnit * 32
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

    // What still keeps Start from working, in words; "" when nothing does.
    readonly property string missing: {
        if (newSession.daemon === null || !newSession.daemon.registered)
            return i18n("Coucou is not running.");
        if (newSession.idAt(newSession.harnesses, newSession.harnessIndex) === "")
            return i18n("Choose a harness.");
        if (newSession.idAt(newSession.machines, newSession.machineIndex) === "")
            return i18n("Choose a machine.");
        if (cwdField.text === "")
            return i18n("Enter the folder it works in.");
        if (cwdField.text.charAt(0) !== "/")
            return i18n("The folder must be a full path, starting with /.");
        if (promptField.text.trim() === "")
            return i18n("Write a prompt.");
        return "";
    }

    // One of a few choices: a plain surface, with the highlight line around
    // the chosen one. One that cannot be used is dimmed and says why.
    component Choice: Surface {
        id: choice
        property string label: ""
        property string note: ""
        property bool on: false
        property bool usable: true
        signal picked()
        selected: choice.on
        hot: choiceHover.hovered && choice.usable
        color: choice.on ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.highlightColor, 0.2))
             : choice.hot ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.textColor, 0.06))
             : Kirigami.Theme.backgroundColor
        width: Math.min(Math.ceil(choiceRow.implicitWidth) + newSession.s3 * 2,
                        parent ? parent.width : Number.POSITIVE_INFINITY)
        height: Math.round(Kirigami.Units.gridUnit * 1.75)
        opacity: choice.usable ? 1 : 0.5

        RowLayout {
            id: choiceRow
            anchors.fill: parent
            anchors.leftMargin: newSession.s3
            anchors.rightMargin: newSession.s3
            spacing: newSession.s2
            Text {
                Layout.fillWidth: true
                text: choice.label
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                font: Kirigami.Theme.defaultFont
                elide: Text.ElideRight
            }
            Text {
                visible: choice.note !== ""
                text: choice.note
                color: Kirigami.Theme.textColor
                opacity: 0.6
                font: Kirigami.Theme.smallFont
            }
        }
        HoverHandler { id: choiceHover; cursorShape: choice.usable ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { onTapped: if (choice.usable) choice.picked() }
        Accessible.role: Accessible.RadioButton
        Accessible.name: choice.note !== "" ? i18n("%1, %2", choice.label, choice.note) : choice.label
        Accessible.checked: choice.on
    }

    // The label above an input.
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
        contentHeight: form_.implicitHeight
        PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

        ColumnLayout {
            id: form_
            width: scroller.availableWidth
            spacing: newSession.s3

            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("New session")
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            // ── Which agent, and with which model ───────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                spacing: newSession.s1

                FieldLabel { text: i18n("Harness") }
                Flow {
                    Layout.fillWidth: true
                    spacing: newSession.s1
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
            }

            // The model, where the harness takes one: a few names, or any
            // other typed in.
            GridLayout {
                Layout.fillWidth: true
                visible: newSession.takesModel
                columns: newSession.wide ? 2 : 1
                columnSpacing: newSession.s4
                rowSpacing: newSession.s3

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    spacing: newSession.s1

                    FieldLabel { text: i18n("Model") }
                    Flow {
                        Layout.fillWidth: true
                        spacing: newSession.s1
                        Repeater {
                            model: Chat.modelChoices(newSession.kind)
                            Choice {
                                required property string modelData
                                label: modelData === "" ? i18n("Its default") : modelData
                                on: newSession.model === modelData && modelField.text === ""
                                onPicked: { modelField.text = ""; newSession.model = modelData; }
                            }
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    spacing: newSession.s1

                    FieldLabel { text: i18n("Another model, by its name") }
                    PlasmaComponents.TextField {
                        id: modelField
                        Layout.fillWidth: true
                        font.family: "monospace"
                        font.pixelSize: newSession.monoSize
                        onTextEdited: newSession.model = text.trim()
                    }
                }
            }

            // ── Where it runs ───────────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                spacing: newSession.s1

                FieldLabel { text: i18n("Machine") }
                Flow {
                    Layout.fillWidth: true
                    spacing: newSession.s1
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
            }

            // The herdr space it opens in, and the project it belongs to: there
            // can be many of either, so each is a list to pick from.
            GridLayout {
                Layout.fillWidth: true
                visible: newSession.workspaces.length > 0 || newSession.projects.length > 0
                columns: newSession.wide ? 2 : 1
                columnSpacing: newSession.s4
                rowSpacing: newSession.s3

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    visible: newSession.workspaces.length > 0
                    spacing: newSession.s1

                    FieldLabel { text: i18n("Space") }
                    PlasmaComponents.ComboBox {
                        id: spaceBox
                        Layout.fillWidth: true
                        // The first row is "none chosen": a new space.
                        model: [i18n("A new one")].concat(newSession.workspaces.map(
                            function (w) { return String(w.label || w.id); }))
                        function sync() {
                            const want = Math.max(0, Math.min(newSession.workspaceIndex + 1, count - 1));
                            if (currentIndex !== want)
                                currentIndex = want;
                        }
                        onActivated: function (index) { newSession.workspaceIndex = index - 1 }
                        onCountChanged: sync()
                        onModelChanged: sync()
                        Component.onCompleted: sync()
                        Connections {
                            target: newSession
                            function onWorkspaceIndexChanged() { spaceBox.sync() }
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    visible: newSession.projects.length > 0
                    spacing: newSession.s1

                    FieldLabel { text: i18n("Project") }
                    PlasmaComponents.ComboBox {
                        id: projectBox
                        Layout.fillWidth: true
                        // The first row is "none chosen".
                        model: [i18n("None")].concat(newSession.projects.map(
                            function (p) { return String(p.label || p.id); }))
                        function sync() {
                            const want = Math.max(0, Math.min(newSession.projectIndex + 1, count - 1));
                            if (currentIndex !== want)
                                currentIndex = want;
                        }
                        // A project fills the folder in, as long as none was typed.
                        onActivated: function (index) { newSession.pickProject(index - 1) }
                        onCountChanged: sync()
                        onModelChanged: sync()
                        Component.onCompleted: sync()
                        Connections {
                            target: newSession
                            function onProjectIndexChanged() { projectBox.sync() }
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: newSession.s1

                FieldLabel { text: i18n("Folder it works in") }
                PlasmaComponents.TextField {
                    id: cwdField
                    Layout.fillWidth: true
                    font.family: "monospace"
                    font.pixelSize: newSession.monoSize
                    onTextEdited: { newSession.folderFromProject = false; newSession.problem = ""; }
                }
            }

            // ── What it should do ───────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                spacing: newSession.s1

                FieldLabel { text: i18n("Prompt") }
                PlasmaComponents.ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(Math.max(promptField.contentHeight + promptField.topPadding
                                                              + promptField.bottomPadding,
                                                              Kirigami.Units.gridUnit * 5),
                                                     Kirigami.Units.gridUnit * 11)
                    PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

                    PlasmaComponents.TextArea {
                        id: promptField
                        wrapMode: TextEdit.Wrap
                        Accessible.name: i18n("Prompt")
                        onTextChanged: newSession.problem = ""
                    }
                }
            }

            // ── Start ───────────────────────────────────────────────────────
            // What went wrong, or what is still missing, or what Start will do.
            Text {
                Layout.fillWidth: true
                text: {
                    if (newSession.problem !== "")
                        return newSession.problem;
                    if (!newSession.ready)
                        return newSession.missing;
                    const who = newSession.labelAt(newSession.harnesses, newSession.harnessIndex, i18n("an agent"));
                    const where = newSession.labelAt(newSession.machines, newSession.machineIndex, i18n("this computer"));
                    return newSession.workspaceIndex >= 0
                        ? i18n("%1 on %2, in %3", who, where,
                               newSession.labelAt(newSession.workspaces, newSession.workspaceIndex, ""))
                        : i18n("%1 on %2", who, where);
                }
                textFormat: Text.PlainText
                color: newSession.problem !== "" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                opacity: newSession.problem !== "" ? 1 : 0.65
                font: newSession.problem !== "" ? Kirigami.Theme.defaultFont : Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: newSession.s2

                CardButton {
                    id: go
                    text: i18n("Start")
                    kind: "primary"
                    enabled: newSession.ready
                    onTapped: if (newSession.ready) newSession.launch()
                    Accessible.role: Accessible.Button
                    Accessible.name: go.text
                }
                Item { Layout.fillWidth: true }
            }
        }
    }
}
