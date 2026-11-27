// Every feature of the Coucou app, one click away. The island actions need the
// app running; a page also starts it.

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

ColumnLayout {
    id: tab

    property bool appRunning: false
    property string error: ""
    signal run(string kind, string id)

    spacing: Kirigami.Units.smallSpacing

    PlasmaComponents.ScrollView {
        id: scroller
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth

        ColumnLayout {
            width: scroller.availableWidth
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: tab.appRunning ? i18n("Coucou is running")
                                         : i18n("Coucou is not running. A page below starts it; island actions need it first.")
                    wrapMode: Text.Wrap
                    opacity: 0.7
                }
                PlasmaComponents.Button {
                    visible: !tab.appRunning
                    icon.name: "media-playback-start"
                    text: i18n("Start Coucou")
                    onClicked: tab.run("page", "general")
                }
            }

            Repeater {
                model: Lab.TOOL_GROUPS
                delegate: ColumnLayout {
                    id: group
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaExtras.ListSectionHeader {
                        Layout.fillWidth: true
                        text: group.modelData.title
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: 4
                        columnSpacing: Kirigami.Units.smallSpacing
                        rowSpacing: Kirigami.Units.smallSpacing
                        uniformCellWidths: true

                        Repeater {
                            model: group.modelData.items
                            delegate: PlasmaComponents.ToolButton {
                                required property var modelData
                                Layout.fillWidth: true
                                text: modelData.label
                                icon.name: modelData.icon
                                icon.width: Kirigami.Units.iconSizes.medium
                                icon.height: Kirigami.Units.iconSizes.medium
                                display: PlasmaComponents.AbstractButton.TextUnderIcon
                                enabled: modelData.kind === "page" || tab.appRunning
                                onClicked: tab.run(modelData.kind, modelData.id)
                            }
                        }
                    }
                }
            }
        }
    }

    PlasmaComponents.Label {
        Layout.fillWidth: true
        visible: tab.error !== ""
        text: tab.error
        textFormat: Text.PlainText
        color: Kirigami.Theme.negativeTextColor
        wrapMode: Text.Wrap
    }
}
