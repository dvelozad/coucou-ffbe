// The mailbox, triaged instead of listed: who matters to you first (Mission
// Control's own highlight list), then everyone else, with newsletters folded
// away. Account chips and an unread switch narrow it; a click opens a card.
//
// Every string from a message is someone else's text, so all of it is rendered
// as plain text.

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

ColumnLayout {
    id: tab

    property var messages: []
    property var highlights: []
    property string dashboard: ""

    property string account: ""
    property bool unreadOnly: false
    property bool showBulk: false
    property var openId: null

    readonly property var accounts: Lab.mailAccounts(messages)
    readonly property var sections: Lab.mailSections(messages, highlights, { account: account, unreadOnly: unreadOnly })

    // Highlight tones, mapped onto roles the colour scheme defines.
    function toneColor(tone) {
        if (tone === "violet") return Kirigami.Theme.visitedLinkColor;
        if (tone === "green") return Kirigami.Theme.positiveTextColor;
        if (tone === "amber") return Kirigami.Theme.neutralTextColor;
        if (tone === "red") return Kirigami.Theme.negativeTextColor;
        if (tone === "blue") return Kirigami.Theme.highlightColor;
        return Kirigami.Theme.disabledTextColor;
    }

    function sectionTitle(key) {
        return key === "priority" ? i18n("Priority") : key === "others" ? i18n("Everyone else") : i18n("Newsletters and automated");
    }

    spacing: Kirigami.Units.smallSpacing

    Flow {
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        PlasmaComponents.Button {
            text: i18n("All")
            checkable: true
            checked: tab.account === ""
            onClicked: tab.account = ""
        }
        Repeater {
            model: tab.accounts
            delegate: PlasmaComponents.Button {
                required property var modelData
                text: Lab.accountLabel(modelData.id) + (modelData.unread > 0 ? "  " + modelData.unread : "")
                checkable: true
                checked: tab.account === modelData.id
                onClicked: tab.account = modelData.id
            }
        }
        PlasmaComponents.CheckBox {
            text: i18n("Unread only")
            checked: tab.unreadOnly
            onToggled: tab.unreadOnly = checked
        }
    }

    PlasmaComponents.ScrollView {
        id: scroller
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth

        ColumnLayout {
            width: scroller.availableWidth
            spacing: Kirigami.Units.smallSpacing

            PlasmaExtras.PlaceholderMessage {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.gridUnit * 3
                visible: tab.sections.length === 0
                iconName: "mail-mark-read"
                text: tab.messages.length === 0 ? i18n("No mail yet") : i18n("All caught up")
            }

            Repeater {
                model: tab.sections
                delegate: ColumnLayout {
                    id: section
                    required property var modelData
                    readonly property bool folded: modelData.key === "bulk" && !tab.showBulk
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        PlasmaExtras.Heading {
                            level: 5
                            text: tab.sectionTitle(section.modelData.key)
                            opacity: 0.75
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: section.modelData.unread > 0 ? i18n("%1 new", section.modelData.unread) : ""
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.highlightColor
                        }
                        PlasmaComponents.ToolButton {
                            visible: section.modelData.key === "bulk"
                            icon.name: tab.showBulk ? "arrow-up" : "arrow-down"
                            text: tab.showBulk ? i18n("Hide") : i18n("Show %1", section.modelData.items.length)
                            onClicked: tab.showBulk = !tab.showBulk
                        }
                    }

                    Repeater {
                        model: section.folded ? [] : section.modelData.items
                        delegate: Rectangle {
                            id: card
                            required property var modelData
                            readonly property bool open: tab.openId === modelData.id
                            readonly property color tone: tab.toneColor(Lab.highlightTone(modelData.from, tab.highlights))

                            Layout.fillWidth: true
                            implicitHeight: content.implicitHeight + Kirigami.Units.largeSpacing
                            radius: Kirigami.Units.smallSpacing * 2
                            color: Qt.alpha(Kirigami.Theme.textColor, hover.hovered || open ? 0.1 : modelData.is_read ? 0.025 : 0.06)

                            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                            TapHandler { onTapped: tab.openId = card.open ? null : card.modelData.id }

                            RowLayout {
                                id: content
                                anchors {
                                    left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter
                                    margins: Kirigami.Units.largeSpacing
                                }
                                spacing: Kirigami.Units.largeSpacing

                                Rectangle {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                                    Layout.preferredHeight: Layout.preferredWidth
                                    radius: width / 2
                                    color: Qt.alpha(card.tone, 0.28)
                                    border.color: Qt.alpha(card.tone, 0.8)
                                    PlasmaComponents.Label {
                                        anchors.centerIn: parent
                                        text: Lab.senderLabel(card.modelData.from).charAt(0)
                                        textFormat: Text.PlainText
                                        font.weight: Font.Bold
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0

                                    RowLayout {
                                        Layout.fillWidth: true
                                        PlasmaComponents.Label {
                                            Layout.fillWidth: true
                                            text: Lab.senderLabel(card.modelData.from)
                                            textFormat: Text.PlainText
                                            elide: Text.ElideRight
                                            font.weight: card.modelData.is_read ? Font.Normal : Font.Bold
                                        }
                                        Kirigami.Icon {
                                            visible: !!card.modelData.has_attach
                                            source: "mail-attachment"
                                            Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                            Layout.preferredHeight: Kirigami.Units.iconSizes.small
                                            opacity: 0.6
                                        }
                                        PlasmaComponents.Label {
                                            text: Lab.whenLabel(card.modelData.date, new Date())
                                            font: Kirigami.Theme.smallFont
                                            opacity: 0.6
                                        }
                                        Rectangle {
                                            visible: !card.modelData.is_read
                                            Layout.preferredWidth: Kirigami.Units.smallSpacing * 2
                                            Layout.preferredHeight: Layout.preferredWidth
                                            radius: width / 2
                                            color: Kirigami.Theme.highlightColor
                                        }
                                    }
                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: card.modelData.subject
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        wrapMode: card.open ? Text.Wrap : Text.NoWrap
                                        maximumLineCount: card.open ? 3 : 1
                                    }
                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: String(card.modelData.snippet || "").replace(/\s+/g, " ")
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        wrapMode: card.open ? Text.Wrap : Text.NoWrap
                                        maximumLineCount: card.open ? 8 : 1
                                        font: Kirigami.Theme.smallFont
                                        opacity: 0.6
                                    }
                                    RowLayout {
                                        Layout.fillWidth: true
                                        Layout.topMargin: Kirigami.Units.smallSpacing
                                        visible: card.open
                                        PlasmaComponents.Label {
                                            Layout.fillWidth: true
                                            text: card.modelData.from + " · " + Lab.accountLabel(card.modelData.account)
                                            textFormat: Text.PlainText
                                            elide: Text.ElideMiddle
                                            font: Kirigami.Theme.smallFont
                                            opacity: 0.55
                                        }
                                        PlasmaComponents.Button {
                                            icon.name: "internet-mail"
                                            text: i18n("Open in dashboard")
                                            onClicked: Qt.openUrlExternally(tab.dashboard)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
