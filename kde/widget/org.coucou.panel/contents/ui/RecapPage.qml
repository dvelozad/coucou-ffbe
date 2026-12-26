// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Recap: what the agents did while the reader was away, from the daemon's own
// counts. The week's fixed fact lines come first, then the activity of a
// chosen range: the five totals, one bar per local day, and the busiest
// harnesses, machines and projects. Every word in the facts comes from the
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

    // The spacing scale (4, 8, 12, 16), the divider and the size of the
    // monospace figures, as on Home.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)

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

    // Which week the facts are about, in words.
    function weekWords() {
        if (recap.offset === 0)
            return i18n("this week");
        if (recap.offset === 1)
            return i18n("last week");
        return i18n("%1 weeks ago", recap.offset);
    }

    // A bar's two parts: the errors sit on top of the sessions.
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


    // ── The pieces the page is made of ───────────────────────────────────────

    // The line between two parts.
    component Divider: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: recap.line
    }

    component Quiet: Text {
        color: Kirigami.Theme.textColor
        opacity: 0.6
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
    }

    // A part's name.
    component Heading: Text {
        color: Kirigami.Theme.textColor
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: Kirigami.Theme.defaultFont.pointSize
        font.weight: Font.DemiBold
        textFormat: Text.PlainText
    }

    // One of the three breakdown lists: a name, its numbers, and a thin bar
    // for its share of the busiest.
    component StatList: ColumnLayout {
        id: list
        property string title: ""
        property var rows: []
        Layout.fillWidth: true
        Layout.topMargin: recap.s4
        Layout.leftMargin: recap.s1
        Layout.rightMargin: recap.s1
        spacing: recap.s2

        Quiet {
            Layout.fillWidth: true
            text: list.title
        }
        Repeater {
            model: list.rows
            delegate: ColumnLayout {
                id: stat
                required property var modelData
                Layout.fillWidth: true
                spacing: recap.s1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: recap.s2

                    Text {
                        Layout.fillWidth: true
                        text: String(stat.modelData.name)
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                    Quiet {
                        Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 4)
                        text: i18np("%1 session", "%1 sessions", Number(stat.modelData.sessions))
                        horizontalAlignment: Text.AlignRight
                    }
                    // A column of its own, empty where nothing went wrong.
                    Text {
                        Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 3)
                        text: Number(stat.modelData.errors) > 0
                            ? i18np("%1 error", "%1 errors", Number(stat.modelData.errors)) : ""
                        color: Kirigami.Theme.negativeTextColor
                        font: Kirigami.Theme.smallFont
                        horizontalAlignment: Text.AlignRight
                        textFormat: Text.PlainText
                    }
                    Text {
                        Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 4.5)
                        text: String(stat.modelData.worked)
                        color: Kirigami.Theme.textColor
                        opacity: 0.6
                        font.family: "monospace"
                        font.pixelSize: recap.monoSize
                        horizontalAlignment: Text.AlignRight
                        textFormat: Text.PlainText
                    }
                }
                Rectangle {
                    id: track
                    Layout.fillWidth: true
                    Layout.preferredHeight: 4
                    radius: 2
                    color: Qt.alpha(Kirigami.Theme.textColor, 0.15)

                    Rectangle {
                        width: Math.round(track.width * Number(stat.modelData.shareOfMax || 0))
                        height: parent.height
                        radius: parent.radius
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.7)
                    }
                }
            }
        }
        Quiet {
            Layout.fillWidth: true
            visible: list.rows.length === 0
            text: i18n("Nothing in this range.")
            wrapMode: Text.Wrap
        }
    }

    Controls.ScrollView {
        id: scroll
        anchors.fill: parent
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
        // The page is as wide as the view and no wider: it scrolls one way.
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            id: column
            width: scroll.availableWidth
            spacing: 0

            // ── The page's name and Refresh ──────────────────────────────────
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2.25)
                spacing: recap.s2

                Text {
                    Layout.fillWidth: true
                    Layout.leftMargin: recap.s1
                    text: i18n("Recap")
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.15
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                Quiet {
                    visible: recap.loadingStats || recap.loadingWeek
                    text: i18n("Reading…")
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: recap.daemon !== null
                    onClicked: recap.load()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
            }
            Divider {}

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: recap.s2
                visible: recap.error !== ""
                kind: "error"
                text: recap.error
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: recap.s2
                visible: recap.daemon === null
                kind: "warning"
                text: i18n("Coucou is not running, so there is no recap to read.")
            }

            PlasmaComponents.Label {
                Layout.fillWidth: true
                Layout.topMargin: recap.s3
                Layout.leftMargin: recap.s1
                visible: recap.daemon !== null && recap.unavailable
                text: i18n("This Coucou does not have a recap yet.")
                opacity: 0.6
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: recap.daemon !== null && !recap.unavailable
                spacing: 0

                // ── The week, in the daemon's own sentences ─────────────────
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s2
                    Layout.leftMargin: recap.s1
                    spacing: recap.s2

                    Heading {
                        text: recap.weekLabel !== "" ? recap.weekLabel : i18n("The week")
                    }
                    Quiet {
                        Layout.fillWidth: true
                        text: recap.week !== null ? recap.weekWords() : ""
                        elide: Text.ElideRight
                    }
                    PlasmaComponents.ToolButton {
                        icon.name: "go-previous"
                        text: i18n("Previous week")
                        display: PlasmaComponents.AbstractButton.IconOnly
                        onClicked: recap.stepWeek(1)
                        PlasmaComponents.ToolTip.text: text
                        PlasmaComponents.ToolTip.visible: hovered
                        PlasmaComponents.ToolTip.delay: 500
                    }
                    PlasmaComponents.ToolButton {
                        icon.name: "go-next"
                        text: i18n("Next week")
                        display: PlasmaComponents.AbstractButton.IconOnly
                        enabled: recap.offset > 0
                        onClicked: recap.stepWeek(-1)
                        PlasmaComponents.ToolTip.text: text
                        PlasmaComponents.ToolTip.visible: hovered
                        PlasmaComponents.ToolTip.delay: 500
                    }
                }

                Repeater {
                    model: recap.facts
                    delegate: Text {
                        required property string modelData
                        Layout.fillWidth: true
                        Layout.topMargin: recap.s1
                        Layout.leftMargin: recap.s1
                        Layout.rightMargin: recap.s1
                        text: modelData
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                    }
                }
                Quiet {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s1
                    Layout.leftMargin: recap.s1
                    Layout.rightMargin: recap.s1
                    visible: recap.week !== null && recap.facts.length === 0
                    text: i18n("No activity this week.")
                    wrapMode: Text.Wrap
                }

                Divider { Layout.topMargin: recap.s4 }

                // ── The activity of a chosen range ──────────────────────────
                Heading {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s3
                    Layout.leftMargin: recap.s1
                    text: i18n("Activity")
                }

                Flow {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s2
                    Layout.leftMargin: recap.s1
                    Layout.rightMargin: recap.s1
                    spacing: recap.s1

                    Repeater {
                        model: recap.rangeChoices
                        delegate: CardButton {
                            id: choice
                            required property var modelData
                            readonly property bool on: recap.range === String(choice.modelData.value)
                            text: String(choice.modelData.label)
                            kind: choice.on ? "selected" : "normal"
                            onTapped: recap.chooseRange(String(choice.modelData.value))
                            HoverHandler { cursorShape: Qt.PointingHandCursor }
                            Accessible.role: Accessible.RadioButton
                            Accessible.name: choice.text
                            Accessible.checked: choice.on
                            Accessible.onPressAction: recap.chooseRange(String(choice.modelData.value))
                        }
                    }
                }

                // The five totals, each a name and its figure, on one line that wraps.
                Flow {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s3
                    Layout.leftMargin: recap.s1
                    Layout.rightMargin: recap.s1
                    spacing: recap.s4

                    Repeater {
                        model: recap.totals
                        delegate: Row {
                            id: total
                            required property var modelData
                            readonly property bool wrong: String(total.modelData.key) === "errors"
                                                          && String(total.modelData.value) !== "0"
                            spacing: recap.s1

                            Quiet {
                                id: totalLabel
                                text: String(total.modelData.label)
                            }
                            Text {
                                text: String(total.modelData.value)
                                color: total.wrong ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                                font: Kirigami.Theme.defaultFont
                                textFormat: Text.PlainText
                                anchors.baseline: totalLabel.baseline
                            }
                        }
                    }
                }

                // ── Per day ────────────────────────────────────────────────
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: recap.s4
                    Layout.leftMargin: recap.s1
                    Layout.rightMargin: recap.s1
                    visible: recap.stats !== null
                    spacing: recap.s2

                    Quiet {
                        Layout.fillWidth: true
                        text: i18n("Sessions per day")
                    }

                    Quiet {
                        Layout.fillWidth: true
                        visible: !recap.hasActivity
                        text: i18n("No activity in this range.")
                        wrapMode: Text.Wrap
                    }

                    Flickable {
                        id: chart
                        // As wide as the room allows, between 7 and 24 pixels a
                        // day; a long range scrolls sideways.
                        readonly property real barWidth: recap.bars.length === 0 ? 7
                            : Math.max(7, Math.min(24, Math.floor(
                                (chart.width - 2 * (recap.bars.length - 1)) / recap.bars.length)))
                        Layout.fillWidth: true
                        Layout.preferredHeight: recap.chartHeight + 10
                        visible: recap.hasActivity && recap.bars.length > 0
                        clip: true
                        contentWidth: Math.max(width, chartRow.width)
                        contentHeight: height
                        boundsBehavior: Flickable.StopAtBounds
                        Controls.ScrollBar.horizontal: Controls.ScrollBar {}

                        Row {
                            id: chartRow
                            spacing: 2

                            Repeater {
                                model: recap.bars
                                delegate: Item {
                                    id: bar
                                    required property var modelData
                                    width: chart.barWidth
                                    height: recap.chartHeight

                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        width: parent.width
                                        height: recap.barSessionHeight(bar.modelData)
                                        color: Qt.alpha(Kirigami.Theme.textColor, 0.7)
                                    }
                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        anchors.bottomMargin: recap.barSessionHeight(bar.modelData)
                                        width: parent.width
                                        height: recap.barErrorHeight(bar.modelData)
                                        color: Kirigami.Theme.negativeTextColor
                                    }
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        visible: recap.bars.length > 0
                        spacing: recap.s2
                        Quiet {
                            text: recap.bars.length > 0 ? Recap.dayLabel(recap.bars[0].date) : ""
                        }
                        Item { Layout.fillWidth: true }
                        Quiet {
                            text: recap.bars.length > 0
                                ? Recap.dayLabel(recap.bars[recap.bars.length - 1].date) : ""
                        }
                    }
                    RowLayout {
                        visible: recap.hasActivity
                        spacing: recap.s1
                        Rectangle {
                            Layout.preferredWidth: 8
                            Layout.preferredHeight: 8
                            radius: 2
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.7)
                        }
                        Quiet { text: i18n("sessions") }
                        Rectangle {
                            Layout.leftMargin: recap.s2
                            Layout.preferredWidth: 8
                            Layout.preferredHeight: 8
                            radius: 2
                            color: Kirigami.Theme.negativeTextColor
                        }
                        Quiet { text: i18n("errors") }
                        Item { Layout.fillWidth: true }
                    }
                }

                // ── By harness, machine and project ─────────────────────────
                // Side by side where there is room for three, else one
                // under the other.
                GridLayout {
                    Layout.fillWidth: true
                    columns: column.width >= Kirigami.Units.gridUnit * 56 ? 3 : 1
                    columnSpacing: recap.s4
                    rowSpacing: 0

                    StatList {
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 1
                        title: i18n("Harnesses")
                        rows: recap.harnessRows
                    }
                    StatList {
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 1
                        title: i18n("Machines")
                        rows: recap.machineRows
                    }
                    StatList {
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 1
                        title: i18n("Projects")
                        rows: recap.projectRows
                    }
                }

                Item { Layout.preferredHeight: recap.s3 }
            }
        }
    }
}
