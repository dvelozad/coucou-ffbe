// Plan usage on Home: one compact gauge per plan the daemon reports.
//
// Each plan is its short label and one thin bar per usage window, with the
// percentage and, when the provider knows it, when the window resets. The bar
// takes the desktop's warning colour from 75 % and its error colour from 90 %;
// a plan whose numbers are old is dimmed and says "as of 20 min ago". The daemon already leaves out plans it cannot read, so an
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
    // Packs the plans against the right edge (a toolbar's far end).
    property bool rightAligned: false
    readonly property var rows: Usage.views(gauge.plans, gauge.nowMs)

    // How wide the plans are on one line, for a host that has to decide
    // whether they fit beside something else.
    readonly property real naturalWidth: {
        let w = 0;
        for (let i = 0; i < plans_.count; i++) {
            const item = plans_.itemAt(i);
            if (item)
                w += item.implicitWidth + (i > 0 ? content.spacing : 0);
        }
        return w;
    }

    visible: gauge.rows.length > 0
    implicitWidth: gauge.naturalWidth
    implicitHeight: gauge.visible ? content.implicitHeight : 0

    // A new snapshot is a new reading: the two sentences move to now with it.
    onPlansChanged: gauge.nowMs = Date.now()

    Timer {
        interval: 60000
        repeat: true
        running: gauge.visible && gauge.plans.length > 0
        onTriggered: gauge.nowMs = Date.now()
    }

    // Wraps when the plans do not fit on one line.
    Flow {
        id: content
        width: gauge.width > 0 ? gauge.width : implicitWidth
        spacing: Kirigami.Units.largeSpacing * 2
        layoutDirection: gauge.rightAligned ? Qt.RightToLeft : Qt.LeftToRight

        Repeater {
            id: plans_
            model: gauge.rows

            Row {
                id: plan
                required property var modelData
                spacing: Kirigami.Units.smallSpacing * 2
                opacity: plan.modelData.stale ? 0.6 : 1

                Text {
                    text: String(plan.modelData.label)
                    color: Kirigami.Theme.textColor
                    opacity: 0.65
                    font: Kirigami.Theme.smallFont
                    anchors.verticalCenter: parent.verticalCenter
                }

                Repeater {
                    model: plan.modelData.windows

                    Row {
                        id: windowRow
                        required property var modelData
                        spacing: Kirigami.Units.smallSpacing
                        anchors.verticalCenter: parent.verticalCenter

                        Text {
                            text: String(windowRow.modelData.label)
                            color: Kirigami.Theme.textColor
                            opacity: 0.65
                            font: Kirigami.Theme.smallFont
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Rectangle {
                            id: track
                            width: Math.round(Kirigami.Units.gridUnit * 2.75)
                            height: 4
                            radius: 2
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
                            anchors.verticalCenter: parent.verticalCenter
                            // The one filled part, at the width the percentage says.
                            Rectangle {
                                width: Math.round(track.width * Number(windowRow.modelData.fraction))
                                height: parent.height
                                radius: parent.radius
                                color: windowRow.modelData.tone === "bad" ? Kirigami.Theme.negativeTextColor
                                     : windowRow.modelData.tone === "warn" ? Kirigami.Theme.neutralTextColor
                                     : Qt.alpha(Kirigami.Theme.textColor, 0.7)
                            }
                        }
                        Text {
                            text: String(windowRow.modelData.percent)
                            color: Kirigami.Theme.textColor
                            font.family: "monospace"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.67)
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            visible: String(windowRow.modelData.reset) !== ""
                            text: String(windowRow.modelData.reset)
                            color: Kirigami.Theme.textColor
                            opacity: 0.65
                            font: Kirigami.Theme.smallFont
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }

                Text {
                    visible: plan.modelData.stale
                    text: String(plan.modelData.asOfText)
                    color: Kirigami.Theme.textColor
                    opacity: 0.65
                    font: Kirigami.Theme.smallFont
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }
    }
}
