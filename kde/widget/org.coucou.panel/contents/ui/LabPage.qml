// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Mission Control: what needs the reader today, read from the dashboard and
// drawn as plain rows. Today's agenda first, then the deadlines, the newest
// mail, the cluster jobs and the goals. Every string here came from a service,
// not from this repository, so each is drawn with Text.PlainText and none
// becomes a link or markup.
//
// The daemon only polls the dashboard for five minutes after a UI asks, so the
// page asks when it appears and once a minute while it is visible. Folded
// sections are kept on the daemon object, so switching pages and coming back
// does not lose them while the popup lives.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

Item {
    id: lab

    property var daemon: null

    // A minute changes "in 3 h", the ages and the refresh the daemon allows.
    property double nowMs: Date.now()

    // The spacing scale (4, 8, 12, 16), the divider and the size of the
    // monospace figures, as on Home.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)

    readonly property var snapshot: daemon !== null && daemon.lab !== undefined && daemon.lab !== null
        ? daemon.lab : null
    readonly property bool reachable: Lab.reachable(snapshot)
    readonly property string labState: daemon !== null && daemon.labState !== undefined
        ? String(daemon.labState) : "unknown"
    readonly property string age: snapshot !== null ? Lab.ageText(snapshot.asOf, lab.nowMs) : ""

    // The sections, each row already capped; null means the dashboard does not
    // serve that section at all.
    readonly property var calendar: Lab.calendarRows(lab.snapshot, lab.nowMs, 6)
    readonly property var mail: Lab.mailRows(lab.snapshot, lab.nowMs, 8)
    readonly property var groups: Lab.jobGroups(lab.snapshot, 6)
    readonly property var goals: Lab.goalRows(lab.snapshot, 8)
    readonly property var deadlines: Lab.deadlineRows(lab.snapshot, 8)

    readonly property int todayCount: lab.calendar === null ? -1
        : lab.calendar.items.length + lab.calendar.more
    readonly property int mailCount: lab.mail === null ? -1
        : (lab.mail.unread !== null ? lab.mail.unread : lab.mail.items.length + lab.mail.more)
    readonly property int jobCount: {
        if (lab.groups === null)
            return -1;
        let n = 0;
        lab.groups.forEach(function (group) { n += group.jobs.length + group.more; });
        return n;
    }
    readonly property int goalCount: lab.goals === null ? -1
        : lab.goals.items.length + lab.goals.more
    readonly property int deadlineCount: lab.deadlines === null ? -1
        : lab.deadlines.items.length + lab.deadlines.more

    // How tall the page asks to be: its sections, between the popup's floor and
    // a height that still leaves the list readable without a wall of rows.
    readonly property real wantedHeight: Math.max(
        Kirigami.Units.gridUnit * 16,
        Math.min(Kirigami.Units.gridUnit * 38,
                 column.implicitHeight + Kirigami.Units.largeSpacing * 2))

    // { "today": true, ... }: a folded section stays folded across page switches.
    property var folded: ({})

    function ask() {
        if (lab.daemon !== null && typeof lab.daemon.loadLab === "function")
            lab.daemon.loadLab();
    }

    function refresh() {
        lab.nowMs = Date.now();
        lab.ask();
    }

    function toggle(key) {
        const next = Object.assign({}, lab.folded);
        next[key] = next[key] !== true;
        lab.folded = next;
        if (lab.daemon !== null)
            lab.daemon.labFolded = next;
    }

    // The desktop's own colours: an error, something that wants attention
    // soon, work in hand, and everything else, which is quiet.
    function toneColor(tone) {
        if (tone === "urgent" || tone === "error")
            return Kirigami.Theme.negativeTextColor;
        if (tone === "soon")
            return Kirigami.Theme.neutralTextColor;
        if (tone === "running")
            return Kirigami.Theme.textColor;
        return Qt.alpha(Kirigami.Theme.textColor, 0.6);
    }

    function parts() {
        const out = [];
        for (let i = 0; i < arguments.length; ++i) {
            const value = String(arguments[i] === undefined || arguments[i] === null ? "" : arguments[i]);
            if (value !== "")
                out.push(value);
        }
        return out.join(", ");
    }

    Component.onCompleted: {
        if (lab.daemon !== null && lab.daemon.labFolded !== undefined && lab.daemon.labFolded !== null)
            lab.folded = lab.daemon.labFolded;
        lab.nowMs = Date.now();
        if (lab.visible)
            lab.ask();
    }

    onVisibleChanged: if (lab.visible) lab.refresh()

    Timer {
        interval: 60000
        repeat: true
        running: lab.visible
        onTriggered: lab.refresh()
    }

    // The daemon may come back while this page is open; ask again then.
    Connections {
        target: lab.daemon
        ignoreUnknownSignals: true
        function onRegisteredChanged() {
            if (lab.daemon !== null && lab.daemon.registered === true && lab.visible)
                lab.ask();
        }
    }

    // ── The pieces the sections are made of ──────────────────────────────────

    // The fold mark of a section, drawn as on Home.
    component Chevron: Shape {
        id: chevron
        property bool down: false
        width: 10
        height: 10
        preferredRendererType: Shape.CurveRenderer
        rotation: chevron.down ? 90 : 0
        ShapePath {
            strokeColor: Kirigami.Theme.textColor
            strokeWidth: 1.6
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            fillColor: "transparent"
            PathMove { x: 3.5; y: 1.5 }
            PathLine { x: 7; y: 5 }
            PathLine { x: 3.5; y: 8.5 }
        }
    }

    // The line between two rows.
    component Divider: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: lab.line
    }

    // A row's words, the quieter words beside them, and a time or a number.
    component Words: Text {
        color: Kirigami.Theme.textColor
        font: Kirigami.Theme.defaultFont
        textFormat: Text.PlainText
    }
    component Quiet: Text {
        color: Kirigami.Theme.textColor
        opacity: 0.6
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
    }
    component Figure: Text {
        color: Kirigami.Theme.textColor
        opacity: 0.6
        font.family: "monospace"
        font.pixelSize: lab.monoSize
        textFormat: Text.PlainText
    }

    // ── A section: a foldable heading over rows that live in the body ────────
    component Section: ColumnLayout {
        id: section

        property string key: ""
        property string title: ""
        property int count: -1
        // Said in place of the count when words say more ("3 unread").
        property string detail: ""
        readonly property bool folded: lab.folded[section.key] === true
        default property alias content: body.data
        Layout.fillWidth: true
        Layout.topMargin: lab.s2
        spacing: 0

        Item {
            Layout.fillWidth: true
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 2)

            Rectangle {
                anchors.fill: parent
                radius: 6
                color: headerHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                Behavior on color { ColorAnimation { duration: 120 } }
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: lab.s1
                anchors.rightMargin: lab.s1
                spacing: lab.s2

                Chevron {
                    down: !section.folded
                    opacity: 0.7
                }
                Text {
                    Layout.fillWidth: true
                    text: section.title
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                Quiet {
                    visible: section.detail !== ""
                    text: section.detail
                }
                Figure {
                    visible: section.detail === "" && section.count >= 0
                    text: String(section.count)
                }
            }
            HoverHandler {
                id: headerHover
                cursorShape: Qt.PointingHandCursor
            }
            TapHandler { onTapped: lab.toggle(section.key) }
            Accessible.role: Accessible.Button
            Accessible.name: section.title
            Accessible.checkable: true
            Accessible.checked: !section.folded
        }

        ColumnLayout {
            id: body
            Layout.fillWidth: true
            visible: !section.folded
            spacing: 0
        }
    }

    // A dim line for an empty or unserved section.
    component Said: PlasmaComponents.Label {
        Layout.fillWidth: true
        Layout.leftMargin: lab.s1
        Layout.rightMargin: lab.s1
        Layout.topMargin: lab.s1
        Layout.bottomMargin: lab.s2
        opacity: 0.6
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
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

            // ── The page's name, how old the answer is, and Refresh ──────────
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2.25)
                spacing: lab.s2

                Text {
                    Layout.leftMargin: lab.s1
                    text: i18n("Mission Control")
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.15
                    font.weight: Font.DemiBold
                    textFormat: Text.PlainText
                }
                Quiet {
                    Layout.fillWidth: true
                    visible: lab.reachable && lab.age !== ""
                    text: i18n("As of %1", lab.age)
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideRight
                }
                Item {
                    Layout.fillWidth: true
                    visible: !(lab.reachable && lab.age !== "")
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: lab.daemon !== null && lab.labState !== "absent"
                    onClicked: lab.refresh()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
            }
            Divider {}

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: lab.s2
                visible: lab.daemon === null
                kind: "warning"
                text: i18n("Coucou is not running, so Mission Control cannot be read.")
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: lab.s2
                visible: lab.daemon !== null && lab.labState === "absent"
                kind: "info"
                text: i18n("This Coucou does not have Mission Control yet.")
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: lab.s2
                visible: lab.daemon !== null && lab.labState !== "absent"
                         && lab.snapshot !== null && !lab.reachable
                kind: "warning"
                text: lab.age !== ""
                    ? i18n("Mission Control does not answer. The last answer was %1.", lab.age)
                    : i18n("Mission Control does not answer, and it has not answered yet.")
            }

            Said {
                Layout.topMargin: lab.s3
                visible: lab.daemon !== null && lab.labState !== "absent"
                         && lab.snapshot === null
                text: i18n("Waiting for Mission Control's first answer…")
            }

            // The last good sections stay, greyed, while the dashboard is away.
            // Before the first answer there is nothing to draw, not "not served".
            ColumnLayout {
                Layout.fillWidth: true
                visible: lab.snapshot !== null
                spacing: 0
                opacity: !lab.reachable ? 0.55 : 1
                Behavior on opacity { OpacityAnimator { duration: 160 } }

                // ── Today ────────────────────────────────────────────────────
                Section {
                    key: "today"
                    title: i18n("Today")
                    count: lab.todayCount

                    Said {
                        visible: lab.calendar === null
                        text: i18n("The dashboard does not serve today's agenda.")
                    }
                    Said {
                        visible: lab.calendar !== null && lab.calendar.items.length === 0
                        text: i18n("Nothing on the agenda.")
                    }
                    Repeater {
                        model: lab.calendar !== null ? lab.calendar.items : []

                        ColumnLayout {
                            id: event
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 0

                            Divider {}
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.margins: lab.s2
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                spacing: lab.s3

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Words {
                                        Layout.fillWidth: true
                                        text: String(event.modelData.title)
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                    }
                                    Quiet {
                                        Layout.fillWidth: true
                                        visible: String(event.modelData.where) !== ""
                                        text: String(event.modelData.where)
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                    }
                                }
                                Figure {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.topMargin: 2
                                    Layout.maximumWidth: Math.round(column.width * 0.42)
                                    text: String(event.modelData.when)
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                            }
                        }
                    }
                    Said {
                        visible: lab.calendar !== null && lab.calendar.more > 0
                        text: i18n("%1 more…", lab.calendar !== null ? lab.calendar.more : 0)
                    }
                }

                // ── Deadlines ────────────────────────────────────────────────
                Section {
                    key: "deadlines"
                    title: i18n("Deadlines")
                    count: lab.deadlineCount

                    Said {
                        visible: lab.deadlines === null
                        text: i18n("The dashboard does not serve deadlines.")
                    }
                    Said {
                        visible: lab.deadlines !== null && lab.deadlines.items.length === 0
                        text: i18n("No deadlines.")
                    }
                    Repeater {
                        model: lab.deadlines !== null ? lab.deadlines.items : []

                        ColumnLayout {
                            id: deadline
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 0

                            Divider {}
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.margins: lab.s2
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                spacing: lab.s3

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Words {
                                        Layout.fillWidth: true
                                        text: String(deadline.modelData.title)
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                    }
                                    Quiet {
                                        Layout.fillWidth: true
                                        visible: String(deadline.modelData.project) !== ""
                                        text: String(deadline.modelData.project)
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                }
                                Text {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.maximumWidth: Math.round(column.width * 0.42)
                                    text: String(deadline.modelData.when)
                                    color: lab.toneColor(deadline.modelData.tone)
                                    font.family: Kirigami.Theme.defaultFont.family
                                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                    font.weight: deadline.modelData.tone === "urgent" ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                            }
                        }
                    }
                    Said {
                        visible: lab.deadlines !== null && lab.deadlines.more > 0
                        text: i18n("%1 more…", lab.deadlines !== null ? lab.deadlines.more : 0)
                    }
                }

                // ── Mail ─────────────────────────────────────────────────────
                Section {
                    key: "mail"
                    title: i18n("Mail")
                    count: lab.mailCount
                    detail: lab.mail !== null && lab.mail.unread !== null
                        ? i18n("%1 unread", lab.mail.unread) : ""

                    Said {
                        visible: lab.mail === null
                        text: i18n("The dashboard does not serve mail.")
                    }
                    Said {
                        visible: lab.mail !== null && lab.mail.items.length === 0
                        text: i18n("No mail to show.")
                    }
                    Repeater {
                        model: lab.mail !== null ? lab.mail.items : []

                        ColumnLayout {
                            id: message
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 0

                            Divider {}
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.margins: lab.s2
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                spacing: lab.s3

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(message.modelData.from)
                                        color: Kirigami.Theme.textColor
                                        font.family: Kirigami.Theme.defaultFont.family
                                        font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                    Words {
                                        Layout.fillWidth: true
                                        text: String(message.modelData.subject)
                                        opacity: 0.8
                                        wrapMode: Text.Wrap
                                        maximumLineCount: 2
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                }
                                Figure {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.topMargin: 2
                                    Layout.maximumWidth: Math.round(column.width * 0.3)
                                    text: String(message.modelData.when)
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                            }
                        }
                    }
                    Said {
                        visible: lab.mail !== null && lab.mail.more > 0
                        text: i18n("%1 more…", lab.mail !== null ? lab.mail.more : 0)
                    }
                }

                // ── Jobs ─────────────────────────────────────────────────────
                Section {
                    key: "jobs"
                    title: i18n("Jobs")
                    count: lab.jobCount

                    Said {
                        visible: lab.groups === null
                        text: i18n("The dashboard does not serve cluster jobs.")
                    }
                    Said {
                        visible: lab.groups !== null && lab.groups.length === 0
                        text: i18n("No jobs.")
                    }
                    Repeater {
                        model: lab.groups !== null ? lab.groups : []

                        ColumnLayout {
                            id: cluster
                            required property var modelData
                            // A count the dashboard did not give is left out,
                            // never shown as zero.
                            readonly property bool counted: cluster.modelData.running !== null
                                || cluster.modelData.pending !== null || cluster.modelData.failed !== null
                            Layout.fillWidth: true
                            spacing: 0

                            Divider {}
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.topMargin: lab.s2
                                Layout.bottomMargin: lab.s1
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                spacing: lab.s2

                                Text {
                                    Layout.fillWidth: true
                                    text: String(cluster.modelData.cluster)
                                    color: Kirigami.Theme.textColor
                                    font.family: Kirigami.Theme.defaultFont.family
                                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                                Quiet {
                                    visible: cluster.modelData.running !== null
                                    text: i18n("%1 running", cluster.modelData.running !== null
                                        ? cluster.modelData.running : 0)
                                }
                                Quiet {
                                    visible: cluster.modelData.pending !== null
                                    text: i18n("%1 waiting", cluster.modelData.pending !== null
                                        ? cluster.modelData.pending : 0)
                                }
                                Text {
                                    readonly property bool some: Number(cluster.modelData.failed) > 0
                                    visible: cluster.modelData.failed !== null
                                    text: i18n("%1 failed", cluster.modelData.failed !== null
                                        ? cluster.modelData.failed : 0)
                                    color: some ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                                    opacity: some ? 1 : 0.6
                                    font: Kirigami.Theme.smallFont
                                    textFormat: Text.PlainText
                                }
                                Quiet {
                                    visible: !cluster.counted
                                    text: i18n("no counts given")
                                }
                                Text {
                                    visible: cluster.modelData.ok === false
                                    text: i18n("not answering")
                                    color: Kirigami.Theme.negativeTextColor
                                    font: Kirigami.Theme.smallFont
                                    textFormat: Text.PlainText
                                }
                            }
                            Repeater {
                                model: cluster.modelData.jobs

                                RowLayout {
                                    id: job
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Layout.leftMargin: lab.s1
                                    Layout.rightMargin: lab.s1
                                    Layout.bottomMargin: lab.s1
                                    spacing: lab.s2

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(job.modelData.name)
                                        color: Kirigami.Theme.textColor
                                        font.family: "monospace"
                                        font.pixelSize: lab.monoSize
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                    Text {
                                        text: String(job.modelData.state)
                                        color: lab.toneColor(job.modelData.tone)
                                        font.family: Kirigami.Theme.smallFont.family
                                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                                        font.weight: job.modelData.tone === "error" ? Font.DemiBold : Font.Normal
                                        textFormat: Text.PlainText
                                    }
                                    Figure {
                                        Layout.minimumWidth: Math.round(Kirigami.Units.gridUnit * 3.5)
                                        Layout.maximumWidth: Math.round(column.width * 0.3)
                                        text: String(job.modelData.elapsed)
                                        horizontalAlignment: Text.AlignRight
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                }
                            }
                            Said {
                                Layout.topMargin: 0
                                visible: cluster.modelData.more > 0
                                text: i18n("%1 more…", cluster.modelData.more)
                            }
                            Item { Layout.preferredHeight: lab.s1 }
                        }
                    }
                }

                // ── Goals ────────────────────────────────────────────────────
                Section {
                    key: "goals"
                    title: i18n("Goals")
                    count: lab.goalCount

                    Said {
                        visible: lab.goals === null
                        text: i18n("The dashboard does not serve goals.")
                    }
                    Said {
                        visible: lab.goals !== null && lab.goals.items.length === 0
                        text: i18n("No goals.")
                    }
                    Repeater {
                        model: lab.goals !== null ? lab.goals.items : []

                        ColumnLayout {
                            id: goal
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 0

                            Divider {}
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.topMargin: lab.s2
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                spacing: lab.s3

                                Words {
                                    Layout.fillWidth: true
                                    text: String(goal.modelData.title)
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                }
                                Figure {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.topMargin: 2
                                    visible: goal.modelData.pct !== null
                                    text: goal.modelData.pct !== null
                                        ? i18n("%1 %", goal.modelData.pct) : ""
                                    textFormat: Text.PlainText
                                }
                            }
                            // How far along it is: one thin bar, as the plan
                            // gauges on Home are.
                            Rectangle {
                                id: track
                                Layout.fillWidth: true
                                Layout.topMargin: lab.s1
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                visible: goal.modelData.pct !== null
                                implicitHeight: 4
                                radius: 2
                                color: Qt.alpha(Kirigami.Theme.textColor, 0.15)

                                Rectangle {
                                    width: Math.round(track.width
                                        * (goal.modelData.pct !== null ? goal.modelData.pct : 0) / 100)
                                    height: parent.height
                                    radius: parent.radius
                                    color: Qt.alpha(Kirigami.Theme.textColor, 0.7)
                                }
                                Accessible.role: Accessible.ProgressBar
                                Accessible.name: String(goal.modelData.title)
                                Accessible.description: goal.modelData.pct !== null
                                    ? i18n("%1 %", goal.modelData.pct) : ""
                            }
                            Flow {
                                Layout.fillWidth: true
                                Layout.topMargin: lab.s1
                                Layout.leftMargin: lab.s1
                                Layout.rightMargin: lab.s1
                                visible: String(goal.modelData.current) !== ""
                                         || String(goal.modelData.ideal) !== ""
                                spacing: lab.s3

                                Quiet {
                                    visible: text !== ""
                                    width: Math.min(implicitWidth, parent.width)
                                    text: String(goal.modelData.current)
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                                Quiet {
                                    visible: text !== ""
                                    width: Math.min(implicitWidth, parent.width)
                                    text: String(goal.modelData.ideal)
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                            }
                            Item { Layout.preferredHeight: lab.s2 }
                        }
                    }
                    Said {
                        visible: lab.goals !== null && lab.goals.more > 0
                        text: i18n("%1 more…", lab.goals !== null ? lab.goals.more : 0)
                    }
                }

                Item { Layout.preferredHeight: lab.s2 }
            }
        }
    }
}
