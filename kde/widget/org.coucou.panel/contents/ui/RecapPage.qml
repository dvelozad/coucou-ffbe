// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Recap: what the agents did, from the daemon's own counts — the five totals,
// one bar per local day, the busiest harnesses/machines/projects, and the
// weekly recap's fixed fact lines. Every word in the facts comes from the
// daemon's templates and is drawn as plain text; nothing here invents a number.
//
// The stats and the week are two different calls (Recap1.Stats and .Week), so
// the page can change range without leaving the week it is reading.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/recap.js" as Recap
import "../code/logic.js" as Logic

Item {
    id: recap

    property var daemon: null

    property string range: "week"
    property var stats: null
    property var week: null
    property int offset: 0
    property string error: ""
    property bool unavailable: false
    property bool loadingStats: false
    property bool loadingWeek: false

    readonly property var rangeChoices: [
        { value: "today", label: i18n("Today") },
        { value: "week", label: i18n("This week") },
        { value: "month", label: i18n("This month") },
        { value: "all", label: i18n("All time") }
    ]
    readonly property var bars: Recap.dayBars(recap.stats ? recap.stats.byDay : [])
    readonly property int barMax: Recap.maxValue(recap.bars, "total")
    readonly property int chartHeight: Math.round(Kirigami.Units.gridUnit * 4)
    readonly property var totals: Recap.totalRows(recap.stats)
    readonly property var harnessRows: Recap.breakdown(recap.stats, "byHarness")
    readonly property var machineRows: Recap.breakdown(recap.stats, "byMachine")
    readonly property var projectRows: Recap.breakdown(recap.stats, "byProject")
    readonly property var facts: Recap.factLines(recap.week)
    readonly property bool hasActivity: Recap.hasActivity(recap.stats)
    readonly property string weekLabel: Recap.weekRange(recap.week)

    readonly property real wantedHeight: Math.max(
        Kirigami.Units.gridUnit * 20,
        Math.min(Kirigami.Units.gridUnit * 44,
                 column.implicitHeight + Kirigami.Units.largeSpacing * 2))

    // Prediction of a bar's two parts, so the sessions segment sits on the red.
    function barTotalHeight(bar) {
        return Recap.barHeight(bar.total, recap.barMax, recap.chartHeight);
    }
    function barErrorHeight(bar) {
        if (!bar.total)
            return 0;
        return Math.round(recap.barTotalHeight(bar) * bar.errors / bar.total);
    }
    function barSessionHeight(bar) {
        return Math.max(0, recap.barTotalHeight(bar) - recap.barErrorHeight(bar));
    }

    function loadStats() {
        recap.loadingStats = true;
        bus.stats(recap.range);
    }

    function loadWeek() {
        recap.loadingWeek = true;
        bus.week(recap.offset);
    }

    function load() {
        recap.error = "";
        recap.unavailable = false;
        recap.loadStats();
        recap.loadWeek();
    }

    function chooseRange(value) {
        const next = String(value || "");
        if (next === recap.range)
            return;
        recap.range = next;
        recap.error = "";
        recap.loadStats();
    }

    function stepWeek(delta) {
        const next = Math.max(0, Math.min(520, recap.offset + Number(delta || 0)));
        if (next === recap.offset)
            return;
        recap.offset = next;
        recap.error = "";
        recap.loadWeek();
    }

    // The two Recap1 reads, in the page rather than Daemon.qml: the page owns
    // this data and no other page asks for it.
    component Bus: QtObject {
        id: bus

        property var daemon: null

        signal statsLoaded(var data)
        signal weekLoaded(var data)
        signal failed(string where, string name, string message)

        function note(fields) {
            console.warn("COUCOU " + JSON.stringify(fields));
        }

        function call(member, args, ok, where) {
            if (bus.daemon === null) {
                bus.failed(where, "Unavailable", "Coucou is not running.");
                return;
            }
            bus.daemon.call("org.coucou.Recap1", member, args || [], ok, function (name, message) {
                bus.note({ ev: "recap_error", where: where, error: String(name || "?") });
                bus.failed(where, name, message);
            });
        }

        function stats(range) {
            bus.call("Stats", [String(range)], function (json) {
                let data = null;
                try { data = JSON.parse(String(json)); } catch (e) { data = null; }
                if (!data || typeof data !== "object") {
                    bus.failed("stats", "Invalid", "Coucou sent a recap this page cannot read.");
                    return;
                }
                bus.note({ ev: "recap_stats", where: "stats",
                           range: String(data.range || ""),
                           days: Array.isArray(data.byDay) ? data.byDay.length : 0 });
                bus.statsLoaded(data);
            }, "stats");
        }

        function week(offset) {
            bus.call("Week", [Math.round(Number(offset) || 0)], function (json) {
                let data = null;
                try { data = JSON.parse(String(json)); } catch (e) { data = null; }
                if (!data || typeof data !== "object") {
                    bus.failed("week", "Invalid", "Coucou sent a recap this page cannot read.");
                    return;
                }
                bus.note({ ev: "recap_week", where: "week",
                           offset: Number(data.offset) || 0,
                           facts: Array.isArray(data.facts) ? data.facts.length : 0 });
                bus.weekLoaded(data);
            }, "week");
        }
    }

    Bus {
        id: bus
        daemon: recap.daemon
    }

    Connections {
        target: bus

        function onStatsLoaded(data) {
            recap.stats = data;
            recap.loadingStats = false;
            recap.unavailable = false;
            recap.error = "";
        }
        function onWeekLoaded(data) {
            recap.week = data;
            recap.offset = Number(data.offset) || 0;
            recap.loadingWeek = false;
            recap.unavailable = false;
        }
        function onFailed(where, name, message) {
            if (where === "stats")
                recap.loadingStats = false;
            else
                recap.loadingWeek = false;
            if (Logic.interfaceMissing(name, message)) {
                recap.unavailable = true;
                recap.error = "";
                recap.note({ ev: "interface", name: "recap", available: false });
                return;
            }
            recap.error = Recap.failureText(name, message);
        }
    }

    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    Component.onCompleted: recap.load()

    // A range pill, as the game's menu choices are.
    component Pill: Rectangle {
        id: pill
        property string label: ""
        property bool on: false
        signal picked()

        implicitWidth: pillText.implicitWidth + Kirigami.Units.largeSpacing * 1.6
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.6)
        radius: height / 2
        color: pill.on ? Qt.alpha("#f5c542", 0.22)
             : pillHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.14)
             : Qt.alpha(Kirigami.Theme.textColor, 0.06)
        border.width: pill.on ? 1.5 : 1
        border.color: pill.on ? "#f5c542" : Qt.alpha(Kirigami.Theme.textColor, 0.16)
        Behavior on color { ColorAnimation { duration: 120 } }

        Text {
            id: pillText
            anchors.centerIn: parent
            text: pill.label
            color: Kirigami.Theme.textColor
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
            font.weight: pill.on ? Font.Bold : Font.Normal
        }
        HoverHandler { id: pillHover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: pill.picked() }
        Accessible.role: Accessible.RadioButton
        Accessible.name: pill.label
        Accessible.checked: pill.on
    }

    // One of the three breakdown lists: a name, its numbers, and a small bar.
    component StatList: ColumnLayout {
        id: list
        property string title: ""
        property var rows: []
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: list.title
            font.bold: true
            textFormat: Text.PlainText
        }
        Repeater {
            model: list.rows
            delegate: ColumnLayout {
                id: stat
                required property var modelData
                Layout.fillWidth: true
                spacing: 1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        text: String(stat.modelData.name)
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                    PlasmaComponents.Label {
                        text: i18np("%1 session", "%1 sessions", Number(stat.modelData.sessions))
                        opacity: 0.7
                        textFormat: Text.PlainText
                    }
                    PlasmaComponents.Label {
                        visible: Number(stat.modelData.errors) > 0
                        text: i18np("%1 error", "%1 errors", Number(stat.modelData.errors))
                        color: Kirigami.Theme.negativeTextColor
                        textFormat: Text.PlainText
                    }
                    PlasmaComponents.Label {
                        text: String(stat.modelData.worked)
                        opacity: 0.55
                        textFormat: Text.PlainText
                    }
                }
                Rectangle {
                    id: track
                    Layout.fillWidth: true
                    Layout.preferredHeight: 3
                    radius: 1.5
                    color: Qt.alpha(Kirigami.Theme.textColor, 0.1)

                    Rectangle {
                        width: Math.round(track.width * Number(stat.modelData.shareOfMax || 0))
                        height: parent.height
                        radius: parent.radius
                        color: "#f5c542"
                    }
                }
            }
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: list.rows.length === 0
            text: i18n("Nothing in this range.")
            opacity: 0.6
            textFormat: Text.PlainText
        }
    }

    Controls.ScrollView {
        anchors.fill: parent
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
        clip: true

        ColumnLayout {
            id: column
            width: parent.width
            spacing: Kirigami.Units.largeSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Recap")
                    font.bold: true
                    font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.2)
                    textFormat: Text.PlainText
                }
                PlasmaComponents.Label {
                    visible: recap.loadingStats || recap.loadingWeek
                    text: i18n("Reading…")
                    opacity: 0.55
                    textFormat: Text.PlainText
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: recap.daemon !== null
                    onClicked: recap.load()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    model: recap.rangeChoices
                    delegate: Pill {
                        required property var modelData
                        label: String(modelData.label)
                        on: recap.range === String(modelData.value)
                        onPicked: recap.chooseRange(String(modelData.value))
                    }
                }
                Item { Layout.fillWidth: true }
            }

            Notice {
                Layout.fillWidth: true
                visible: recap.error !== ""
                kind: "error"
                text: recap.error
            }

            Notice {
                Layout.fillWidth: true
                visible: recap.daemon === null
                kind: "warning"
                text: i18n("Coucou is not running, so there is no recap to read.")
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                visible: recap.daemon !== null && recap.unavailable
                text: i18n("This Coucou does not have a recap yet.")
                opacity: 0.7
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: recap.daemon !== null && !recap.unavailable
                spacing: Kirigami.Units.largeSpacing

                // ── The five numbers ────────────────────────────────────────
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: recap.totals
                        delegate: ColumnLayout {
                            id: total
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 0

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: String(total.modelData.value)
                                font.bold: true
                                font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.7)
                                horizontalAlignment: Text.AlignHCenter
                                elide: Text.ElideRight
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: String(total.modelData.label)
                                opacity: 0.55
                                font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 0.8)
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                            }
                        }
                    }
                }

                // ── Per day ────────────────────────────────────────────────
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: recap.stats !== null
                    spacing: Kirigami.Units.smallSpacing

                    RowLayout {
                        Layout.fillWidth: true
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: i18n("Sessions per day")
                            font.bold: true
                            textFormat: Text.PlainText
                        }
                        PlasmaComponents.Label {
                            text: Recap.rangeLabel(recap.range)
                            opacity: 0.55
                            textFormat: Text.PlainText
                        }
                    }

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        visible: !recap.hasActivity
                        text: i18n("No activity in this range.")
                        opacity: 0.65
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                    }

                    Flickable {
                        Layout.fillWidth: true
                        Layout.preferredHeight: recap.chartHeight + 10
                        visible: recap.hasActivity && recap.bars.length > 0
                        clip: true
                        contentWidth: Math.max(width, chartRow.width)
                        contentHeight: height
                        Controls.ScrollBar.horizontal: Controls.ScrollBar {}

                        Row {
                            id: chartRow
                            spacing: 2

                            Repeater {
                                model: recap.bars
                                delegate: Item {
                                    id: bar
                                    required property var modelData
                                    width: 7
                                    height: recap.chartHeight

                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        width: parent.width
                                        height: recap.barSessionHeight(bar.modelData)
                                        color: "#f5c542"
                                    }
                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        anchors.bottomMargin: recap.barSessionHeight(bar.modelData)
                                        width: parent.width
                                        height: recap.barErrorHeight(bar.modelData)
                                        color: "#e0484c"
                                    }
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        visible: recap.bars.length > 0
                        PlasmaComponents.Label {
                            text: recap.bars.length > 0 ? Recap.dayLabel(recap.bars[0].date) : ""
                            opacity: 0.55
                            textFormat: Text.PlainText
                        }
                        Item { Layout.fillWidth: true }
                        PlasmaComponents.Label {
                            text: recap.bars.length > 0
                                ? Recap.dayLabel(recap.bars[recap.bars.length - 1].date) : ""
                            opacity: 0.55
                            textFormat: Text.PlainText
                        }
                    }
                    RowLayout {
                        visible: recap.hasActivity
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle { Layout.preferredWidth: 8; Layout.preferredHeight: 8; radius: 2; color: "#f5c542" }
                        PlasmaComponents.Label { text: i18n("sessions"); opacity: 0.6 }
                        Rectangle { Layout.preferredWidth: 8; Layout.preferredHeight: 8; radius: 2; color: "#e0484c" }
                        PlasmaComponents.Label { text: i18n("errors"); opacity: 0.6 }
                        Item { Layout.fillWidth: true }
                    }
                }

                // ── By harness, machine and project ─────────────────────────
                StatList {
                    title: i18n("Harnesses")
                    rows: recap.harnessRows
                }
                StatList {
                    title: i18n("Machines")
                    rows: recap.machineRows
                }
                StatList {
                    title: i18n("Projects")
                    rows: recap.projectRows
                }

                // ── The weekly recap ───────────────────────────────────────
                FFWindow {
                    Layout.fillWidth: true
                    implicitHeight: weekColumn.implicitHeight + Kirigami.Units.largeSpacing * 2

                    ColumnLayout {
                        id: weekColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Kirigami.Units.largeSpacing
                        spacing: Kirigami.Units.smallSpacing

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            Item {
                                implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.8)
                                implicitHeight: implicitWidth
                                Text {
                                    anchors.centerIn: parent
                                    text: "‹"
                                    color: "#ffe9a3"
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.4)
                                }
                                HoverHandler { cursorShape: Qt.PointingHandCursor }
                                TapHandler { onTapped: recap.stepWeek(1) }
                                Accessible.role: Accessible.Button
                                Accessible.name: i18n("Previous week")
                            }
                            Text {
                                Layout.fillWidth: true
                                text: recap.weekLabel !== "" ? recap.weekLabel : i18n("The week")
                                color: "#ffffff"
                                style: Text.Outline
                                styleColor: "#0a1030"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.78)
                                font.weight: Font.DemiBold
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                            }
                            Item {
                                implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.8)
                                implicitHeight: implicitWidth
                                opacity: recap.offset > 0 ? 1 : 0.3
                                Text {
                                    anchors.centerIn: parent
                                    text: "›"
                                    color: "#ffe9a3"
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.4)
                                }
                                HoverHandler { cursorShape: Qt.PointingHandCursor }
                                TapHandler { enabled: recap.offset > 0; onTapped: recap.stepWeek(-1) }
                                Accessible.role: Accessible.Button
                                Accessible.name: i18n("Next week")
                            }
                        }

                        Repeater {
                            model: recap.facts
                            delegate: Text {
                                required property string modelData
                                Layout.fillWidth: true
                                text: modelData
                                color: "#eef2fb"
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                            }
                        }
                        Text {
                            Layout.fillWidth: true
                            visible: recap.week !== null && recap.facts.length === 0
                            text: i18n("No activity this week.")
                            color: "#c9d3e6"
                            wrapMode: Text.Wrap
                            textFormat: Text.PlainText
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                        }
                    }
                }
            }
        }
    }
}
