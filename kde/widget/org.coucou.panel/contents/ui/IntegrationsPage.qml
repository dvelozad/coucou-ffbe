// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
// Integrations: GitHub (pull requests waiting for review, then the user's own
// open pull requests with a check-state dot) and the phone KDE Connect knows
// (devices, battery, Ping). Every string here came from GitHub, from a phone's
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
        return out.join(" · ");
    }

    Component.onCompleted: page.nowMs = Date.now()

    onVisibleChanged: if (page.visible) page.refresh()

    Timer {
        interval: 60000
        repeat: true
        running: page.visible
        onTriggered: page.refresh()
    }

    // ── A section header ─────────────────────────────────────────────────────
    component Head: RowLayout {
        id: head

        property string title: ""
        property string detail: ""
        property int count: -1
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        PlasmaComponents.Label {
            text: head.title
            font.bold: true
            font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.1)
            textFormat: Text.PlainText
        }
        PlasmaComponents.Label {
            Layout.fillWidth: true
            text: head.detail
            opacity: 0.6
            elide: Text.ElideRight
            textFormat: Text.PlainText
        }
        PlasmaComponents.Label {
            visible: head.count >= 0
            text: String(head.count)
            opacity: 0.55
            textFormat: Text.PlainText
        }
    }

    // A dim line for "no rows", "not read" or "not available".
    component Said: PlasmaComponents.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        opacity: 0.62
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    // One pull request row: a reference and a title, and the facts under them.
    component PullRow: ColumnLayout {
        id: pull

        property var row: null
        property bool showChecks: false
        property string rowTone: "disabled"

        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        Layout.preferredHeight: implicitHeight
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: content.implicitHeight + Kirigami.Units.smallSpacing
            radius: Kirigami.Units.smallSpacing
            color: hover.hovered && pull.row && pull.row.clickable
                ? Qt.alpha(Kirigami.Theme.textColor, 0.07) : "transparent"
            Behavior on color { ColorAnimation { duration: 120 } }

            RowLayout {
                id: content
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Kirigami.Units.smallSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                StateDot {
                    visible: pull.showChecks
                    token: pull.rowTone
                    Layout.alignment: Qt.AlignTop
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        PlasmaComponents.Label {
                            text: pull.row ? String(pull.row.ref) : ""
                            font.bold: true
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                        PlasmaComponents.Label {
                            Layout.fillWidth: true
                            text: pull.row ? String(pull.row.title) : ""
                            wrapMode: Text.Wrap
                            maximumLineCount: 2
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                    }
                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        text: pull.row ? page.parts(pull.row.author, pull.row.when,
                                                    page.checksText(pull.row.checks),
                                                    page.reviewText(pull.row.review)) : ""
                        opacity: 0.62
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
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
            Accessible.onPressAction: {
                if (pull.row !== null && pull.row.clickable === true)
                    page.open(String(pull.row.url));
            }
        }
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
                    text: i18n("Integrations")
                    font.bold: true
                    font.pointSize: Math.round(Kirigami.Theme.defaultFont.pointSize * 1.2)
                    textFormat: Text.PlainText
                }
                PlasmaComponents.Label {
                    visible: page.githubAge !== ""
                    text: i18n("GitHub as of %1", page.githubAge)
                    opacity: 0.6
                    textFormat: Text.PlainText
                }
                PlasmaComponents.ToolButton {
                    icon.name: "view-refresh"
                    text: i18n("Refresh")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    enabled: bus.daemonUp && bus.ifaceState !== "absent"
                    onClicked: page.refresh()
                }
            }

            Notice {
                Layout.fillWidth: true
                visible: !bus.daemonUp
                kind: "warning"
                text: i18n("Coucou is not running, so GitHub and the phone cannot be read.")
            }

            Notice {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState === "absent"
                kind: "info"
                text: i18n("This Coucou does not have integrations yet.")
            }

            Notice {
                Layout.fillWidth: true
                visible: page.linkNotice !== ""
                kind: "warning"
                text: page.linkNotice
            }

            // ── GitHub ───────────────────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                spacing: Kirigami.Units.smallSpacing

                Head {
                    title: i18n("GitHub")
                    detail: page.githubAvailable && page.login !== ""
                        ? i18n("signed in as %1", page.login) : ""
                }

                Said {
                    visible: page.github === null
                    text: i18n("Reading GitHub…")
                }

                Notice {
                    Layout.fillWidth: true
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
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        text: i18n("Waiting for your review")
                        font.bold: true
                        textFormat: Text.PlainText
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
                        visible: page.reviewRequests !== null && page.reviewRequests.more > 0
                        text: i18n("%1 more…", page.reviewRequests !== null ? page.reviewRequests.more : 0)
                    }

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        text: i18n("Your pull requests")
                        font.bold: true
                        textFormat: Text.PlainText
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
                        visible: page.myPullRequests !== null && page.myPullRequests.more > 0
                        text: i18n("%1 more…", page.myPullRequests !== null ? page.myPullRequests.more : 0)
                    }

                    PlasmaComponents.Label {
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        visible: page.notifications !== null && page.notifications > 0
                        text: page.notifications === 1
                            ? i18n("1 unread notification")
                            : i18n("%1 unread notifications", page.notifications !== null ? page.notifications : 0)
                        opacity: 0.7
                        textFormat: Text.PlainText
                    }
                    Said {
                        visible: page.notifications === null
                        text: i18n("The notification count could not be read.")
                    }
                }
            }

            // ── Phone ────────────────────────────────────────────────────────
            ColumnLayout {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                spacing: Kirigami.Units.smallSpacing

                Head {
                    title: i18n("Phone")
                    detail: page.phoneAge !== "" ? i18n("as of %1", page.phoneAge) : ""
                    count: page.deviceCount
                }

                Said {
                    visible: page.phone === null
                    text: i18n("Reading KDE Connect…")
                }

                Notice {
                    Layout.fillWidth: true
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

                    RowLayout {
                        id: device
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.leftMargin: Kirigami.Units.smallSpacing
                        spacing: Kirigami.Units.smallSpacing

                        Kirigami.Icon {
                            source: device.modelData.state === "unpaired" ? "network-disconnect"
                                  : device.modelData.state === "unknown" ? "dialog-question"
                                  : "smartphone"
                            implicitWidth: Kirigami.Units.iconSizes.small
                            implicitHeight: implicitWidth
                            opacity: device.modelData.state === "connected" ? 1 : 0.6
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: String(device.modelData.name)
                                font.bold: true
                                elide: Text.ElideRight
                                textFormat: Text.PlainText
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: page.parts(page.stateText(device.modelData.state),
                                                 device.modelData.batteryText)
                                opacity: 0.62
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

                Said {
                    visible: page.pingNotice !== ""
                    text: page.pingNotice
                    opacity: 0.8
                }
            }

            Said {
                Layout.fillWidth: true
                visible: bus.daemonUp && bus.ifaceState !== "absent"
                Layout.topMargin: Kirigami.Units.smallSpacing
                text: i18n("Approvals reach the phone through KDE Connect's own notification sync; this page only pings it.")
                opacity: 0.5
            }
        }
    }
}
