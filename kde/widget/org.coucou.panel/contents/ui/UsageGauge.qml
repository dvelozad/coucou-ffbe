// Plan usage on Home: one compact gauge per plan the daemon reports.
//
// Each plan is its short label and one thin bar per usage window, with the
// percentage and, when the provider knows it, when the window resets. The tones
// and the type are the session page's status chips (SessionDetail.qml): amber
// from 75 %, red from 90 %, the plan dimmed with "as of 20 min ago" when its
// numbers are old. The daemon already leaves out plans it cannot read, so an
// empty list draws nothing.
pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import "../code/usage.js" as Usage

Item {
    id: gauge

    // [{ id, label, windows: [{ label, usedPct, resetsAt }], source, asOf, stale }]
    // (Daemon.qml's usagePlans, from Usage1.Snapshot).
    property var plans: []
    // The clock behind the two sentences; the timer below moves it once a
    // minute, and only while the gauge is on screen.
    property real nowMs: Date.now()
    readonly property var rows: Usage.views(gauge.plans, gauge.nowMs)

    visible: gauge.rows.length > 0
    implicitWidth: content.implicitWidth
    implicitHeight: gauge.visible ? content.implicitHeight : 0

    // A new snapshot is a new reading: the two sentences move to now with it.
    onPlansChanged: gauge.nowMs = Date.now()

    Timer {
        interval: 60000
        repeat: true
        running: gauge.visible && gauge.plans.length > 0
        onTriggered: gauge.nowMs = Date.now()
    }

    Row {
        id: content
        spacing: Kirigami.Units.largeSpacing

        Repeater {
            model: gauge.rows

            Column {
                id: plan
                required property var modelData
                spacing: Math.round(Kirigami.Units.gridUnit * 0.12)
                opacity: plan.modelData.stale ? 0.6 : 1

                Row {
                    spacing: Kirigami.Units.smallSpacing
                    Text {
                        text: String(plan.modelData.label)
                        color: Kirigami.Theme.textColor
                        opacity: 0.55
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                        font.capitalization: Font.AllUppercase
                        font.weight: Font.DemiBold
                        font.letterSpacing: 0.6
                    }
                    Text {
                        visible: plan.modelData.stale
                        text: String(plan.modelData.asOfText)
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.56)
                    }
                }

                Repeater {
                    model: plan.modelData.windows

                    Row {
                        id: windowRow
                        required property var modelData
                        spacing: Kirigami.Units.smallSpacing

                        Text {
                            text: String(windowRow.modelData.label)
                            color: Kirigami.Theme.textColor
                            opacity: 0.55
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                            font.capitalization: Font.AllUppercase
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Rectangle {
                            id: track
                            width: Math.round(Kirigami.Units.gridUnit * 4)
                            height: Math.max(3, Math.round(Kirigami.Units.gridUnit * 0.18))
                            radius: height / 2
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.14)
                            anchors.verticalCenter: parent.verticalCenter
                            // The one filled part: the chip's tone, at the width
                            // the percentage says.
                            Rectangle {
                                width: Math.round(track.width * Number(windowRow.modelData.fraction))
                                height: parent.height
                                radius: parent.radius
                                color: windowRow.modelData.tone === "bad" ? Kirigami.Theme.negativeTextColor
                                     : windowRow.modelData.tone === "warn" ? "#f5c542"
                                     : Qt.alpha(Kirigami.Theme.textColor, 0.65)
                            }
                        }
                        Text {
                            text: String(windowRow.modelData.percent)
                            color: Kirigami.Theme.textColor
                            font.family: "monospace"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.64)
                            font.weight: Font.DemiBold
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            visible: String(windowRow.modelData.reset) !== ""
                            text: String(windowRow.modelData.reset)
                            color: Kirigami.Theme.textColor
                            opacity: 0.55
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.56)
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }
            }
        }
    }
}
