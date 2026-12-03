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

Item {
    id: newSession

    property var daemon: null

    signal back()
    signal launched()

    property int harnessIndex: 0
    property int machineIndex: 0
    property int workspaceIndex: 0
    property int projectIndex: 0
    property string problem: ""

    readonly property var harnesses: daemon !== null && daemon.harnesses ? daemon.harnesses : []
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

    onMachineIndexChanged: newSession.workspaceIndex = 0

    Component.onCompleted: {
        if (newSession.daemon !== null) {
            newSession.daemon.loadHarnesses();
            if (newSession.projects.length > 0 && cwdField.text === "")
                cwdField.text = String(newSession.projects[0].folders && newSession.projects[0].folders.length
                                       ? newSession.projects[0].folders[0] : "");
        }
    }

    Connections {
        target: newSession.daemon
        function onLaunched(session) { newSession.launched() }
        function onLaunchFailed(message) { newSession.problem = message }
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
                onClicked: newSession.back()
            }
            PlasmaComponents.Label {
                Layout.fillWidth: true
                text: i18n("New session")
                font.bold: true
            }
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
                    text: i18n("Harness")
                    font.bold: true
                }
                PlasmaComponents.ComboBox {
                    id: harnessBox
                    Layout.fillWidth: true
                    model: newSession.harnesses.map(function (h) {
                        return String(h.label || h.id || "");
                    })
                    currentIndex: newSession.harnessIndex
                    onActivated: function (index) { newSession.harnessIndex = index }
                }

                PlasmaComponents.Label {
                    text: i18n("Machine")
                    font.bold: true
                }
                PlasmaComponents.ComboBox {
                    id: machineBox
                    Layout.fillWidth: true
                    model: newSession.machines.map(function (m) {
                        return String(m.label || m.id || "") + (m.reachable === false ? " · " + i18n("unreachable") : "");
                    })
                    currentIndex: newSession.machineIndex
                    onActivated: function (index) { newSession.machineIndex = index }
                }

                PlasmaComponents.Label {
                    text: i18n("Workspace")
                    font.bold: true
                }
                PlasmaComponents.ComboBox {
                    id: workspaceBox
                    Layout.fillWidth: true
                    model: [i18n("No workspace")].concat(newSession.workspaces.map(function (w) {
                        return String(w.label || w.id || "");
                    }))
                    currentIndex: newSession.workspaceIndex
                    onActivated: function (index) { newSession.workspaceIndex = index }
                }

                PlasmaComponents.Label {
                    text: i18n("Project")
                    font.bold: true
                }
                PlasmaComponents.ComboBox {
                    id: projectBox
                    Layout.fillWidth: true
                    model: [i18n("No project")].concat(newSession.projects.map(function (p) {
                        return String(p.label || p.id || "");
                    }))
                    currentIndex: newSession.projectIndex
                    onActivated: function (index) {
                        newSession.projectIndex = index;
                        if (index > 0) {
                            const project = newSession.projects[index - 1];
                            if (project && project.folders && project.folders.length > 0)
                                cwdField.text = String(project.folders[0]);
                        }
                    }
                }

                PlasmaComponents.Label {
                    text: i18n("Folder")
                    font.bold: true
                }
                PlasmaComponents.TextField {
                    id: cwdField
                    Layout.fillWidth: true
                    placeholderText: "/home/…/project"
                    onTextChanged: newSession.problem = ""
                }

                PlasmaComponents.Label {
                    text: i18n("Prompt")
                    font.bold: true
                }
                PlasmaComponents.TextArea {
                    id: promptField
                    Layout.fillWidth: true
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 4
                    wrapMode: TextEdit.Wrap
                    placeholderText: i18n("What should the agent do?")
                    onTextChanged: newSession.problem = ""
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        visible: newSession.problem !== ""
                        text: newSession.problem
                        color: Kirigami.Theme.negativeTextColor
                        wrapMode: Text.Wrap
                    }
                    PlasmaComponents.Button {
                        text: i18n("Launch")
                        icon.name: "system-run"
                        enabled: newSession.daemon !== null && newSession.daemon.registered
                                 && Logic.launchRequest(newSession.form()) !== ""
                        onClicked: newSession.launch()
                    }
                }

                Item { Layout.preferredHeight: Kirigami.Units.smallSpacing }
            }
        }
    }
}
