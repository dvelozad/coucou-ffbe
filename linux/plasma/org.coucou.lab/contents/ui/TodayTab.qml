// The island's other views, for a researcher's day: what is playing, the
// agenda, cluster jobs, deadlines and GitHub. Calendar, jobs and deadlines are
// Mission Control's; GitHub is the `gh` CLI; media is KDE's own MPRIS.

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.private.mpris as Mpris
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

PlasmaComponents.ScrollView {
    id: tab

    property var state_: null
    property var github: []
    property string githubError: ""

    readonly property var player: media.currentPlayer
    readonly property var days: Lab.agendaDays(state_ ? state_.agenda : [], new Date(), 6)
    readonly property var deadlines: Lab.sortDeadlines(state_ ? state_.deadlines : [])
    readonly property var clusters: (state_ && state_.jobs) ? state_.jobs : []

    contentWidth: availableWidth

    Mpris.Mpris2Model { id: media }

    // A line of someone else's text: titles and event names stay plain.
    component Line: PlasmaComponents.Label {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Note: Line {
        font: Kirigami.Theme.smallFont
        opacity: 0.6
    }

    ColumnLayout {
        width: tab.availableWidth
        spacing: Kirigami.Units.smallSpacing

        // ── Now playing ─────────────────────────────────────────────────────
        RowLayout {
            Layout.fillWidth: true
            visible: tab.player !== null && String(tab.player.track || "") !== ""
            spacing: Kirigami.Units.largeSpacing

            Image {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                Layout.preferredHeight: Layout.preferredWidth
                visible: status === Image.Ready
                source: tab.player ? String(tab.player.artUrl || "") : ""
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Line { text: tab.player ? String(tab.player.track || "") : ""; font.weight: Font.DemiBold }
                Note { text: tab.player ? [tab.player.artist, tab.player.identity].filter(x => !!x).join("  ·  ") : "" }
            }
            PlasmaComponents.ToolButton {
                icon.name: "media-skip-backward"
                enabled: tab.player !== null && tab.player.canGoPrevious
                onClicked: tab.player.Previous()
            }
            PlasmaComponents.ToolButton {
                icon.name: tab.player && tab.player.playbackStatus === Mpris.PlaybackStatus.Playing
                    ? "media-playback-pause" : "media-playback-start"
                onClicked: tab.player.PlayPause()
            }
            PlasmaComponents.ToolButton {
                icon.name: "media-skip-forward"
                enabled: tab.player !== null && tab.player.canGoNext
                onClicked: tab.player.Next()
            }
        }

        // ── Agenda ──────────────────────────────────────────────────────────
        PlasmaExtras.ListSectionHeader { Layout.fillWidth: true; text: i18n("Agenda") }
        Note { visible: tab.days.length === 0; text: tab.state_ ? i18n("Nothing coming up") : i18n("Loading…") }
        Repeater {
            model: tab.days
            delegate: ColumnLayout {
                id: day
                required property var modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing
                PlasmaExtras.Heading { level: 5; text: day.modelData.label; opacity: 0.75 }
                Repeater {
                    model: day.modelData.events
                    delegate: RowLayout {
                        id: appointment
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.largeSpacing
                        PlasmaComponents.Label {
                            Layout.alignment: Qt.AlignTop
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                            text: appointment.modelData.all_day ? i18n("all day") : String(appointment.modelData.start || "")
                            font.family: "monospace"
                            opacity: 0.75
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Line { text: String(appointment.modelData.title || "") }
                            Note { visible: text !== ""; text: String(appointment.modelData.location || "") }
                        }
                    }
                }
            }
        }

        // ── Cluster jobs ────────────────────────────────────────────────────
        PlasmaExtras.ListSectionHeader { Layout.fillWidth: true; visible: tab.clusters.length > 0; text: i18n("Cluster jobs") }
        Repeater {
            model: tab.clusters
            delegate: RowLayout {
                id: cluster
                required property var modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Line { text: String(cluster.modelData.cluster) }
                PlasmaComponents.Label {
                    visible: !cluster.modelData.ok
                    text: i18n("not reachable")
                    opacity: 0.6
                }
                PlasmaComponents.Label {
                    visible: !!cluster.modelData.ok
                    text: i18n("%1 running", cluster.modelData.running)
                    color: cluster.modelData.running > 0 ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.disabledTextColor
                }
                PlasmaComponents.Label {
                    visible: !!cluster.modelData.ok
                    text: i18n("%1 pending", cluster.modelData.pending)
                    opacity: 0.75
                }
                PlasmaComponents.Label {
                    visible: !!cluster.modelData.ok && cluster.modelData.failed > 0
                    text: i18n("%1 failed", cluster.modelData.failed)
                    color: Kirigami.Theme.negativeTextColor
                }
            }
        }

        // ── Deadlines ───────────────────────────────────────────────────────
        PlasmaExtras.ListSectionHeader { Layout.fillWidth: true; visible: tab.deadlines.length > 0; text: i18n("Deadlines") }
        Repeater {
            model: tab.deadlines
            delegate: RowLayout {
                id: deadline
                required property var modelData
                Layout.fillWidth: true
                Line { text: deadline.modelData.title + (deadline.modelData.project ? "  ·  " + deadline.modelData.project : "") }
                PlasmaComponents.Label {
                    text: Lab.dueLabel(deadline.modelData.days_left)
                    color: deadline.modelData.days_left < 0 ? Kirigami.Theme.negativeTextColor
                         : deadline.modelData.days_left <= 3 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
                }
            }
        }

        // ── GitHub ──────────────────────────────────────────────────────────
        PlasmaExtras.ListSectionHeader { Layout.fillWidth: true; text: "GitHub" }
        Note {
            visible: tab.github.length === 0
            text: tab.githubError !== "" ? tab.githubError : i18n("No new notifications")
        }
        Repeater {
            model: tab.github
            delegate: PlasmaComponents.ItemDelegate {
                id: note
                required property var modelData
                Layout.fillWidth: true
                onClicked: Qt.openUrlExternally(Lab.githubUrl(note.modelData))
                contentItem: ColumnLayout {
                    spacing: 0
                    Line { text: String(note.modelData.title || "") }
                    Note { text: note.modelData.repo + "  ·  " + String(note.modelData.reason).replace(/_/g, " ") }
                }
            }
        }
    }
}
