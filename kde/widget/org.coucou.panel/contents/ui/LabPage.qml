// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Mission Control: the dashboard's own sections — today's agenda, the newest
// mail, the cluster jobs, goals and deadlines — as plain text. Every string
// here came from a service, not from this repository, so each is drawn with
// Text.PlainText and none becomes a link or markup.
//
// The daemon only polls the dashboard for five minutes after a UI asks, so the
// page asks when it appears and once a minute while it is visible. Folded
// sections are kept on the daemon object, so switching pages and coming back
// does not lose them while the popup lives.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

Item {
    id: lab

    property var daemon: null

    // A minute changes "in 3 h", the ages and the refresh the daemon allows.
    property double nowMs: Date.now()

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

    function toneColor(tone) {
        if (tone === "urgent" || tone === "error")
            return "#e0484c";
        if (tone === "soon" || tone === "waiting")
            return "#f5c542";
        if (tone === "running")
            return Kirigami.Theme.positiveTextColor;
        return Qt.alpha(Kirigami.Theme.textColor, 0.7);
    }

    function parts() {
        const out = [];
        for (let i = 0; i < arguments.length; ++i) {
            const value = String(arguments[i] === undefined || arguments[i] === null ? "" : arguments[i]);
            if (value !== "")
                out.push(value);
        }
        return out.join(" · ");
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

    // ── A section: a foldable header over rows that live in the body ─────────
    component Section: ColumnLayout {
        id: section

        property string key: ""
        property string title: ""
        property int count: -1
        readonly property bool folded: lab.folded[section.key] === true
        default property alias content: body.data
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: header.implicitHeight + Kirigami.Units.smallSpacing * 2
            radius: Kirigami.Units.smallSpacing
            color: headerHover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.07) : "transparent"
            Behavior on color { ColorAnimation { duration: 120 } }

            RowLayout {
                id: header
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Kirigami.Units.smallSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Label {
                    text: section.title
                    font.bold: true
                    font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.05)
                    textFormat: Text.PlainText
                }
                Item { Layout.fillWidth: true }
                PlasmaComponents.Label {
                    visible: section.count >= 0
                    text: String(section.count)
                    opacity: 0.55
                    textFormat: Text.PlainText
                }
                Kirigami.Icon {
                    source: section.folded ? "arrow-right" : "arrow-down"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                    opacity: 0.65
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
            spacing: Kirigami.Units.smallSpacing
        }
    }

    // A dim line for an empty or unserved section.
    component Said: PlasmaComponents.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        opacity: 0.6
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    Controls.ScrollView {
        anchors.fill: parent
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
        clip: true

        ColumnLayout {
            id: column
            width: parent.width
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    text: i18n("Mission Control")
                    font.bold: true
                    font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.2)
                    textFormat: Text.PlainText
                }
                PlasmaComponents.Label {
                    visible: lab.reachable && lab.age !== ""
                    text: i18n("As of %1", lab.age)
                    opacity: 0.6
                    textFormat: Text.PlainText
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: lab.daemon !== null && lab.labState !== "absent"
                    onClicked: lab.refresh()
                }
            }

            Notice {
                Layout.fillWidth: true
                visible: lab.daemon === null
                kind: "warning"
                text: i18n("Coucou is not running, so Mission Control cannot be read.")
            }

            Notice {
                Layout.fillWidth: true
                visible: lab.daemon !== null && lab.labState === "absent"
                kind: "info"
                text: i18n("This Coucou does not have Mission Control yet.")
            }

            Notice {
                Layout.fillWidth: true
                visible: lab.daemon !== null && lab.labState !== "absent"
                         && lab.snapshot !== null && !lab.reachable
                kind: "warning"
                text: lab.age !== ""
                    ? i18n("Mission Control does not answer. The last answer was %1.", lab.age)
                    : i18n("Mission Control does not answer, and it has not answered yet.")
            }

            Said {
                visible: lab.daemon !== null && lab.labState !== "absent"
                         && lab.snapshot === null
                text: i18n("Waiting for Mission Control's first answer…")
            }

            // The last good sections stay, greyed, while the dashboard is away.
            // Before the first answer there is nothing to draw, not "not served".
            ColumnLayout {
                Layout.fillWidth: true
                visible: lab.snapshot !== null
                spacing: Kirigami.Units.smallSpacing
                opacity: !lab.reachable ? 0.55 : 1
                Behavior on opacity { NumberAnimation { duration: 160 } }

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
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            spacing: 0

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: String(event.modelData.title)
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: lab.parts(event.modelData.when, event.modelData.where)
                                opacity: 0.65
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                            }
                        }
                    }
                    Said {
                        visible: lab.calendar !== null && lab.calendar.more > 0
                        text: i18n("%1 more…", lab.calendar !== null ? lab.calendar.more : 0)
                    }
                }

                // ── Mail ─────────────────────────────────────────────────────
                Section {
                    key: "mail"
                    title: i18n("Mail")
                    count: lab.mailCount

                    Said {
                        visible: lab.mail === null
                        text: i18n("The dashboard does not serve mail.")
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.leftMargin: Kirigami.Units.smallSpacing
                        visible: lab.mail !== null && lab.mail.unread !== null
                        text: lab.mail !== null && lab.mail.unread !== null
                            ? i18n("%1 unread", lab.mail.unread) : ""
                        font.bold: true
                        textFormat: Text.PlainText
                    }
                    Said {
                        visible: lab.mail !== null && lab.mail.items.length === 0
                        text: i18n("No mail to show.")
                    }
                    Repeater {
                        model: lab.mail !== null ? lab.mail.items : []

                        RowLayout {
                            id: message
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0

                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    text: String(message.modelData.from)
                                    font.bold: true
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    text: String(message.modelData.subject)
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                }
                            }
                            PlasmaComponents.Label {
                                text: String(message.modelData.when)
                                opacity: 0.6
                                textFormat: Text.PlainText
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
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing / 2

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                PlasmaComponents.Label {
                                    text: String(cluster.modelData.cluster)
                                    font.bold: true
                                    textFormat: Text.PlainText
                                }
                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    text: lab.parts(
                                        i18n("%1 running", cluster.modelData.running !== null
                                            ? cluster.modelData.running : "—"),
                                        i18n("%1 waiting", cluster.modelData.pending !== null
                                            ? cluster.modelData.pending : "—"),
                                        i18n("%1 failed", cluster.modelData.failed !== null
                                            ? cluster.modelData.failed : "—"))
                                    opacity: 0.65
                                    textFormat: Text.PlainText
                                }
                                PlasmaComponents.Label {
                                    visible: cluster.modelData.ok === false
                                    text: i18n("not answering")
                                    color: Kirigami.Theme.negativeTextColor
                                    textFormat: Text.PlainText
                                }
                            }
                            Repeater {
                                model: cluster.modelData.jobs

                                RowLayout {
                                    id: job
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Kirigami.Units.smallSpacing
                                    spacing: Kirigami.Units.smallSpacing

                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: String(job.modelData.name)
                                        font.family: "monospace"
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                    }
                                    PlasmaComponents.Label {
                                        text: String(job.modelData.state)
                                        color: lab.toneColor(job.modelData.tone)
                                        font.bold: job.modelData.tone === "error"
                                        textFormat: Text.PlainText
                                    }
                                    PlasmaComponents.Label {
                                        text: String(job.modelData.elapsed)
                                        opacity: 0.6
                                        textFormat: Text.PlainText
                                    }
                                }
                            }
                            Said {
                                visible: cluster.modelData.more > 0
                                text: i18n("%1 more…", cluster.modelData.more)
                            }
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
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing / 2

                            RowLayout {
                                Layout.fillWidth: true
                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    text: String(goal.modelData.title)
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                }
                                PlasmaComponents.Label {
                                    visible: goal.modelData.pct !== null
                                    text: goal.modelData.pct !== null
                                        ? i18n("%1 %", goal.modelData.pct) : ""
                                    opacity: 0.65
                                    textFormat: Text.PlainText
                                }
                            }
                            PlasmaComponents.ProgressBar {
                                Layout.fillWidth: true
                                visible: goal.modelData.pct !== null
                                from: 0
                                to: 100
                                value: goal.modelData.pct !== null ? goal.modelData.pct : 0
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                visible: lab.parts(goal.modelData.current, goal.modelData.ideal) !== ""
                                text: lab.parts(goal.modelData.current, goal.modelData.ideal)
                                opacity: 0.6
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                            }
                        }
                    }
                    Said {
                        visible: lab.goals !== null && lab.goals.more > 0
                        text: i18n("%1 more…", lab.goals !== null ? lab.goals.more : 0)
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

                        RowLayout {
                            id: deadline
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: String(deadline.modelData.title)
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                visible: String(deadline.modelData.project) !== ""
                                text: String(deadline.modelData.project)
                                opacity: 0.5
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                text: String(deadline.modelData.when)
                                color: lab.toneColor(deadline.modelData.tone)
                                font.bold: deadline.modelData.tone === "urgent"
                                textFormat: Text.PlainText
                            }
                        }
                    }
                    Said {
                        visible: lab.deadlines !== null && lab.deadlines.more > 0
                        text: i18n("%1 more…", lab.deadlines !== null ? lab.deadlines.more : 0)
                    }
                }
            }
        }
    }
}
