// The real Coucou island, as served by `coucou --bridge`. Nothing of it is
// rebuilt here: a web view shows it and Plasma draws the surface behind it
// (theme and blur), with its own header: Home, Chat, Drop, New session,
// Settings, sound and close, as in the original.
//
// The address and its token come from $XDG_RUNTIME_DIR/coucou-bridge.json,
// which only this user can read.

import QtQuick
import QtWebEngine
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

Item {
    id: island

    property string address: ""      // "" while no bridge is running
    property bool appRunning: false
    property string problem: ""

    // What the page last reported (island/widget.ts status()).
    property bool waiting: false
    property string view_: ""
    property int pageHeight: 160     // the island's height, in its own pixels
    property string mode_: ""
    property int closes: -1
    property int summons: -1
    /** A global shortcut wants the island on screen. */
    signal summoned()
    /** The island's ✕ was pressed. */
    signal closeRequested()

    /** Give the chat all the room there is. */
    property bool chatFills: false
    /** The most this item can be given, in widget pixels. */
    property real room: 600
    property string companion: ""

    // The island is 640 of its own pixels wide. It grows with the widget, but
    // not past the point where its text outgrows the desktop's; then it centres.
    readonly property real zoom: Math.max(0.5, Math.min(1.4, width / 656))
    readonly property bool ready: web.item !== null && web.item.loaded

    implicitHeight: ready ? Math.max(60, pageHeight * zoom) : Kirigami.Units.gridUnit * 8
    clip: true

    readonly property string cmdInfo: "cat \"$XDG_RUNTIME_DIR/coucou-bridge.json\" 2>/dev/null; echo; pgrep -x coucou >/dev/null && echo running"
    // Its user service (linux/kde/coucou.service); without one, a one-off unit,
    // so a panel restart does not take the app with it either way.
    readonly property string cmdStart: "systemctl --user start coucou.service 2>/dev/null || { PATH=\"$HOME/.local/bin:$PATH\"; systemd-run --user --collect --quiet \"$(command -v coucou)\" --bridge --autostart; }"

    function start() { shell.connectSource(island.cmdStart); }

    /** Runs one of the page's widget calls. Every argument goes in as JSON. */
    function call(name, argument) {
        if (!island.ready) return;
        const arg = argument === undefined ? "" : JSON.stringify(argument);
        web.item.runJavaScript("window.__coucouWidget && window.__coucouWidget." + name + "(" + arg + ")");
    }

    function giveChatRoom() {
        island.call("chatRoom", island.chatFills ? Math.floor(island.room / island.zoom) : 0);
    }
    onChatFillsChanged: giveChatRoom()
    onRoomChanged: giveChatRoom()
    onZoomChanged: giveChatRoom()
    onCompanionChanged: if (companion !== "leader") call("wear", companion); else call("wear", "leader")

    P5Support.DataSource {
        id: shell
        engine: "executable"
        onNewData: function (source, data) {
            shell.disconnectSource(source);
            if (source !== island.cmdInfo) {
                if (data["exit code"] !== 0)
                    island.problem = String(data["stderr"] || "").trim() || i18n("Coucou did not start.");
                return;
            }
            const out = String(data["stdout"] || "").trim().split("\n");
            island.appRunning = out[out.length - 1] === "running";
            let next = "";
            if (island.appRunning && out[0].startsWith("{")) {
                try {
                    const info = JSON.parse(out[0]);
                    if (Number.isInteger(info.port) && /^[0-9a-f]{64}$/.test(info.token))
                        next = "http://127.0.0.1:" + info.port + "/#token=" + info.token;
                } catch (e) { next = ""; }
            }
            if (next !== island.address) island.address = next;
            if (next === "") island.waiting = false;
        }
    }

    Timer { interval: 3000; running: true; repeat: true; triggeredOnStart: true; onTriggered: shell.connectSource(island.cmdInfo) }

    Timer {
        interval: 500
        running: island.ready
        repeat: true
        onTriggered: web.item.runJavaScript("window.__coucouWidget ? window.__coucouWidget.status() : ''", (answer) => {
            if (!answer) return;
            const s = JSON.parse(answer);
            island.waiting = s.waiting === true;
            island.view_ = String(s.view || "");
            if (s.height > 40) island.pageHeight = s.height;
            island.mode_ = String(s.mode || "");
            if (island.closes >= 0 && s.closes > island.closes) island.closeRequested();
            island.closes = s.closes || 0;
            if (island.summons >= 0 && s.summons > island.summons) island.summoned();
            island.summons = s.summons || 0;
        })
    }

    // A restarted Coucou has a new token, which differs only after the `#`:
    // a web view would not load the page again for that, so it is rebuilt.
    Connections {
        target: island
        function onAddressChanged() {
            web.fresh = false;
            Qt.callLater(() => { web.fresh = true; });
        }
    }

    Loader {
        id: web
        property bool fresh: true
        // Taller than what shows, so the page never has to resize with it.
        width: island.width
        height: island.room
        active: fresh && island.address !== ""

        sourceComponent: WebEngineView {
            id: view
            property bool loaded: false
            backgroundColor: "transparent"
            url: island.address
            zoomFactor: island.zoom
            // The page plays the island's sounds; no one clicks first.
            settings.playbackRequiresUserGesture: false
            // The island and nothing else: it never navigates away.
            onNavigationRequested: (request) => {
                if (!String(request.url).startsWith("http://127.0.0.1:"))
                    request.reject();
            }
            onNewWindowRequested: (request) => Qt.openUrlExternally(request.requestedUrl)
            onContextMenuRequested: (request) => request.accepted = true
            onLoadingChanged: (info) => {
                if (info.status !== WebEngineView.LoadSucceededStatus) return;
                view.zoomFactor = Qt.binding(() => island.zoom);
                settle.restart();
            }
            Timer {
                id: settle
                interval: 900
                onTriggered: {
                    view.loaded = true;
                    island.call("open");
                    island.giveChatRoom();
                    if (island.companion !== "") island.call("wear", island.companion);
                }
            }
        }
    }

    // A web view gets no file paths from a drag, so the widget reads them and
    // hands them to the island, which does what the original does with a drop.
    DropArea {
        anchors.fill: parent
        enabled: island.ready
        function paths(urls) {
            return urls.map(u => String(u)).filter(u => u.startsWith("file://")).map(u => decodeURIComponent(u.slice(7)));
        }
        function tell(type, event) {
            island.call("drop", { type: type, paths: paths(event.urls || []), x: event.x / island.zoom, y: event.y / island.zoom });
        }
        onEntered: (drag) => { if (drag.hasUrls) { drag.accept(Qt.CopyAction); tell("enter", drag); } }
        onPositionChanged: (drag) => tell("over", drag)
        onExited: island.call("drop", { type: "leave" })
        onDropped: (drop) => { if (drop.hasUrls) { drop.accept(Qt.CopyAction); tell("drop", drop); } }
    }

    PlasmaExtras.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: island.address === ""
        iconName: "dialog-messages"
        text: island.appRunning ? i18n("Coucou is running without its widget connection") : i18n("Coucou is not running")
        explanation: island.problem !== "" ? island.problem
            : island.appRunning ? i18n("Quit it from its tray icon, then start it here.")
                                : i18n("It starts with the widget connection on.")
        helpfulAction: Kirigami.Action {
            enabled: !island.appRunning
            icon.name: "media-playback-start"
            text: i18n("Start Coucou")
            onTriggered: island.start()
        }
    }
}
