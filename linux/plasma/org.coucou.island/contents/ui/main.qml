// The real Coucou island in a panel popup. Nothing is rebuilt here: the popup
// holds a web view of the island that `coucou --bridge` serves, and Plasma
// draws the surface behind it (theme and blur).
//
// The address and its token come from $XDG_RUNTIME_DIR/coucou-bridge.json,
// which only this user can read. A card waiting for an answer opens the popup.

import QtQuick
import QtQuick.Layouts
import QtWebEngine
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    // The island must be loaded before it can be asked whether a card waits.
    preloadFullRepresentation: true

    property string address: ""      // "" while no bridge is running
    property bool appRunning: false
    property bool waiting: false
    property string problem: ""

    Plasmoid.status: root.waiting ? PlasmaCore.Types.NeedsAttentionStatus : PlasmaCore.Types.ActiveStatus

    readonly property string cmdInfo: "cat \"$XDG_RUNTIME_DIR/coucou-bridge.json\" 2>/dev/null; echo; pgrep -x coucou >/dev/null && echo running"
    // Under the user's systemd, so a panel restart does not take the app with it.
    readonly property string cmdStart: "PATH=\"$HOME/.local/bin:$PATH\"; systemd-run --user --collect --quiet \"$(command -v coucou)\" --bridge --autostart"

    P5Support.DataSource {
        id: shell
        engine: "executable"
        onNewData: function (source, data) {
            shell.disconnectSource(source);
            const out = String(data["stdout"] || "");
            if (source === root.cmdStart) {
                root.problem = data["exit code"] === 0 ? "" : String(data["stderr"] || "").trim().slice(0, 200);
                return;
            }
            const lines = out.split("\n");
            root.appRunning = lines.indexOf("running") >= 0;
            let next = "";
            if (root.appRunning && lines[0].startsWith("{")) {
                try {
                    const info = JSON.parse(lines[0]);
                    const port = Number(info.port), token = String(info.token);
                    if (port > 0 && port < 65536 && /^[0-9a-f]{64}$/.test(token))
                        next = "http://127.0.0.1:" + port + "/#token=" + token;
                } catch (e) {}
            }
            if (next !== root.address) root.address = next;
        }
    }

    Timer { interval: 3000; running: true; repeat: true; triggeredOnStart: true; onTriggered: shell.connectSource(root.cmdInfo) }

    toolTipMainText: "Coucou Island"
    toolTipSubText: root.address !== "" ? i18n("Connected to Coucou")
                  : root.appRunning ? i18n("Coucou is running without the bridge") : i18n("Coucou is not running")

    compactRepresentation: MouseArea {
        Layout.minimumWidth: icon.width + Kirigami.Units.smallSpacing * 2
        onClicked: root.expanded = !root.expanded
        Kirigami.Icon {
            id: icon
            anchors.centerIn: parent
            width: Math.min(parent.height, Kirigami.Units.iconSizes.smallMedium)
            height: width
            source: root.waiting ? "dialog-warning" : "face-smile"
            opacity: root.address !== "" ? 1 : 0.45
        }
    }

    fullRepresentation: Item {
        id: popup
        Layout.preferredWidth: 700
        Layout.preferredHeight: 600
        Layout.minimumWidth: 700
        Layout.minimumHeight: 600

        function openIsland() {
            if (web.item) web.item.runJavaScript("window.__coucouWidget && window.__coucouWidget.open()");
        }

        Connections {
            target: root
            function onExpandedChanged() { if (root.expanded) popup.openIsland(); }
        }

        // A restarted Coucou has a new token, which differs only after the `#`:
        // a web view would not load the page again for that, so it is rebuilt.
        Connections {
            target: root
            function onAddressChanged() {
                web.fresh = false;
                Qt.callLater(() => { web.fresh = true; });
            }
        }

        Loader {
            id: web
            property bool fresh: true
            anchors.fill: parent
            active: fresh && root.address !== ""
            sourceComponent: WebEngineView {
                backgroundColor: "transparent"
                // The island plays its own sounds, as it does in its own window.
                settings.playbackRequiresUserGesture: false
                url: root.address
                // The island is a fixed local page: it may not navigate anywhere.
                onNavigationRequested: (request) => {
                    if (!String(request.url).startsWith("http://127.0.0.1:")) {
                        request.reject();
                        Qt.openUrlExternally(request.url);
                    }
                }
                onNewWindowRequested: (request) => Qt.openUrlExternally(request.requestedUrl)
                onLoadingChanged: (info) => {
                    if (info.status === WebEngineView.LoadSucceededStatus) openSoon.restart();
                }
                onRenderProcessTerminated: (status, code) => {
                    root.problem = i18n("The island's web view stopped (code %1).", code);
                }
                Timer { id: openSoon; interval: 1200; onTriggered: if (root.expanded) popup.openIsland() }
                Timer {
                    interval: 700; running: true; repeat: true
                    onTriggered: parent.runJavaScript("!!(window.__coucouWidget && window.__coucouWidget.waiting())", (is) => {
                        const now = is === true;
                        if (now && !root.waiting) { root.expanded = true; popup.openIsland(); }
                        root.waiting = now;
                    })
                }
            }
            onActiveChanged: if (!active) root.waiting = false
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: root.address === ""
            text: root.appRunning ? i18n("Coucou is running without the bridge. Quit it from its tray icon, then start it here.")
                                  : i18n("Coucou is not running")
            explanation: root.problem
            helpfulAction: Kirigami.Action {
                text: i18n("Start Coucou")
                enabled: !root.appRunning
                icon.name: "media-playback-start"
                onTriggered: shell.connectSource(root.cmdStart)
            }
        }
    }
}
