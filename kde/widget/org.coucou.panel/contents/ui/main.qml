// Coucou as a native Plasma widget.
//
// In the panel: the companion (Mog, from Mission Control's art) acting out the
// overall state, a state dot and the count of sessions — or of those waiting on
// you. In the popup: a native header (Home, Chat, Drop, New session, then sound,
// pin and settings), the waiting card on top of Home, the sessions tree, a
// session page and the launch form. Chat and Drop are Phase 3 placeholders.
//
// Nothing here decides an approval: see ApprovalCard.

// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as Controls
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import org.kde.notification
import "../code/logic.js" as Logic

PlasmoidItem {
    id: root

    // The whole point of the panel: a request or a blocked session asks for
    // attention in the panel as well.
    Plasmoid.status: (daemon.requests.length > 0 || daemon.summary.waiting > 0)
                     ? PlasmaCore.Types.NeedsAttentionStatus : PlasmaCore.Types.ActiveStatus

    property bool pinned: Plasmoid.configuration.pinned
    hideOnWindowDeactivate: !root.pinned

    property string page: "home"
    property string detailId: ""
    property bool asleep: false
    property var alertedFor: ({})

    readonly property string mogUnit: "u206003007"
    readonly property string state_: Logic.overallState(daemon.sessions, daemon.requests.length)
    readonly property int panelCount: Logic.panelCount(daemon.summary)
    readonly property string panelMode: Logic.panelMode(daemon.summary)

    toolTipMainText: i18n("Coucou")
    toolTipTextFormat: Text.PlainText
    toolTipSubText: {
        if (!daemon.registered)
            return i18n("Coucou is not running");
        if (daemon.summary.waiting > 0)
            return i18n("%1 waiting on you · %2 sessions", daemon.summary.waiting,
                        daemon.summary.total);
        return i18n("%1 sessions", daemon.summary.total);
    }

    Component.onCompleted: {
        units.load(root.mogUnit);
        sounds.muted = Plasmoid.configuration.muted;
        daemon.note({ ev: "widget_start" });
    }

    // A session already blocked when the widget starts, or one that becomes
    // blocked without a request of its own, still gets the alert pose.
    onState_Changed: {
        if (root.state_ === "blocked")
            root.react("alert");
        else if (root.state_ === "error")
            root.react("annoyed");
    }

    // ── The data layer, the art, the sounds ──────────────────────────────────
    Daemon {
        id: daemon
    }

    Units {
        id: units
    }

    Sounds {
        id: sounds
        paths: daemon.soundPaths
        muted: Plasmoid.configuration.muted
    }

    // ── Reactions and the panel's mood ───────────────────────────────────────
    // compactRepresentation is an inline component: its items are not visible
    // from here, so a reaction travels as a signal the panel listens to.
    signal reaction(string mood)

    function react(mood) {
        root.asleep = false;
        reaction(String(mood));
    }

    Connections {
        target: daemon

        function onReaction(mood) {
            root.react(String(mood));
        }

        function onRequestArrived(request) {
            root.handleRequest(request);
        }

        // The cards that are on screen, as ids: the scenario tests use this to
        // see a card leave on Resolved without depending on delegate reuse.
        function onRequestsChanged() {
            const ids = [];
            for (let i = 0; i < daemon.requests.length; ++i)
                ids.push(String(daemon.requests[i].id));
            daemon.note({ ev: "cards", ids: ids });
        }

        function onSummaryChanged() {
            // A finish is the rise of "done and not yet looked at"; the daemon's
            // own Reaction signal is for the moods, this is for the sound.
            if (root.summaryReady && daemon.summary.unseen > root.lastUnseen) {
                root.asleep = false;
                root.react("happy");
                sounds.play("done");
            }
            root.summaryReady = true;
            root.lastUnseen = daemon.summary.unseen;
        }
    }

    property int lastUnseen: 0
    property bool summaryReady: false

    /** A request arrived: open the popup, show the card, notify if it cannot. */
    function handleRequest(request) {
        root.asleep = false;
        root.page = "home";
        root.expanded = true;
        sounds.play("request");
        const id = request && request.id ? String(request.id) : "";
        notifyTimer.restart();
        root.pendingNotify = id;
    }

    property string pendingNotify: ""

    Timer {
        id: notifyTimer
        interval: 700
        onTriggered: {
            if (root.expanded && root.page === "home")
                return;
            if (root.pendingNotify !== "" && root.alertedFor[root.pendingNotify] === true)
                return;
            root.alertedFor[root.pendingNotify] = true;
            daemon.note({ ev: "notification", id: root.pendingNotify });
            alert.sendEvent();
        }
    }

    // One action only: Open. Allow and Deny exist only on the card.
    Notification {
        id: alert
        componentName: "coucou-panel"
        eventId: "coucou-request"
        title: i18n("Coucou")
        text: i18n("An agent is waiting for you")
        iconName: "dialog-warning"
        autoDelete: true
        actions: [
            NotificationAction {
                label: i18n("Open")
                onActivated: {
                    root.page = "home";
                    root.expanded = true;
                }
            }
        ]
    }

    Timer {
        interval: 30000
        repeat: true
        running: true
        onTriggered: {
            const sleepy = Logic.isAsleep(daemon.lastActivityMs, Date.now());
            if (sleepy !== root.asleep)
                root.asleep = sleepy;
        }
    }

    // ── The panel ────────────────────────────────────────────────────────────
    compactRepresentation: MouseArea {
        Layout.minimumWidth: compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2
        hoverEnabled: true
        onClicked: root.expanded = !root.expanded

        RowLayout {
            id: compactRow
            anchors.centerIn: parent
            height: parent.height
            spacing: Kirigami.Units.smallSpacing

            Companion {
                id: panelCompanion
                visible: ready
                Layout.preferredWidth: implicitWidth
                Layout.fillHeight: true
                animations: units.art[root.mogUnit] ? units.art[root.mogUnit].animations : null
                sheetBase: units.art[root.mogUnit] ? units.art[root.mogUnit].base : ""
                labState: root.state_
                asleep: root.asleep
                iconFit: true
                // Wide effects must not paint over the panel's other widgets.
                clip: true
                Layout.minimumWidth: height * 1.1
                Connections {
                    target: root
                    function onReaction(mood) { panelCompanion.react(String(mood)) }
                }
            }

            StateDot {
                token: !daemon.registered ? "disabled" : Logic.dotFor(root.state_, root.asleep)
            }

            PlasmaComponents.Label {
                visible: root.panelMode !== "none"
                text: String(root.panelCount)
                font.bold: root.panelMode === "waiting"
                color: root.panelMode === "waiting" ? Kirigami.Theme.negativeTextColor
                                                    : Kirigami.Theme.textColor
            }
        }
    }

    // ── The popup ────────────────────────────────────────────────────────────
    fullRepresentation: PlasmaExtras.Representation {
        id: popup

        Layout.minimumWidth: Kirigami.Units.gridUnit * 24
        Layout.minimumHeight: Kirigami.Units.gridUnit * 26
        Layout.preferredWidth: Kirigami.Units.gridUnit * 42
        Layout.preferredHeight: Kirigami.Units.gridUnit * 44
        Layout.maximumWidth: Kirigami.Units.gridUnit * 60
        Layout.maximumHeight: Kirigami.Units.gridUnit * 60

        header: PlasmaExtras.PlasmoidHeading {
            contentItem: RowLayout {
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.ToolButton {
                    text: i18n("Home")
                    icon.name: "go-home"
                    display: PlasmaComponents.AbstractButton.TextBesideIcon
                    checkable: true
                    autoExclusive: true
                    checked: root.page === "home"
                    onClicked: root.page = "home"
                }
                PlasmaComponents.ToolButton {
                    text: i18n("Chat")
                    icon.name: "comment"
                    display: PlasmaComponents.AbstractButton.TextBesideIcon
                    checkable: true
                    autoExclusive: true
                    checked: root.page === "chat"
                    onClicked: root.page = "chat"
                }
                PlasmaComponents.ToolButton {
                    text: i18n("Drop")
                    icon.name: "document-send"
                    display: PlasmaComponents.AbstractButton.TextBesideIcon
                    checkable: true
                    autoExclusive: true
                    checked: root.page === "drop"
                    onClicked: root.page = "drop"
                }
                PlasmaComponents.ToolButton {
                    text: i18n("New session")
                    icon.name: "list-add"
                    display: PlasmaComponents.AbstractButton.TextBesideIcon
                    checkable: true
                    autoExclusive: true
                    checked: root.page === "new"
                    onClicked: root.page = "new"
                }

                Item { Layout.fillWidth: true }

                PlasmaComponents.ToolButton {
                    icon.name: Plasmoid.configuration.muted ? "audio-volume-muted" : "audio-volume-high"
                    text: Plasmoid.configuration.muted ? i18n("Sound off") : i18n("Sound on")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: Plasmoid.configuration.muted = !Plasmoid.configuration.muted
                }
                PlasmaComponents.ToolButton {
                    icon.name: "window-pin"
                    text: root.pinned ? i18n("Unpin") : i18n("Keep open")
                    checkable: true
                    checked: root.pinned
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: Plasmoid.configuration.pinned = !Plasmoid.configuration.pinned
                }
                PlasmaComponents.ToolButton {
                    icon.name: "configure"
                    text: i18n("Settings")
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: Plasmoid.internalAction("configure").trigger()
                }
            }
        }

        contentItem: ColumnLayout {
            spacing: 0

            // Every waiting request has its own card, oldest first. All of them
            // are on screen, so each can say Shown and each is answered on its
            // own; the card that has waited longest owns the keyboard.
            PlasmaComponents.ScrollView {
                id: cardScroll
                Layout.fillWidth: true
                // The viewport is sized by how many cards there are, never by
                // the cards' own height: a ScrollView whose height follows its
                // content fights its scroll bar over the width.
                Layout.preferredHeight: visible
                    ? Math.min(Kirigami.Units.gridUnit * 14 * daemon.requests.length,
                               Kirigami.Units.gridUnit * 26)
                    : 0
                visible: daemon.requests.length > 0
                clip: true
                // Cards wrap; a horizontal scroll bar here only fights the vertical one.
                Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

                Column {
                    id: cardColumn
                    width: cardScroll.availableWidth
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: daemon.requests

                        ApprovalCard {
                            required property var modelData
                            required property int index
                            width: cardColumn.width
                            request: modelData
                            session: daemon.byId[modelData.session] !== undefined
                                     ? daemon.byId[modelData.session] : null
                            popupOpen: root.expanded && root.page === "home"
                            queueIndex: index
                            queueCount: daemon.requests.length
                            keyboardCard: index === 0
                            shownAtMs: daemon.shownAtFor(modelData.id)
                            onShowed: function (requestId) { daemon.shown(requestId) }
                            onDecision: function (requestId, decision, evidence) {
                                daemon.decide(requestId, decision, evidence);
                            }
                            onAnswered: function (requestId, answers, evidence) {
                                daemon.answer(requestId, answers, evidence);
                            }
                            onHandBackRequested: function (requestId) { daemon.handBack(requestId) }
                        }
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                Loader {
                    anchors.fill: parent
                    active: root.page === "home"
                    sourceComponent: homePage
                }
                Loader {
                    anchors.fill: parent
                    active: root.page === "detail"
                    sourceComponent: detailPage
                }
                Loader {
                    anchors.fill: parent
                    active: root.page === "new"
                    sourceComponent: newSessionPage
                }
                Loader {
                    anchors.fill: parent
                    active: root.page === "chat"
                    sourceComponent: chatPage
                }
                Loader {
                    anchors.fill: parent
                    active: root.page === "drop"
                    sourceComponent: dropPage
                }
            }
        }
    }

    Component {
        id: homePage
        HomePage {
            daemon: daemon
            units: units
            onOpenSession: function (sessionId) { root.openSession(sessionId) }
            onStartService: daemon.startService()
        }
    }

    Component {
        id: detailPage
        SessionDetail {
            daemon: daemon
            sessionId: root.detailId
            onBack: root.page = "home"
            onSounded: function (kind) { sounds.play(String(kind)) }
        }
    }

    Component {
        id: newSessionPage
        NewSessionPage {
            daemon: daemon
            onBack: root.page = "home"
            onLaunched: {
                root.page = "home";
                daemon.note({ ev: "page", page: "home", after: "launch" });
            }
        }
    }

    Component {
        id: chatPage
        PlaceholderPage {
            title: i18n("Chat")
            iconName: "comment"
        }
    }

    Component {
        id: dropPage
        PlaceholderPage {
            title: i18n("Drop")
            iconName: "document-send"
        }
    }

    function openSession(sessionId) {
        root.detailId = String(sessionId);
        root.page = "detail";
    }

    onExpandedChanged: {
        if (root.expanded) {
            daemon.wantsTree = true;
            if (daemon.registered)
                daemon.loadHarnesses();
            if (root.page === "home" && daemon.requests.length > 0)
                notifyTimer.stop();
        } else {
            daemon.wantsTree = false;
        }
    }
}
