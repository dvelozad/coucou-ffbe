// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// A small message band: information, a warning or an error, with at most one
// action. Kirigami's InlineMessage is deliberately not used: inside a
// ColumnLayout it fights its own height binding (observed in a hex-missing
// probe as "Binding loop detected for property implicitHeight").
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Rectangle {
    id: notice

    // info | warning | error
    property string kind: "info"
    property string text: ""
    property string actionText: ""

    signal actionTriggered()

    readonly property color accent: kind === "error" ? Kirigami.Theme.negativeTextColor
                                  : kind === "warning" ? Kirigami.Theme.neutralTextColor
                                  : Kirigami.Theme.positiveTextColor

    implicitHeight: row.implicitHeight + Kirigami.Units.smallSpacing * 2
    radius: Kirigami.Units.smallSpacing
    color: Kirigami.Theme.alternateBackgroundColor
    border.width: 1
    border.color: accent

    RowLayout {
        id: row
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Icon {
            source: notice.kind === "error" ? "dialog-error"
                  : notice.kind === "warning" ? "dialog-warning" : "dialog-information"
            color: notice.accent
            implicitWidth: Kirigami.Units.iconSizes.smallMedium
            implicitHeight: implicitWidth
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: notice.text
            wrapMode: Text.Wrap
        }
        PlasmaComponents.Button {
            visible: notice.actionText !== ""
            text: notice.actionText
            onClicked: notice.actionTriggered()
        }
    }
}
