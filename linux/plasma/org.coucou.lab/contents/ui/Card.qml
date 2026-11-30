// A titled card on the Home tab, drawn with the colour scheme's own tints.

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami

Rectangle {
    id: card

    property string title: ""
    property string actionText: ""
    signal action()
    default property alias content: body.data

    radius: Kirigami.Units.smallSpacing * 2
    color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.1)
    implicitHeight: column.implicitHeight + Kirigami.Units.largeSpacing

    ColumnLayout {
        id: column
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing
            PlasmaExtras.Heading {
                Layout.fillWidth: true
                level: 4
                text: card.title
                elide: Text.ElideRight
            }
            PlasmaComponents.ToolButton {
                visible: card.actionText !== ""
                text: card.actionText
                icon.name: "go-next"
                onClicked: card.action()
            }
        }

        ColumnLayout {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Kirigami.Units.smallSpacing
        }
    }
}
