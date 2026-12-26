// Coucou as a native Plasma widget.
//
// In the panel: the companion (Mog by default, from Mission Control's art)
// acting out the overall state, a state dot and the count of sessions — or of
// those waiting on you. The popup has a larger companion, a native header
// (Home, Chat, Drop, New session, then walk-on-desktop, sound, pin, settings),
// the waiting card on top of Home, the sessions tree, a session page and the
// launch form. Chat and Drop are Phase 3 placeholders. The companion can also
// walk on the desktop in a layer-shell window of this same process.
//
// Nothing here decides an approval: see ApprovalCard.

// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import QtQuick.Controls as Controls
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import org.kde.notification
import "../code/logic.js" as Logic
import "../code/approvals.js" as Approvals
import "../code/anim.js" as Anim
import "../code/actor.js" as Actor
import "../code/drop.js" as Drop
import "../code/voice.js" as Voice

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
    property int lastUnseen: 0
    property bool summaryReady: false

    // Files from a real drag: they open the drop sheet, they are never sent
    // anywhere until the user picks a destination and confirms it.
    property var droppedFiles: []
    // The last share link, shown with its "anyone with the link" notice.
    property string shareUrl: ""
    property string sharePath: ""
    property bool shareNotice: false
    // What became of the last "Always allow" click.
    property string ruleNotice: ""
    property string ruleNoticeKind: "info"

    // Where a dictation would go from the page the user is on.
    readonly property string dictationTarget: Voice.targetFor(root.page, root.detailId)
    readonly property string voicePhase: Voice.stateOf(daemon.voiceStatus)

    // full | calm | off: people who find motion distracting can have less of it.
    readonly property string animationLevel: Anim.levelName(Plasmoid.configuration.animation)

    // The companion the user picked; the daemon's dir is the leader's only.
    readonly property string companionSetting: String(Plasmoid.configuration.companion
                                                    || "mog")
    readonly property string daemonCompanionDir: (daemon.companion.companion
                                                  && daemon.companion.companion.dir)
        ? String(daemon.companion.companion.dir) : ""
    readonly property string companionDir: Anim.resolveCompanion(root.companionSetting,
                                                                 units.party,
                                                                 root.daemonCompanionDir)
    readonly property var panelArt: units.art[root.companionDir]

    // The overall state: the daemon's Companion when it answers, the model
    // otherwise. A finish or an error only exists in the model (the Companion
    // shape has three states), so those two still come from there.
    readonly property string modelState: Logic.overallState(daemon.sessions, daemon.requests.length)
    readonly property string state_: {
        if (root.modelState === "done" || root.modelState === "error")
            return root.modelState;
        const fromDaemon = String(daemon.companion.state || "");
        return ["blocked", "working", "idle", "done", "error"].indexOf(fromDaemon) >= 0
            ? fromDaemon : root.modelState;
    }

    readonly property int panelCount: Logic.panelCount(daemon.summary)
    readonly property string panelMode: Logic.panelMode(daemon.summary)

    ScreenLock {
        id: screenLock
    }

    // No animation while the screen is locked; nothing can be seen anyway.
    readonly property bool animationsAllowed: !(screenLock.known && screenLock.active)
    onAnimationsAllowedChanged: daemon.note({ ev: "screen", locked: !root.animationsAllowed })
    // The panel's own window: false while the panel is hidden (auto-hide).
    readonly property bool panelOnScreen: (root.Window.window ? root.Window.window.visible : true)
                                           && root.visible
    // The panel's screen and thickness, for the desktop companion.
    readonly property var panelScreen: root.screenOfPanel()
    readonly property string panelSide: Anim.panelSide(Plasmoid.location)

    /** The panel's screen width: the screen itself, else Plasma's rect, else the item's. */
    readonly property real panelScreenWidth: {
        if (root.panelScreen)
            return root.panelScreen.width;
        const geometry = root.screenGeometry;
        if (geometry && geometry.width > 0)
            return geometry.width;
        return root.Screen.width > 0 ? root.Screen.width
                                     : Math.round(Kirigami.Units.gridUnit * 60);
    }

    /**
     * The panel's thickness, so the desktop companion stands above it rather
     * than on it: the gap between the screen and the area Plasma leaves free.
     * plasmawindowed has none of these, so the window's own size is the panel.
     */
    readonly property int panelThickness: {
        const geometry = root.screenGeometry;
        const free = root.availableScreenRect;
        if (geometry && free && geometry.width > 0 && free.height > 0) {
            if (root.panelSide === "bottom")
                return Math.max(0, Math.round(geometry.y + geometry.height
                                              - (free.y + free.height)));
            if (root.panelSide === "top")
                return Math.max(0, Math.round(free.y - geometry.y));
            if (root.panelSide === "left")
                return Math.max(0, Math.round(free.x - geometry.x));
            return Math.max(0, Math.round(geometry.x + geometry.width
                                          - (free.x + free.width)));
        }
        if (!root.Window.window)
            return 0;
        return (root.panelSide === "left" || root.panelSide === "right")
            ? Math.round(root.Window.window.width) : Math.round(root.Window.window.height);
    }
    readonly property bool desktopWanted: Plasmoid.configuration.desktopCompanion
    // The desktop companion never covers the popup, so it can never cover a
    // request card either.
    readonly property bool desktopShown: root.desktopWanted && !root.expanded

    /**
     * The QScreen the panel is on, for the layer-shell window. Only the panel
     * window carries a QScreen the layer-shell property accepts; when there is
     * none (plasmawindowed has no panel window) the window stays on Qt's
     * default screen rather than being put on a guessed one.
     */
    function screenOfPanel() {
        const window = root.Window.window;
        // qmllint disable missing-property
        return window ? window.screen : null;
        // qmllint enable missing-property
    }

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
        units.load(root.companionDir);
        units.loadParty();
        sounds.muted = Plasmoid.configuration.muted;
        daemon.note({ ev: "widget_start", animation: root.animationLevel });
        daemon.note({ ev: "panel_geom", hasWindow: root.Window.window !== null,
                      hasScreen: root.panelScreen !== null,
                      screenWidth: Math.round(root.panelScreenWidth),
                      thickness: root.panelThickness });
    }

    onCompanionDirChanged: {
        units.load(root.companionDir);
        daemon.note({ ev: "companion_dir", dir: root.companionDir });
    }

    // Tell the daemon the choice when it is a real change; the config already
    // holds it, so a daemon that refuses (or is absent) changes nothing.
    onCompanionSettingChanged: daemon.setCompanion(root.companionDir)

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

    Look {
        id: looks
        palette: Plasmoid.configuration.palette
        textFont: Plasmoid.configuration.textFont
        monoFont: Plasmoid.configuration.monoFont
        textSize: Plasmoid.configuration.textSize
        lineSpacing: Plasmoid.configuration.lineSpacing
        groundOpacity: Plasmoid.configuration.groundOpacity
    }

    Units {
        id: units
        configured: daemon.settings.missionControl || []
    }

    Sounds {
        id: sounds
        paths: daemon.soundPaths
        muted: Plasmoid.configuration.muted
    }

    // ── Reactions and the panel's mood ───────────────────────────────────────
    // compactRepresentation is an inline component: its items are not visible
    // from here, so a reaction travels as a signal the panel listens to. The
    // popup and the desktop companion listen to the same signal.
    signal reaction(string mood)
    signal celebrate()

    function react(mood) {
        // The daemon's sleep is the character resting; waking it here would
        // stand it up until the next idle tick.
        if (String(mood) !== "sleep")
            root.asleep = false;
        reaction(String(mood));
    }

    function playMoodSound(mood) {
        const kind = Anim.MOOD_SOUNDS[String(mood)];
        if (kind !== undefined)
            sounds.play(String(kind));
    }

    /** Files dragged onto the panel or the popup: show the sheet, send nothing. */
    function takeDrop(urls) {
        const paths = Drop.pathsFromUrls(urls);
        if (paths.length === 0)
            return;
        root.addDroppedFiles(paths);
        root.page = "drop";
        root.expanded = true;
        daemon.note({ ev: "drop", files: paths.length });
    }

    function addDroppedFiles(paths) {
        const merged = root.droppedFiles.slice();
        (paths || []).forEach(function (path) {
            const clean = Drop.pathFromUrl(path);
            if (clean !== "" && merged.indexOf(clean) < 0)
                merged.push(clean);
        });
        root.droppedFiles = merged;
    }

    /** The clipboard belongs to QML, not the daemon. */
    function copyText(text) {
        clipboard.text = String(text === undefined || text === null ? "" : text);
        clipboard.selectAll();
        clipboard.copy();
    }

    // Off screen; it owns the selection for a copy.
    TextEdit {
        id: clipboard
        visible: false
        width: 1
        height: 1
    }

    Timer {
        id: shareTimer
        interval: 6000
        onTriggered: root.shareNotice = false
    }

    Timer {
        id: ruleNoticeTimer
        interval: 7000
        onTriggered: root.ruleNotice = ""
    }

    function showRuleResult(reply) {
        root.ruleNotice = Approvals.alwaysText(reply);
        root.ruleNoticeKind = reply && reply.allowed === true
            ? (reply.rule ? "info" : "warning") : "error";
        ruleNoticeTimer.restart();
    }

    Connections {
        target: daemon

        function onReaction(mood) {
            root.react(String(mood));
        }

        function onRegisteredChanged() {
            // A daemon that came back gets the current choice, so the panel and
            // the daemon agree again without the user doing anything.
            if (daemon.registered)
                daemon.setCompanion(root.companionDir);
        }

        function onFilesOffered(paths) {
            root.addDroppedFiles(paths);
            root.page = "drop";
            root.expanded = true;
        }
        // The screen edge is a toggle, like Overview's: reach it again to close.
        function onRevealAsked(edge) {
            root.expanded = !root.expanded;
        }
        function onRequestArrived(request) {
            root.handleRequest(request);
        }

        function onShareLinkReady(url, path) {
            root.shareUrl = String(url);
            root.sharePath = String(path);
            root.copyText(root.shareUrl);
            root.shareNotice = true;
            shareTimer.restart();
        }

        function onChatReplied() {
            sounds.play("done");
        }

        function onChatReplyFailed() {
            sounds.play("error");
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
                root.celebrate();
            }
            root.summaryReady = true;
            root.lastUnseen = daemon.summary.unseen;
        }
    }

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
    // A file is being held over the panel strip.
    property bool dragOver: false

    compactRepresentation: Item {
        id: strip
        readonly property bool wide: Plasmoid.configuration.dropStrip
                                     && Plasmoid.formFactor === PlasmaCore.Types.Horizontal
        Layout.minimumWidth: compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2
        // The drop strip: as wide as the panel lets it be, beside its spacers.
        Layout.fillWidth: strip.wide
        Layout.preferredWidth: strip.wide ? Kirigami.Units.gridUnit * 40 : Layout.minimumWidth

        // Only the icon answers clicks; the rest of the strip stays the panel's.
        MouseArea {
            id: iconArea
            anchors.centerIn: parent
            width: compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2
            height: parent.height
            hoverEnabled: true
            onClicked: root.expanded = !root.expanded
        }

        // A file dragged up to the strip: it lights, and after a short hover
        // the Drop page opens under it so the drag can go on into it. A file
        // let go on the strip itself is taken at once. Nothing is copied or
        // sent before the user chooses where it goes.
        DropArea {
            anchors.fill: parent
            onEntered: function (drag) {
                if (!drag.hasUrls)
                    return;
                root.dragOver = true;
                springOpen.restart();
            }
            onExited: { root.dragOver = false; springOpen.stop(); }
            onDropped: function (drop) {
                root.dragOver = false;
                springOpen.stop();
                root.takeDrop(drop.urls);
            }
        }
        Timer {
            id: springOpen
            interval: 350
            onTriggered: {
                root.page = "drop";
                root.expanded = true;
            }
        }

        // The light: a gold line along the panel's lower edge, brightest under
        // the pointer's way in, and a soft wash above it.
        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 2.5
            radius: 1.25
            opacity: root.dragOver ? 1 : 0
            Behavior on opacity { OpacityAnimator { duration: 140 } }
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.alpha("#f5c542", 0) }
                GradientStop { position: 0.5; color: "#f5c542" }
                GradientStop { position: 1; color: Qt.alpha("#f5c542", 0) }
            }
        }
        Rectangle {
            anchors.fill: parent
            opacity: root.dragOver ? 1 : 0
            Behavior on opacity { OpacityAnimator { duration: 140 } }
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.alpha("#f5c542", 0) }
                GradientStop { position: 1; color: Qt.alpha("#f5c542", 0.18) }
            }
        }
        Text {
            visible: strip.wide && root.dragOver
            anchors.left: compactRow.right
            anchors.leftMargin: Kirigami.Units.largeSpacing
            anchors.verticalCenter: parent.verticalCenter
            text: i18n("Drop it here, kupo!")
            color: "#f5c542"
            font.pixelSize: Math.round(parent.height * 0.42)
            font.weight: Font.DemiBold
        }

        RowLayout {
            id: compactRow
            anchors.centerIn: parent
            height: parent.height
            spacing: Kirigami.Units.smallSpacing

            Companion {
                id: panelCompanion
                tag: "panel"
                visible: ready
                Layout.preferredWidth: implicitWidth
                Layout.fillHeight: true
                animations: root.panelArt ? root.panelArt.animations : null
                sheetBase: root.panelArt ? root.panelArt.base : ""
                state_: root.dragOver ? "blocked" : root.state_
                asleep: root.asleep && !root.dragOver
                level: root.animationLevel
                playing: root.animationsAllowed && root.panelOnScreen
                iconFit: true
                // Wide effects must not paint over the panel's other widgets.
                clip: true
                Layout.minimumWidth: height * 1.1
                Connections {
                    target: root
                    function onReaction(mood) {
                        panelCompanion.react(String(mood));
                        root.playMoodSound(String(mood));
                    }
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

    // ── The desktop companion ────────────────────────────────────────────────
    Loader {
        active: root.desktopWanted
        sourceComponent: desktopCompanion

        onLoaded: {
            if (item)
                daemon.note({ ev: "desktop_window", on: true });
        }
    }

    Component {
        id: desktopCompanion

        DesktopCompanion {
            id: desktopPet
            animations: root.panelArt ? root.panelArt.animations : null
            sheetBase: root.panelArt ? root.panelArt.base : ""
            state_: root.state_
            asleep: root.asleep
            level: root.animationLevel
            allowed: root.animationsAllowed
            shown: root.desktopShown
            panelSide: root.panelSide
            panelThickness: root.panelThickness
            desktopScreen: root.panelScreen
            screenWidth: Math.round(root.panelScreenWidth)
            characterSize: Math.round(Kirigami.Units.gridUnit * 5)
            onPoked: {
                sounds.play("slap");
                root.playMoodSound("poke");
            }
            onPokeDizzy: sounds.play("dizzy")

            Connections {
                target: root
                function onReaction(mood) {
                    desktopPet.react(String(mood));
                }
                function onCelebrate() {
                    desktopPet.celebrate();
                }
            }

            Connections {
                target: daemon
                function onRequestArrived(request) {
                    desktopPet.startle();
                }
            }
        }
    }

    // ── The popup ────────────────────────────────────────────────────────────
    fullRepresentation: PlasmaExtras.Representation {
        id: popup

        // The popup's own background is Plasma's (the theme's dialog frame, with
        // the compositor's blur behind it). It is the window's first item: fading
        // it lets more of the blurred desktop through. Nothing else is touched,
        // and a Plasma that arranges its popup differently is left as it is.
        readonly property real backdrop: Math.max(0, Math.min(100, Plasmoid.configuration.popupOpacity)) / 100
        function applyBackdrop() {
            const w = popup.Window.window;
            if (!w || !w.contentItem || w.contentItem.children.length === 0)
                return;
            const first = w.contentItem.children[0];
            if (String(first).indexOf("DialogBackground") >= 0)
                first.opacity = popup.backdrop;
        }
        onBackdropChanged: popup.applyBackdrop()
        onVisibleChanged: {
            if (visible) {
                Qt.callLater(popup.applyBackdrop);
                Qt.callLater(popup.findFrame);
            } else {
                // Closed: nothing is watching, so the window takes its real size now.
                glide.stop();
                letGo.stop();
                popup.shown = popup.goal;
                popup.tall = popup.goal;
            }
        }
        Window.onWindowChanged: { Qt.callLater(popup.applyBackdrop); Qt.callLater(popup.findFrame); }

        // ── As tall as the page needs ────────────────────────────────────────
        // Each page says how tall its content is (`wantedHeight`); the popup
        // takes that plus its own header and banners, between a floor and what
        // the screen allows.
        //
        // Resizing a popup window frame by frame stutters (the shell lays it out
        // and places it again each time), so the window changes size once and
        // the motion happens inside it: `tall` is the window's height, `shown`
        // the height that is drawn. The popup's background (Plasma's dialog
        // frame, the window's first item) is held at `shown`, and the page is
        // padded to match. Growing: the window grows at once, unseen, and the
        // background follows smoothly. Shrinking: the background shrinks, then
        // the window. Only for a popup hanging from a top panel; elsewhere the
        // window just changes size.
        readonly property bool autoHeight: Plasmoid.configuration.autoHeight
        readonly property real floorHeight: Kirigami.Units.gridUnit * 15
        readonly property real ceilingHeight: Math.max(floorHeight, Math.min(Kirigami.Units.gridUnit * 60,
                                                       (Screen.desktopAvailableHeight || 1080) - Kirigami.Units.gridUnit * 5))
        readonly property bool glides: popup.autoHeight && root.animationLevel !== "off"
                                       && Plasmoid.location === PlasmaCore.Types.TopEdge && popup.frameItem !== null
        property real tall: Kirigami.Units.gridUnit * 44
        property real shown: tall
        // How much of the window is not drawn right now.
        readonly property real spare: popup.glides ? Math.max(0, popup.tall - popup.shown) : 0
        // What is around the page inside the popup (header, cards, notices).
        readonly property real chrome: Math.max(0, popup.height - popup.spare - pageHost.height)
        bottomPadding: popup.spare

        property var frameItem: null
        function findFrame() {
            const w = popup.Window.window;
            const first = w && w.contentItem && w.contentItem.children.length > 0 ? w.contentItem.children[0] : null;
            popup.frameItem = first !== null && String(first).indexOf("DialogBackground") >= 0 ? first : null;
            popup.holdFrame();
        }
        // The frame's height is ours to set; the window sets it back whenever it
        // is resized, so it is put right again each time it moves.
        function holdFrame() {
            const w = popup.Window.window;
            if (!popup.frameItem || !w)
                return;
            const want = popup.glides ? Math.max(1, w.height - popup.spare) : w.height;
            if (Math.abs(popup.frameItem.height - want) > 0.5)
                popup.frameItem.height = want;
        }
        onSpareChanged: popup.holdFrame()
        onGlidesChanged: popup.holdFrame()
        Connections {
            target: popup.frameItem
            function onHeightChanged() { popup.holdFrame() }
        }
        Connections {
            target: popup.Window.window
            function onHeightChanged() { popup.holdFrame() }
        }

        NumberAnimation {
            id: glide
            target: popup
            property: "shown"
            duration: 280
            easing.type: Easing.OutCubic
            // After shrinking, the window still holds the room it no longer shows.
            // It lets go of it later, once things are still: going back and forth
            // between pages then never resizes the window while anything moves.
            onFinished: letGo.restart()
        }
        Timer {
            id: letGo
            interval: 900
            onTriggered: {
                if (!glide.running && !fitSoon.running && popup.tall > popup.goal) {
                    popup.shown = popup.goal;
                    popup.tall = popup.goal;
                }
            }
        }
        // A click in the room that is held but not drawn is a click outside.
        MouseArea {
            parent: popup
            z: 100
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: popup.spare
            visible: popup.spare > 1
            onClicked: root.expanded = false
        }
        property real goal: tall
        function fit() {
            if (!popup.autoHeight)
                return;
            const wants = pageHost.wants > 0 ? pageHost.wants : Kirigami.Units.gridUnit * 38;
            const next = Math.round(Math.max(popup.floorHeight, Math.min(popup.ceilingHeight, popup.chrome + wants)));
            // Small changes (a line more or less) are not worth moving for.
            if (Math.abs(next - popup.goal) < Kirigami.Units.gridUnit * 1.2 && next !== popup.floorHeight && next !== popup.ceilingHeight)
                return;
            popup.goal = next;
            letGo.stop();
            if (!popup.glides || !popup.visible) {
                glide.stop();
                popup.tall = next;
                popup.shown = next;
                return;
            }
            glide.stop();
            glide.from = popup.shown;
            glide.to = next;
            // Room first when growing: the window resizes, unseen, and the frame
            // starts once that has landed, so the two never share a frame.
            if (next > popup.tall) {
                popup.tall = next;
                afterResize.restart();
            } else {
                afterResize.stop();
                glide.start();
            }
        }
        Timer { id: afterResize; interval: 50; onTriggered: glide.start() }
        // A new page: fit to it, and let it be seen as the frame starts to move.
        function fitPage() {
            popup.fit();
            if (pageBody.opacity < 1)
                arrive.start();
        }
        // A pause, so a page that is still filling in settles before anything moves.
        Timer { id: fitSoon; interval: 140; onTriggered: popup.fit() }

        Layout.minimumWidth: Kirigami.Units.gridUnit * 24
        Layout.minimumHeight: popup.autoHeight ? popup.tall : Kirigami.Units.gridUnit * 26
        Layout.preferredWidth: Kirigami.Units.gridUnit * 42
        Layout.preferredHeight: popup.autoHeight ? popup.tall : Kirigami.Units.gridUnit * 44
        Layout.maximumWidth: Kirigami.Units.gridUnit * 60
        Layout.maximumHeight: popup.autoHeight ? popup.tall : Kirigami.Units.gridUnit * 60

        header: PlasmaExtras.PlasmoidHeading {
            contentItem: RowLayout {
                spacing: Kirigami.Units.smallSpacing

                NavButton {
                    mark: "home"
                    name: i18n("Home")
                    current: root.page === "home" || root.page === "detail"
                    badge: daemon.summary ? Number(daemon.summary.waiting || 0) : 0
                    onChosen: root.page = "home"
                }
                NavButton {
                    mark: "lab"
                    name: i18n("Mission Control")
                    // Hidden once the daemon says it does not serve Lab1;
                    // shown before the first read, which is what finds out.
                    visible: daemon.labState !== "absent"
                    current: root.page === "lab"
                    onChosen: root.page = "lab"
                }
                // Hidden when the daemon says it does not serve Chat1: no
                // button that opens a page the daemon cannot fill.
                NavButton {
                    mark: "chat"
                    name: i18n("Chat")
                    visible: daemon.chatState === "ok"
                    current: root.page === "chat"
                    onChosen: root.page = "chat"
                }
                NavButton {
                    mark: "drop"
                    name: i18n("Drop files")
                    current: root.page === "drop"
                    badge: root.droppedFiles.length
                    onChosen: root.page = "drop"
                }
                NavButton {
                    mark: "new"
                    name: i18n("New session")
                    current: root.page === "new"
                    onChosen: root.page = "new"
                }
                NavButton {
                    mark: "recap"
                    name: i18n("Recap")
                    current: root.page === "recap"
                    onChosen: root.page = "recap"
                }
                NavButton {
                    mark: "links"
                    name: i18n("Integrations")
                    current: root.page === "links"
                    onChosen: root.page = "links"
                }

                // Dictation into the chat or the session that is open; the
                // button is only live where the text has somewhere to land.
                PlasmaComponents.ToolButton {
                    id: micButton
                    visible: daemon.voiceAvailable
                    icon.name: root.voicePhase === "idle" ? "audio-input-microphone"
                                                         : "media-playback-stop"
                    text: root.voicePhase !== "idle" ? i18n("Stop dictation")
                          : (root.dictationTarget === ""
                             ? i18n("Open a chat or a session to dictate into it")
                             : i18n("Dictate"))
                    display: PlasmaComponents.AbstractButton.IconOnly
                    // While transcribing there is nothing to stop; the result
                    // arrives on its own.
                    enabled: root.voicePhase === "recording"
                             || (root.voicePhase !== "transcribing"
                                 && root.dictationTarget !== "")
                    onClicked: daemon.toggleDictation(root.dictationTarget)
                }
                PlasmaComponents.Label {
                    visible: daemon.voiceAvailable && root.voicePhase !== "idle"
                    text: root.voicePhase === "recording" ? i18n("Recording…")
                                                          : i18n("Transcribing…")
                    color: Kirigami.Theme.negativeTextColor
                }

                Item { Layout.fillWidth: true }

                // The desktop companion, off by default (a switch, remembered).
                PlasmaComponents.ToolButton {
                    icon.name: "go-jump"
                    text: i18n("Walk on the desktop")
                    checkable: true
                    checked: Plasmoid.configuration.desktopCompanion
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: {
                        Plasmoid.configuration.desktopCompanion = checked;
                        daemon.note({ ev: "desktop_window", on: checked });
                    }
                }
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
                PlasmaComponents.ToolButton {
                    icon.name: "application-menu"
                    text: i18n("More")
                    visible: daemon.voiceAvailable
                    display: PlasmaComponents.AbstractButton.IconOnly
                    onClicked: moreMenu.open()
                }
            }
        }

        contentItem: Item {
            // A file dragged anywhere on the popup body opens the sheet.
            DropArea {
                anchors.fill: parent
                onDropped: function (drop) {
                    root.takeDrop(drop.urls);
                }
            }

            ColumnLayout {
            anchors.fill: parent
            spacing: 0

            // A share link exists only after the user clicked; say plainly that
            // it can be opened by others, and show it so it can be copied again.
            Notice {
                Layout.fillWidth: true
                visible: root.shareNotice
                kind: "info"
                text: i18n("Link copied. Anyone with the link may be able to open this file.")
                actionText: i18n("Copy again")
                onActionTriggered: root.copyText(root.shareUrl)
            }

            // The outcome of "Always allow…", kept outside the card: the card
            // closes as soon as the daemon resolves the request.
            Notice {
                Layout.fillWidth: true
                visible: root.ruleNotice !== ""
                kind: root.ruleNoticeKind
                text: root.ruleNotice
            }

            Notice {
                Layout.fillWidth: true
                visible: daemon.voiceNotice === "hex-missing"
                kind: "warning"
                text: i18n("Hex is not running, so dictation is unavailable.")
                actionText: i18n("Open Hex")
                onActionTriggered: daemon.openHex()
            }

            Notice {
                Layout.fillWidth: true
                visible: daemon.voiceNotice === "no-target"
                kind: "info"
                text: i18n("Open a chat or a session first; the dictation goes there.")
            }

            Notice {
                Layout.fillWidth: true
                visible: daemon.voiceError !== ""
                kind: "error"
                text: daemon.voiceError
            }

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
                            look: looks.look
                            onShowed: function (requestId) { daemon.shown(requestId) }
                            onDecision: function (requestId, decision, evidence) {
                                daemon.decide(requestId, decision, evidence);
                            }
                            onAnswered: function (requestId, answers, evidence) {
                                daemon.answer(requestId, answers, evidence);
                            }
                            onHandBackRequested: function (requestId) { daemon.handBack(requestId) }
                            onAlwaysAllowRequested: function (requestId, evidence) {
                                daemon.decideAlways(requestId, evidence, function (reply) {
                                    root.showRuleResult(reply);
                                });
                            }
                            onAnsweredText: function (requestId, text, evidence) {
                                daemon.answerText(requestId, text, evidence);
                            }
                        }
                    }
                }
            }

            Item {
                id: pageHost
                Layout.fillWidth: true
                Layout.fillHeight: true

                // How tall the page on show wants to be; 0 when it does not say.
                readonly property var shown: root.page === "home" ? homeLoader.item
                                           : root.page === "detail" ? detailLoader.item
                                           : root.page === "new" ? newLoader.item
                                           : root.page === "chat" ? chatLoader.item
                                           : root.page === "drop" ? dropLoader.item
                                           : root.page === "lab" ? labLoader.item
                                           : root.page === "recap" ? recapLoader.item
                                           : root.page === "links" ? linksLoader.item
                                           : voiceLoader.item
                readonly property real wants: pageHost.shown && pageHost.shown.wantedHeight !== undefined
                                              ? Number(pageHost.shown.wantedHeight) : 0
                // A page that only changed its mind about its height waits a moment
                // (it may still be filling in); a new page is fitted at once, and
                // stays unseen until the frame starts to move for it.
                onWantsChanged: fitSoon.restart()
                onShownChanged: {
                    fitSoon.stop();
                    if (root.animationLevel !== "off") {
                        arrive.stop();
                        pageBody.opacity = 0;
                    }
                    Qt.callLater(popup.fitPage);
                }
                clip: true

                // The page itself is laid out at the height it will end at, from
                // the first frame: the moving frame uncovers it, it never reflows
                // on the way.
                Item {
                    id: pageBody
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    height: popup.autoHeight ? Math.max(1, popup.goal - popup.chrome) : parent.height

                    OpacityAnimator { id: arrive; target: pageBody; to: 1; duration: 240; easing.type: Easing.OutCubic }

                Loader {
                    id: homeLoader
                    anchors.fill: parent
                    active: root.page === "home"
                    sourceComponent: homePage
                }
                Loader {
                    id: detailLoader
                    anchors.fill: parent
                    active: root.page === "detail"
                    sourceComponent: detailPage
                }
                Loader {
                    id: newLoader
                    anchors.fill: parent
                    active: root.page === "new"
                    sourceComponent: newSessionPage
                }
                Loader {
                    id: chatLoader
                    anchors.fill: parent
                    active: root.page === "chat"
                    sourceComponent: chatPage
                }
                Loader {
                    id: dropLoader
                    anchors.fill: parent
                    active: root.page === "drop"
                    sourceComponent: dropPage
                }
                Loader {
                    id: voiceLoader
                    anchors.fill: parent
                    active: root.page === "voice"
                    sourceComponent: voicePage
                }
                Loader {
                    id: labLoader
                    anchors.fill: parent
                    active: root.page === "lab"
                    sourceComponent: labPage
                }
                Loader {
                    id: recapLoader
                    anchors.fill: parent
                    active: root.page === "recap"
                    sourceComponent: recapPage
                }
                Loader {
                    id: linksLoader
                    anchors.fill: parent
                    active: root.page === "links"
                    sourceComponent: linksPage
                }
                }
            }
            }
        }
    }

    Component {
        id: homePage
        HomePage {
            daemon: daemon
            listStyle: Plasmoid.configuration.listStyle
            spaceFold: Plasmoid.configuration.spaceFold
            tabLayout: Plasmoid.configuration.tabLayout
            onOptionChosen: function (name, value) {
                if (name === "listStyle") Plasmoid.configuration.listStyle = value;
                if (name === "tabLayout") Plasmoid.configuration.tabLayout = value;
            }
            stripOpacity: Plasmoid.configuration.stripOpacity / 100
            units: units
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            companionDir: root.companionDir
            companionState: root.asleep ? "asleep" : Actor.stateFor(
                root.state_ === "done" ? "done" : root.state_, null, root.state_ !== "done")
            onCompanionPoked: { sounds.play("slap"); root.playMoodSound("poke"); }
            onOpenSession: function (sessionId) { root.openSession(sessionId) }
            onStartService: daemon.startService()
        }
    }

    Component {
        id: detailPage
        SessionDetail {
            daemon: daemon
            stripOpacity: Plasmoid.configuration.stripOpacity / 100
            look: looks.look
            toolLines: Plasmoid.configuration.toolLines
            sessionId: root.detailId
            units: units
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            onBack: root.page = "home"
            onSounded: function (kind) { sounds.play(String(kind)) }
        }
    }

    Component {
        id: newSessionPage
        NewSessionPage {
            daemon: daemon
            units: units
            companionDir: root.companionDir
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            onBack: root.page = "home"
            onLaunched: {
                root.page = "home";
                daemon.note({ ev: "page", page: "home", after: "launch" });
            }
        }
    }

    Component {
        id: chatPage
        ChatPage {
            daemon: daemon
            look: looks.look
            units: units
            companionDir: root.companionDir
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            onSounded: function (kind) { sounds.play(String(kind)) }
        }
    }

    Component {
        id: dropPage
        DropSheet {
            daemon: daemon
            units: units
            companionDir: root.companionDir
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            files: root.droppedFiles
            onPicked: function (paths) { root.addDroppedFiles(paths) }
            onFilesEdited: function (paths) { root.droppedFiles = paths }
            onOpenChat: root.page = "chat"
            onSounded: function (kind) { sounds.play(String(kind)) }
        }
    }

    Component {
        id: voicePage
        VoicePage {
            daemon: daemon
            animationLevel: root.animationLevel
            playing: root.animationsAllowed && root.expanded
            onBack: root.page = "home"
        }
    }

    Component {
        id: labPage
        LabPage {
            daemon: daemon
        }
    }

    Component {
        id: recapPage
        RecapPage {
            daemon: daemon
        }
    }

    Component {
        id: linksPage
        IntegrationsPage {
            daemon: daemon
        }
    }

    // The header's overflow menu: the Voice section lives here, out of the
    // row of primary pages.
    Controls.Menu {
        id: moreMenu
        width: Kirigami.Units.gridUnit * 14
        x: Math.max(0, Math.round(root.width - width - Kirigami.Units.gridUnit))
        y: Kirigami.Units.gridUnit * 2.6

        Controls.MenuItem {
            text: i18n("Voice")
            icon.name: "audio-input-microphone"
            enabled: daemon.voiceAvailable
            onTriggered: root.page = "voice"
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

    onPageChanged: {
        if (!daemon.registered)
            return;
        if (root.page === "chat" && daemon.chatState !== "absent")
            daemon.chatHistory();
        else if (root.page === "drop" && daemon.storageState !== "absent")
            daemon.loadStorage();
        else if (root.page === "voice" && daemon.voiceState !== "absent")
            daemon.loadVoice();
    }
}
