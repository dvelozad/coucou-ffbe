// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Chat and Drop are Phase 3. The header keeps them so the popup already has the
// original island's shape, and this page says so plainly instead of pretending.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: placeholder

    property string title: ""
    property string iconName: ""

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - Kirigami.Units.gridUnit * 2, Kirigami.Units.gridUnit * 20)
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            source: placeholder.iconName
            implicitWidth: Kirigami.Units.iconSizes.huge
            implicitHeight: Kirigami.Units.iconSizes.huge
            opacity: 0.5
        }
        Kirigami.Heading {
            Layout.alignment: Qt.AlignHCenter
            level: 2
            text: placeholder.title
        }
        Kirigami.Heading {
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: true
            level: 4
            text: i18n("Phase 3")
            opacity: 0.7
            horizontalAlignment: Text.AlignHCenter
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: i18n("This page comes with the chat and drop work in Phase 3.")
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignHCenter
            opacity: 0.7
        }
    }
}
