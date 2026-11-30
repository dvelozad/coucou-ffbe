// The mail that matters, on the Home tab: priority senders first, then the
// newest others. The Mail tab has the rest. Message text is plain text.

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

ColumnLayout {
    id: glance

    property var messages: []
    property var highlights: []
    property int limit: 4
    signal openAll()

    readonly property var items: Lab.mailGlance(messages, highlights, limit)

    spacing: 0

    PlasmaComponents.Label {
        visible: glance.items.length === 0
        text: glance.messages.length === 0 ? i18n("No mail yet") : i18n("All caught up")
        opacity: 0.6
    }

    Repeater {
        model: glance.items
        delegate: PlasmaComponents.ItemDelegate {
            id: row
            required property var modelData
            Layout.fillWidth: true
            onClicked: glance.openAll()
            contentItem: ColumnLayout {
                spacing: 0
                RowLayout {
                    Layout.fillWidth: true
                    Rectangle {
                        visible: !row.modelData.is_read
                        Layout.preferredWidth: Kirigami.Units.smallSpacing * 1.5
                        Layout.preferredHeight: Layout.preferredWidth
                        radius: width / 2
                        color: Kirigami.Theme.highlightColor
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        text: Lab.senderLabel(row.modelData.from)
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        font.weight: row.modelData.is_read ? Font.Normal : Font.Bold
                    }
                    PlasmaComponents.Label {
                        text: Lab.whenLabel(row.modelData.date, new Date())
                        font: Kirigami.Theme.smallFont
                        opacity: 0.6
                    }
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: row.modelData.subject
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font: Kirigami.Theme.smallFont
                    opacity: 0.7
                }
            }
        }
    }
}
