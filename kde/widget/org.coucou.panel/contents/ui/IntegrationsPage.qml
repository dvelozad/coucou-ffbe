// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Integrations: what is connected and what is not. GitHub (whether it could be
// read, the pull requests waiting for review, then the user's own open pull
// requests with a check-state dot) and the phone KDE Connect knows (devices,
// battery, Ping). Every string here came from GitHub, from a phone's
// own name or from the daemon's fixed vocabulary, so all of it is drawn with
// Text.PlainText and none of it becomes markup or a link.
//
// A click on a pull request is the only way a link opens, and it goes through
// Integrations1.OpenUrl (which accepts GitHub links only). A page that finds no
// Integrations1 hides its sections rather than showing a broken one.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../code/integrations.js" as Integrations

Item {
    id: page

    property var daemon: null

    // A minute changes "12 min ago", and the daemon allows one round a minute
    // for the phone (GitHub paces itself at five).
    property double nowMs: Date.now()

    // The spacing scale (4, 8, 12, 16), the divider and the size of the
    // monospace figures, as on Home.
    readonly property real s1: Kirigami.Units.smallSpacing
    readonly property real s2: Kirigami.Units.smallSpacing * 2
    readonly property real s3: Kirigami.Units.smallSpacing * 3
    readonly property real s4: Kirigami.Units.smallSpacing * 4
    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.14)
    readonly property real monoSize: Math.round(Kirigami.Units.gridUnit * 0.67)

    readonly property var snapshot: bus.snapshot
    readonly property var github: Integrations.section(page.snapshot, "github")
    readonly property var phone: Integrations.section(page.snapshot, "phone")
    readonly property bool githubAvailable: Integrations.available(page.github)
    readonly property bool phoneAvailable: Integrations.available(page.phone)
    readonly property string login: Integrations.login(page.snapshot)
    readonly property var notifications: Integrations.notifications(page.snapshot)

    // Each section's rows, already capped; null means "that list was not read".
    readonly property var reviewRequests: Integrations.reviewRows(page.snapshot, page.nowMs, 30)
    readonly property var myPullRequests: Integrations.pullRows(page.snapshot, page.nowMs, 30)
    readonly property var devices: Integrations.deviceRows(page.snapshot, 8)

    readonly property int reviewCount: Integrations.rowCount(page.reviewRequests)
    readonly property int myCount: Integrations.rowCount(page.myPullRequests)
    readonly property int deviceCount: Integrations.rowCount(page.devices)

    readonly property string githubAge: Integrations.ageText(page.github ? page.github.asOf : "", page.nowMs)
    readonly property string phoneAge: Integrations.ageText(page.phone ? page.phone.asOf : "", page.nowMs)

    // Feedback for the two clicks, cleared when the page is refreshed.
    property string linkNotice: ""
    property string pingNotice: ""
    property string pingDevice: ""

    // How tall the page asks to be: its sections, between the popup's floor and
    // a height that still leaves the list readable without a wall of rows.
    readonly property real wantedHeight: Math.max(
        Kirigami.Units.gridUnit * 16,
        Math.min(Kirigami.Units.gridUnit * 38,
                 column.implicitHeight + Kirigami.Units.largeSpacing * 2))

    IntegrationsBus {
        id: bus
        onFailed: function (where, name, message) {
            if (where === "snapshot")
                page.linkNotice = i18n("Coucou could not read the integrations.");
        }
    }

    function ask() {
        bus.load();
    }

    function refresh() {
        page.nowMs = Date.now();
        page.pingNotice = "";
        page.pingDevice = "";
        page.ask();
    }

    function open(url) {
        if (url === "" || url === undefined)
            return;
        page.linkNotice = "";
        bus.openUrl(url, function (opened) {
            if (!opened)
                page.linkNotice = i18n("The link could not be opened. Is xdg-open installed?");
        }, function (name, message) {
            page.linkNotice = i18n("Coucou refused to open that link.");
        });
    }

    function ping(device) {
        page.pingDevice = device;
        page.pingNotice = "";
        bus.ping(device, function (sent) {
            page.pingNotice = sent ? i18n("Ping sent.") : i18n("The ping could not be sent.");
        }, function (name, message) {
            page.pingNotice = i18n("The ping could not be sent.");
        });
    }

    function reviewText(key) {
        if (key === "approved")
            return i18n("approved");
        if (key === "changes")
            return i18n("changes requested");
        if (key === "required")
            return i18n("review required");
        return "";
    }

    function checksText(checks) {
        if (checks === "passing")
            return i18n("checks passed");
        if (checks === "failing")
            return i18n("checks failed");
        if (checks === "pending")
            return i18n("checks running");
        return "";
    }

    // A section's dot: read and whole, read with a part missing, not
    // available, or not read yet.
    function sectionToken(section, isAvailable) {
        if (section === null)
            return "disabled";
        if (!isAvailable)
            return "negative";
        return Integrations.why(section) !== "" ? "neutral" : "positive";
    }

    function stateText(state) {
        if (state === "connected")
            return i18n("connected");
        if (state === "away")
            return i18n("paired, not connected");
        if (state === "unpaired")
            return i18n("not paired");
        return "";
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

    Component.onCompleted: page.nowMs = Date.now()

    onVisibleChanged: if (page.visible) page.refresh()

    Timer {
        interval: 60000
        repeat: true
        running: page.visible
        onTriggered: page.refresh()
    }

    // ── The pieces the sections are made of ──────────────────────────────────

    // The line between two rows.
    component Divider: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: page.line
    }

    component Quiet: Text {
        color: Kirigami.Theme.textColor
        opacity: 0.6
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
    }

    // A service's heading: whether it could be read (the dot), its name, who
    // or what it is, and how old the answer is.
    component Head: RowLayout {
        id: head

        property string title: ""
        property string detail: ""
        property string age: ""
        property string token: "disabled"
        property int count: -1
        Layout.fillWidth: true
        Layout.topMargin: page.s4
        Layout.bottomMargin: page.s2
        Layout.leftMargin: page.s1
        Layout.rightMargin: page.s1
        spacing: page.s2

        StateDot {
            token: head.token
            Layout.alignment: Qt.AlignVCenter
        }
        Text {
            text: head.title
            color: Kirigami.Theme.textColor
            font.family: Kirigami.Theme.defaultFont.family
            font.pointSize: Kirigami.Theme.defaultFont.pointSize
            font.weight: Font.DemiBold
            textFormat: Text.PlainText
        }
        Quiet {
            Layout.fillWidth: true
            text: head.detail
            elide: Text.ElideRight
            textFormat: Text.PlainText
        }
        Quiet {
            visible: head.age !== ""
            text: head.age
        }
        Text {
            visible: head.count >= 0
            text: String(head.count)
            color: Kirigami.Theme.textColor
            opacity: 0.6
            font.family: "monospace"
            font.pixelSize: page.monoSize
            textFormat: Text.PlainText
        }
    }

    // The name of one list inside a service, and how many rows it has.
    component ListName: RowLayout {
        id: listName

        property string title: ""
        property int count: -1
        Layout.fillWidth: true
        Layout.topMargin: page.s2
        Layout.bottomMargin: page.s1
        Layout.leftMargin: page.s1
        Layout.rightMargin: page.s1
        spacing: page.s2

        Quiet {
            Layout.fillWidth: true
            text: listName.title
            elide: Text.ElideRight
        }
        Text {
            visible: listName.count >= 0
            text: String(listName.count)
            color: Kirigami.Theme.textColor
            opacity: 0.6
            font.family: "monospace"
            font.pixelSize: page.monoSize
            textFormat: Text.PlainText
        }
    }

    // A dim line for "no rows", "not read" or "not available".
    component Said: PlasmaComponents.Label {
        Layout.fillWidth: true
        Layout.leftMargin: page.s1
        Layout.rightMargin: page.s1
        Layout.bottomMargin: page.s2
        opacity: 0.62
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    // One pull request row: its title, and under it where it is and how it
    // stands. A failed check and a requested change take the desktop's colours.
    component PullRow: ColumnLayout {
        id: pull

        property var row: null
        property bool showChecks: false
        property string rowTone: "disabled"

        Layout.fillWidth: true
        Layout.preferredHeight: implicitHeight
        spacing: 0

        Divider {}
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: content.implicitHeight + page.s2 * 2
            color: hover.hovered && pull.row && pull.row.clickable
                ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
            Behavior on color { ColorAnimation { duration: 120 } }

            RowLayout {
                id: content
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: page.s1
                anchors.rightMargin: page.s1
                spacing: page.s2

                StateDot {
                    visible: pull.showChecks
                    token: pull.rowTone
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: Math.round(Kirigami.Units.gridUnit * 0.3)
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Text {
                        Layout.fillWidth: true
                        text: pull.row ? String(pull.row.title) : ""
                        color: Kirigami.Theme.textColor
                        font: Kirigami.Theme.defaultFont
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                    Flow {
                        id: facts
                        Layout.fillWidth: true
                        spacing: page.s2

                        Text {
                            width: Math.min(implicitWidth, facts.width)
                            text: pull.row ? String(pull.row.ref) : ""
                            color: Kirigami.Theme.textColor
                            opacity: 0.6
                            font.family: "monospace"
                            font.pixelSize: page.monoSize
                            elide: Text.ElideMiddle
                            textFormat: Text.PlainText
                        }
                        Quiet {
                            visible: text !== ""
                            width: Math.min(implicitWidth, facts.width)
                            text: pull.row && pull.row.author !== undefined ? String(pull.row.author) : ""
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                        Quiet {
                            visible: text !== ""
                            text: pull.row ? String(pull.row.when) : ""
                            textFormat: Text.PlainText
                        }
                        Text {
                            readonly property bool failing: pull.row !== null && pull.row.checks === "failing"
                            visible: text !== ""
                            text: pull.row ? page.checksText(pull.row.checks) : ""
                            color: failing ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                            opacity: failing ? 1 : 0.6
                            font: Kirigami.Theme.smallFont
                            textFormat: Text.PlainText
                        }
                        Text {
                            readonly property bool asked: pull.row !== null && pull.row.review === "changes"
                            visible: text !== ""
                            text: pull.row ? page.reviewText(pull.row.review) : ""
                            color: asked ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
                            opacity: asked ? 1 : 0.6
                            font: Kirigami.Theme.smallFont
                            textFormat: Text.PlainText
                        }
                    }
                }
            }
            HoverHandler {
                id: hover
                cursorShape: pull.row && pull.row.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
            }
            TapHandler {
                enabled: pull.row !== null && pull.row.clickable === true
                onTapped: page.open(String(pull.row.url))
            }
            Accessible.role: Accessible.Button
            Accessible.name: pull.row ? page.parts(pull.row.ref, pull.row.title) : ""
            Accessible.description: pull.row ? page.parts(pull.row.author, pull.row.when,
                                                          page.checksText(pull.row.checks),
                                                          page.reviewText(pull.row.review)) : ""
            Accessible.onPressAction: {
                if (pull.row !== null && pull.row.clickable === true)
                    page.open(String(pull.row.url));
            }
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
                spacing: page.s2

                Text {
                    Layout.fillWidth: true
                    Layout.leftMargin: page.s1
                    text: i18n("Integrations")
                    color: Kirigami.Theme.textColor
                    font.family: Kirigami.Theme.defaultFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.15
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: bus.daemonUp && bus.ifaceState !== "absent"
                    onClicked: page.refresh()
                    PlasmaComponents.ToolTip.text: text
                    PlasmaComponents.ToolTip.visible: hovered
                    PlasmaComponents.ToolTip.delay: 500
                }
            }
            Divider {}

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: page.s2
                visible: !bus.daemonUp
                kind: "warning"
                text: i18n("Coucou is not running, so GitHub and the phone cannot be read.")
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: page.s2
                visible: bus.daemonUp && bus.ifaceState === "absent"
                kind: "info"
                text: i18n("This Coucou does not have integrations yet.")
            }

            Notice {
                Layout.fillWidth: true
                Layout.topMargin: page.s2
                visible: page.linkNotice !== ""
                kind: "warning"
                text: page.linkNotice
            }

            // ── GitHub ───────────────────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                spacing: 0

                Head {
                    title: i18n("GitHub")
                    token: page.sectionToken(page.github, page.githubAvailable)
                    detail: page.githubAvailable && page.login !== ""
                        ? i18n("signed in as %1", page.login) : ""
                    age: page.githubAge !== "" ? i18n("as of %1", page.githubAge) : ""
                }

                Said {
                    visible: page.github === null
                    text: i18n("Reading GitHub…")
                }

                Notice {
                    Layout.fillWidth: true
                    Layout.bottomMargin: page.s2
                    visible: page.github !== null && !page.githubAvailable
                    kind: "warning"
                    text: page.github !== null
                        ? i18n("GitHub is not available: %1", Integrations.why(page.github))
                        : ""
                }

                Said {
                    // A list that failed while the rest arrived: the daemon names
                    // the command in `why`.
                    visible: page.githubAvailable && Integrations.why(page.github) !== ""
                    text: page.githubAvailable ? Integrations.why(page.github) : ""
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: page.githubAvailable
                    spacing: 0

                    ListName {
                        title: i18n("Waiting for your review")
                        count: page.reviewCount
                    }
                    Said {
                        visible: page.reviewRequests === null
                        text: i18n("GitHub did not answer for the review requests.")
                    }
                    Said {
                        visible: page.reviewRequests !== null && page.reviewRequests.items.length === 0
                        text: i18n("No review requests.")
                    }
                    Repeater {
                        model: page.reviewRequests !== null ? page.reviewRequests.items : []

                        PullRow {
                            required property var modelData
                            row: modelData
                            showChecks: false
                        }
                    }
                    Said {
                        Layout.topMargin: page.s1
                        visible: page.reviewRequests !== null && page.reviewRequests.more > 0
                        text: i18n("%1 more…", page.reviewRequests !== null ? page.reviewRequests.more : 0)
                    }

                    ListName {
                        Layout.topMargin: page.s3
                        title: i18n("Your pull requests")
                        count: page.myCount
                    }
                    Said {
                        visible: page.myPullRequests === null
                        text: i18n("GitHub did not answer for your pull requests.")
                    }
                    Said {
                        visible: page.myPullRequests !== null && page.myPullRequests.items.length === 0
                        text: i18n("No open pull requests of yours.")
                    }
                    Repeater {
                        model: page.myPullRequests !== null ? page.myPullRequests.items : []

                        PullRow {
                            required property var modelData
                            row: modelData
                            showChecks: true
                            rowTone: modelData.tone
                        }
                    }
                    Said {
                        Layout.topMargin: page.s1
                        visible: page.myPullRequests !== null && page.myPullRequests.more > 0
                        text: i18n("%1 more…", page.myPullRequests !== null ? page.myPullRequests.more : 0)
                    }

                    Divider {
                        visible: page.notifications !== null && page.notifications > 0
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.topMargin: page.s2
                        Layout.leftMargin: page.s1
                        Layout.rightMargin: page.s1
                        visible: page.notifications !== null && page.notifications > 0
                        text: page.notifications === 1
                            ? i18n("1 unread notification")
                            : i18n("%1 unread notifications", page.notifications !== null ? page.notifications : 0)
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                    }
                    Said {
                        Layout.topMargin: page.s2
                        visible: page.notifications === null
                        text: i18n("The notification count could not be read.")
                    }
                }
            }

            // ── Phone ────────────────────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                spacing: 0

                Head {
                    title: i18n("Phone")
                    token: page.sectionToken(page.phone, page.phoneAvailable)
                    detail: page.phoneAvailable && page.deviceCount >= 0
                        ? i18np("%1 device", "%1 devices", page.deviceCount) : ""
                    age: page.phoneAge !== "" ? i18n("as of %1", page.phoneAge) : ""
                }

                Said {
                    visible: page.phone === null
                    text: i18n("Reading KDE Connect…")
                }

                Notice {
                    Layout.fillWidth: true
                    Layout.bottomMargin: page.s2
                    visible: page.phone !== null && !page.phoneAvailable
                    kind: "warning"
                    text: page.phone !== null
                        ? i18n("KDE Connect is not available: %1", Integrations.why(page.phone))
                        : ""
                }

                Said {
                    visible: page.phoneAvailable && page.devices !== null
                             && page.devices.items.length === 0
                    text: i18n("No phone is paired. Pair one in KDE Connect, then refresh.")
                }

                Repeater {
                    model: page.phoneAvailable && page.devices !== null ? page.devices.items : []

                    ColumnLayout {
                        id: device
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 0

                        Divider {}
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.margins: page.s2
                            Layout.leftMargin: page.s1
                            Layout.rightMargin: page.s1
                            spacing: page.s2

                            Kirigami.Icon {
                                // The line-drawn icons, in the text colour.
                                source: device.modelData.state === "unpaired" ? "network-disconnect-symbolic"
                                      : device.modelData.state === "unknown" ? "question-symbolic"
                                      : "smartphone-symbolic"
                                color: Kirigami.Theme.textColor
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: implicitWidth
                                opacity: device.modelData.state === "connected" ? 1 : 0.6
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Text {
                                    Layout.fillWidth: true
                                    text: String(device.modelData.name)
                                    color: Kirigami.Theme.textColor
                                    font.family: Kirigami.Theme.defaultFont.family
                                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                                Quiet {
                                    Layout.fillWidth: true
                                    visible: text !== ""
                                    text: page.parts(page.stateText(device.modelData.state),
                                                     device.modelData.batteryText)
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                }
                            }
                            PlasmaComponents.Button {
                                text: i18n("Ping")
                                enabled: device.modelData.canPing
                                onClicked: page.ping(String(device.modelData.id))
                            }
                        }
                    }
                }

                Said {
                    Layout.topMargin: page.s1
                    visible: page.pingNotice !== ""
                    text: page.pingNotice
                    opacity: 0.8
                }
            }

            Divider {
                Layout.topMargin: page.s3
                visible: bus.daemonUp && bus.ifaceState !== "absent"
            }
            Quiet {
                Layout.fillWidth: true
                Layout.topMargin: page.s2
                Layout.bottomMargin: page.s2
                Layout.leftMargin: page.s1
                Layout.rightMargin: page.s1
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                text: i18n("Approvals reach the phone through KDE Connect's own notification sync; this page only pings it.")
                wrapMode: Text.Wrap
            }
        }
    }
}
