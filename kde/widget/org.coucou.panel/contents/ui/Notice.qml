// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// A small message band: information, a warning or an error, with at most one
// action. A solid ground, one thin line in the kind's colour, the words in the
// text colour. Kirigami's InlineMessage is deliberately not used: inside a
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

    // Information is said in the text colour; only a warning and an error
    // take a colour of their own.
    readonly property color accent: kind === "error" ? Kirigami.Theme.negativeTextColor
                                  : kind === "warning" ? Kirigami.Theme.neutralTextColor
                                  : Kirigami.Theme.textColor

    implicitHeight: row.implicitHeight + Kirigami.Units.smallSpacing * 4
    radius: 6
    color: Kirigami.Theme.backgroundColor
    border.width: 1
    border.color: Qt.alpha(notice.accent, notice.kind === "info" ? 0.2 : 0.5)

    RowLayout {
        id: row
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.smallSpacing * 2
        spacing: Kirigami.Units.smallSpacing * 2

        Kirigami.Icon {
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: 2
            source: notice.kind === "error" ? "dialog-error"
                  : notice.kind === "warning" ? "dialog-warning" : "dialog-information"
            color: notice.accent
            implicitWidth: Kirigami.Units.iconSizes.small
            implicitHeight: implicitWidth
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            text: notice.text
            // Often a service's own sentence: words, never markup.
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        PlasmaComponents.Button {
            Layout.alignment: Qt.AlignVCenter
            visible: notice.actionText !== ""
            text: notice.actionText
            onClicked: notice.actionTriggered()
        }
    }
}
