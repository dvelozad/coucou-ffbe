// Coucou as a KDE panel widget: the one place for it.
//
// In the panel: the companion, acting out the most urgent state, and the number
// of agent sessions (or of those waiting on you).
// In the popup: the original Coucou island with its own header (Home, Chat,
// Drop, New session, Settings, sound, close), and under it what this build
// adds: herdr's sessions, the mail that matters and today. The companion and
// "keep open" are in the panel icon's right-click menu.
//
// Plasma draws the surface: theme colours, fonts and KWin blur all come from
// the desktop. Nothing acts without a click.

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami
import "../code/lab.js" as Lab

PlasmoidItem {
    id: root

    Plasmoid.status: root.blockedCount > 0 || root.cardWaiting ? PlasmaCore.Types.NeedsAttentionStatus
                                                               : PlasmaCore.Types.ActiveStatus

    Plasmoid.contextualActions: [
        PlasmaCore.Action { text: i18n("Mog"); checkable: true; checked: Plasmoid.configuration.companion === ""; onTriggered: root.pickCompanion("") },
        PlasmaCore.Action { text: i18n("Moogle"); checkable: true; checked: Plasmoid.configuration.companion === Lab.MOOGLES[1].id; onTriggered: root.pickCompanion(Lab.MOOGLES[1].id) },
        PlasmaCore.Action { text: i18n("Companion: Mission Control's leader"); checkable: true; checked: Plasmoid.configuration.companion === "leader"; onTriggered: root.pickCompanion("leader") },
        PartyAction { slot_: 0 }, PartyAction { slot_: 1 }, PartyAction { slot_: 2 }, PartyAction { slot_: 3 }, PartyAction { slot_: 4 },
        PlasmaCore.Action { text: i18n("Keep the popup open"); icon.name: "window-pin"; checkable: true; checked: root.pinned; onTriggered: root.pinned = !root.pinned },
        PlasmaCore.Action { text: i18n("Coucou settings…"); icon.name: "configure"; onTriggered: root.runTool("page", "general") }
    ]

    component PartyAction: PlasmaCore.Action {
        property int slot_: 0
        readonly property var member: root.party.length > slot_ ? root.party[slot_] : null
        visible: member !== null
        text: member ? i18n("Companion: %1", member.name) : ""
        checkable: true
        checked: member !== null && Plasmoid.configuration.companion === member.id
        onTriggered: root.pickCompanion(member.id)
    }

    // The island must be loaded before it can say whether a card waits.
    preloadFullRepresentation: true
    property bool cardWaiting: false
    property bool pinned: false
    hideOnWindowDeactivate: !pinned
    // A card waiting for an answer opens the popup on its own.
    onCardWaitingChanged: if (cardWaiting) root.expanded = true

    // ── Model ────────────────────────────────────────────────────────────────

    property var workspaces: []
    property var panes: []
    property var agents: []
    property var mail: []
    property var mailHighlights: []
    property bool appRunning: false
    property string toolError: ""
    onToolErrorChanged: if (toolError !== "") console.warn("coucou:", toolError)
    property var labStateData: null
    property var github: []
    property string githubError: ""
    property int unreadMail: -1
    property string lastError: ""
    property string registry: ""

    // The session shown in the drawer. Its reply box lives outside the list, so
    // a refresh never wipes what is being typed.
    property string selectedPane: ""
    property string screenText: ""
    property string actionError: ""

    property var leaderAnimations: null
    property var party: []
    // A Camp unit for each herdr session (lab.js assignUnits).
    property var unitTiers: ({ party: [], others: [] })
    property var unitOf: ({})
    property var unitArt: ({})
    property var campNames: ({})
    /** The Camp's own name for a unit; a sheet's name may be the Japanese one. */
    function unitName(dir, fallback) { return root.campNames[dir] || fallback; }
    property string unitBase: ""
    property string leaderName: ""
    property string leaderBase: ""

    readonly property int sessionCount: root.panes.filter(p => p.agent !== "").length
    readonly property int blockedCount: root.agents.filter(a => a.agent_status === "blocked").length
    readonly property string labState: Lab.overallState(root.agents)
    readonly property var selected: root.panes.find(p => p.id === root.selectedPane) || null

    // ── The companion ───────────────────────────────────────────────────────

    property bool asleep: false
    property var knownAgents: []
    property int knownUnread: -1

    /** One reaction, shown by the panel's companion and the popup's. */
    signal reaction(string mood)

    function wake() {
        root.asleep = false;
        dozeOff.restart();
    }

    onLabStateChanged: wake()
    onAgentsChanged: {
        const events = Lab.agentEvents(root.knownAgents, root.agents);
        root.knownAgents = root.agents;
        if (events.blocked > 0) { root.wake(); root.reaction("alert"); }
        else if (events.finished > 0) { root.wake(); root.reaction("happy"); }
        else if (events.started > 0) root.wake();
    }
    onUnreadMailChanged: {
        if (root.knownUnread >= 0 && root.unreadMail > root.knownUnread) { root.wake(); root.reaction("gulp"); }
        if (root.unreadMail >= 0) root.knownUnread = root.unreadMail;
    }

    // Nothing working or waiting for ten minutes: it sleeps.
    Timer {
        id: dozeOff
        interval: 600000
        running: true
        onTriggered: if (root.labState === "idle" || root.labState === "done") root.asleep = true; else restart()
    }

    // Mission Control: this machine first, then BigMSI over the tailnet.
    readonly property var dashboards: ["http://127.0.0.1:8811", "https://bigmsi.tail500ddf.ts.net:8811"]
    property string mailBase: dashboards[0]

    function pickCompanion(dir) {
        Plasmoid.configuration.companion = dir;
        root.fetchLeader();
    }

    function paneState(id) {
        const a = root.agents.find(x => x.pane_id === id);
        return a ? String(a.agent_status || "unknown") : "unknown";
    }

    function stateColor(state) {
        if (state === "blocked") return Kirigami.Theme.negativeTextColor;
        if (state === "working") return Kirigami.Theme.positiveTextColor;
        if (state === "done") return Kirigami.Theme.highlightColor;
        return Kirigami.Theme.disabledTextColor;
    }

    // ── herdr ────────────────────────────────────────────────────────────────

    readonly property string cmdWorkspaces: Lab.herdrCommand(["workspace", "list"])
    readonly property string cmdPanes: Lab.herdrCommand(["pane", "list"])
    readonly property string cmdAgents: Lab.herdrCommand(["agent", "list"])
    readonly property string cmdRegistry: "cat \"${XDG_CONFIG_HOME:-$HOME/.config}/coucou/lab-projects.json\" 2>/dev/null"

    readonly property string cmdRunning: "pgrep -x coucou >/dev/null && echo yes"

    // command → what to do with its result
    property var pending: ({})

    P5Support.DataSource {
        id: shell
        engine: "executable"
        onNewData: function (source, data) {
            // The engine runs a command once per connection; disconnecting is
            // what lets the next poll run it again.
            shell.disconnectSource(source);
            const out = data["stdout"] || "";
            const err = String(data["stderr"] || "").trim();
            const code = data["exit code"];
            if (source === root.cmdWorkspaces) {
                if (code !== 0 || !out) {
                    root.lastError = err || "no output";
                    root.workspaces = []; root.panes = []; root.agents = [];
                    return;
                }
                root.lastError = "";
                const list = Lab.listOf(out, "workspaces").map(w => ({
                    id: String(w.workspace_id || w.id || ""), label: String(w.label || ""), focused: !!w.focused }));
                if (JSON.stringify(list) !== JSON.stringify(root.workspaces)) root.workspaces = list;
            } else if (source === root.cmdPanes) {
                if (!out) return;
                const list = Lab.listOf(out, "panes").map(r => ({
                    id: String(r.pane_id || ""), ws: String(r.workspace_id || ""),
                    label: String(r.label || r.terminal_title_stripped || r.pane_id || ""),
                    agent: String(r.agent || ""), cwd: String(r.cwd || "") }));
                if (JSON.stringify(list) !== JSON.stringify(root.panes)) root.panes = list;
            } else if (source === root.cmdAgents) {
                if (out) root.agents = Lab.listOf(out, "agents");
            } else if (source === Lab.GITHUB_COMMAND) {
                if (code === 0) {
                    try { root.github = JSON.parse(out); root.githubError = ""; } catch (e) { root.githubError = i18n("GitHub gave an unexpected answer"); }
                } else root.githubError = i18n("GitHub is not available (is gh signed in?)");
            } else if (source === root.cmdRunning) {
                root.appRunning = out.trim() === "yes";
            } else if (source === root.cmdRegistry) {
                root.registry = out;
            } else if (root.pending[source]) {
                const job = root.pending[source];
                delete root.pending[source];
                job(code === 0, out, err);
            }
        }
    }

    function poll() {
        shell.connectSource(root.cmdWorkspaces);
        shell.connectSource(root.cmdPanes);
        shell.connectSource(root.cmdAgents);
        shell.connectSource(root.cmdRegistry);
        shell.connectSource(root.cmdRunning);
    }

    function readScreen() {
        const pane = root.selectedPane;
        const command = Lab.actionCommand("screen", pane, "");
        if (!command) return;
        root.pending[command] = (ok, out, err) => {
            if (pane !== root.selectedPane) return;
            root.screenText = ok ? Lab.screenTail(out, 14) : (err || out);
        };
        shell.connectSource(command);
    }

    function select(paneId) {
        root.selectedPane = root.selectedPane === paneId ? "" : paneId;
        root.screenText = "";
        root.actionError = "";
        if (root.selectedPane) root.readScreen();
    }

    /** focus, key or reply. Only ever called from a click or Return. */
    function act(kind, value) {
        const command = Lab.actionCommand(kind, root.selectedPane, value);
        if (!command || root.pending[command]) return false;
        root.actionError = "";
        root.pending[command] = (ok, out, err) => {
            if (!ok) root.actionError = (err || out).trim().slice(0, 200);
            afterAction.restart();
        };
        shell.connectSource(command);
        return true;
    }

    /** A feature of the Coucou app, from a click in the Coucou tab. */
    function runTool(kind, id) {
        const command = Lab.appCommand(kind, id);
        if (!command || root.pending[command]) return;
        root.toolError = "";
        // A page that opens a window is better seen without this popup over it.
        root.pending[command] = (ok, out, err) => {
            if (!ok) root.toolError = (err || out || i18n("Coucou did not answer. Is it installed in ~/.local/bin?")).trim().slice(0, 200);
            else root.expanded = false;
            afterAction.restart();
        };
        shell.connectSource(command);
    }

    Timer { id: afterAction; interval: 900; onTriggered: { root.poll(); root.readScreen(); } }
    Timer { interval: root.expanded ? 5000 : 15000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.poll() }
    Timer { interval: 4000; running: root.expanded && root.selectedPane !== ""; repeat: true; onTriggered: root.readScreen() }

    // ── Dashboard: mail and the party leader ─────────────────────────────────

    /** GET path from the first dashboard that answers with JSON. */
    function fetchJson(path, done, index) {
        const i = index || 0;
        if (i >= root.dashboards.length) { done(null, ""); return; }
        const xhr = new XMLHttpRequest();
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE) return;
            if (xhr.status === 200) {
                try { done(JSON.parse(xhr.responseText), root.dashboards[i]); return; } catch (e) {}
            }
            root.fetchJson(path, done, i + 1);
        };
        xhr.open("GET", root.dashboards[i] + path);
        xhr.send();
    }

    function fetchMail() {
        root.fetchJson("/api/mail?limit=100&unread=true&role=inbox", (d) => {
            root.unreadMail = d && d.items ? d.items.filter(m => !m.is_read).length : -1;
        });
        root.fetchJson("/api/profile", (d) => {
            if (d && d.mail_highlights) root.mailHighlights = d.mail_highlights;
        });
        root.fetchJson("/api/mail?limit=60&role=inbox", (d, base) => {
            if (d && d.items) { root.mail = d.items; root.mailBase = base; }
        });
    }

    function fetchToday() {
        root.fetchJson("/api/state", (d) => { if (d && d.agenda) root.labStateData = d; });
        shell.connectSource(Lab.GITHUB_COMMAND);
    }

    /** Gives every session its unit, and loads the art of any new one. */
    function dressSessions() {
        const panes = root.panes.filter(p => p.agent !== "").map(p => p.id);
        const next = Lab.assignUnits(root.unitOf, panes, root.unitTiers);
        if (JSON.stringify(next) !== JSON.stringify(root.unitOf)) root.unitOf = next;
        for (const pane in next) root.loadUnit(next[pane]);
    }

    property var unitsAsked: ({})
    function loadUnit(dir) {
        if (root.unitBase === "" || root.unitsAsked[dir]) return;
        root.unitsAsked[dir] = true;
        const sheets = root.unitBase + "/static/companion/" + encodeURIComponent(dir);
        const keep = (unit) => {
            const art = Object.assign({}, root.unitArt);
            art[dir] = { animations: unit.animations, base: sheets, name: String(unit.name || dir) };
            root.unitArt = art;
        };
        const xhr = new XMLHttpRequest();
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE) return;
            if (xhr.status === 200) {
                try { const unit = JSON.parse(xhr.responseText); if (unit.animations && unit.animations.idle) keep(unit); } catch (e) {}
                return;
            }
            // The curated Camp characters are described in party.json instead.
            root.fetchJson("/static/companion/party.json", (curated) => {
                const unit = ((curated && curated.characters) || []).find(c => (c.dir || c.id) === dir);
                if (unit && unit.animations && unit.animations.idle) keep(unit);
                else delete root.unitsAsked[dir];
            });
        };
        xhr.open("GET", sheets + "/manifest.json");
        xhr.send();
    }
    onPanesChanged: root.dressSessions()

    function fetchLeader() {
        root.fetchJson("/api/party", (party, base) => {
            const named = {};
            for (const m of (party.members || [])) if (m.name) named[m.character || m.id] = m.name;
            root.campNames = named;
            const choices = Lab.partyChoices(party);
            if (JSON.stringify(choices) !== JSON.stringify(root.party)) root.party = choices;
            const dir = Lab.leaderDir(party, Plasmoid.configuration.companion);
            root.fetchJson("/static/companion/party.json", (curated) => {
                const tiers = Lab.unitTiers(party, curated, dir);
                root.unitBase = base;
                if (JSON.stringify(tiers) !== JSON.stringify(root.unitTiers)) { root.unitTiers = tiers; root.dressSessions(); }
            });
            if (!dir) return;
            const sheets = base + "/static/companion/" + encodeURIComponent(dir);
            const xhr = new XMLHttpRequest();
            xhr.onreadystatechange = function () {
                if (xhr.readyState !== XMLHttpRequest.DONE || xhr.status !== 200) return;
                try {
                    const unit = JSON.parse(xhr.responseText);
                    if (!unit.animations || !unit.animations.idle) return;
                    if (sheets === root.leaderBase) return;
                    root.leaderBase = sheets;
                    root.leaderName = String(unit.name || dir);
                    root.leaderAnimations = unit.animations;
                } catch (e) {}
            };
            xhr.open("GET", sheets + "/manifest.json");
            xhr.send();
        });
    }

    Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: { root.fetchMail(); root.fetchLeader(); } }
    Timer { interval: 300000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.fetchToday() }
    onExpandedChanged: {
        if (!root.expanded) return;
        root.wake();
        greetSoon.restart();
        root.poll();
        root.fetchMail();
        root.fetchToday();
        if (root.selectedPane) root.readScreen();
    }

    Timer { id: greetSoon; interval: 150; onTriggered: root.reaction("greet") }

    // ── Panel ────────────────────────────────────────────────────────────────

    toolTipMainText: root.leaderName !== "" ? "Coucou · " + root.leaderName : "Coucou"
    toolTipTextFormat: Text.PlainText
    toolTipSubText: i18n("%1 sessions · %2 waiting", root.sessionCount, root.blockedCount)
                    + (root.unreadMail >= 0 ? " · " + i18n("%1 unread", root.unreadMail >= 100 ? "100+" : root.unreadMail) : "")

    compactRepresentation: MouseArea {
        Layout.minimumWidth: compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2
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
                animations: root.leaderAnimations
                sheetBase: root.leaderBase
                labState: root.labState
                asleep: root.asleep
                // Wide effects must not paint over the panel's other widgets.
                clip: true
                iconFit: true
                Layout.minimumWidth: height * 1.1
                // In the panel a click opens the popup, so it is not poked here.
                interactive: false
                Connections {
                    target: root
                    function onReaction(mood) { panelCompanion.react(mood); }
                }
            }
            Rectangle {
                Layout.preferredWidth: Kirigami.Units.smallSpacing * 1.5
                Layout.preferredHeight: Layout.preferredWidth
                radius: width / 2
                color: root.blockedCount > 0 ? Kirigami.Theme.negativeTextColor
                     : root.sessionCount > 0 ? Kirigami.Theme.positiveTextColor
                     : Kirigami.Theme.disabledTextColor
            }
            PlasmaComponents.Label {
                text: String(root.blockedCount > 0 ? root.blockedCount : root.sessionCount)
            }
        }
    }

    // ── Popup ────────────────────────────────────────────────────────────────

    fullRepresentation: PlasmaExtras.Representation {
        id: popup
        Layout.preferredWidth: Kirigami.Units.gridUnit * 42
        Layout.preferredHeight: Kirigami.Units.gridUnit * 44
        Layout.minimumWidth: Kirigami.Units.gridUnit * 40
        Layout.minimumHeight: Kirigami.Units.gridUnit * 38

        // What shows under the island: 0 Home's cards, 1 all mail, 2 today.
        property int page: 0
        readonly property bool chatting: ["prompt", "searching", "result"].indexOf(island.view_) >= 0

        Connections {
            target: root
            function onExpandedChanged() {
                if (!root.expanded) return;
                popup.page = 0;
                if (island.mode_ !== "expanded") island.call("open");
            }
        }

        contentItem: ColumnLayout {
            id: content
            spacing: Kirigami.Units.smallSpacing

            // ── The original island, with its own header ────────────────────
            IslandView {
                id: island
                Layout.fillWidth: true
                Layout.fillHeight: popup.chatting
                Layout.preferredHeight: implicitHeight
                Layout.maximumHeight: popup.chatting ? room : implicitHeight
                chatFills: popup.chatting
                room: Math.max(Kirigami.Units.gridUnit * 16, popup.height - Kirigami.Units.gridUnit)
                companion: Plasmoid.configuration.companion
                onWaitingChanged: {
                    root.cardWaiting = waiting;
                    if (waiting) popup.page = 0;
                }
                onAppRunningChanged: root.appRunning = appRunning
                // A tab of the island's header was used: back to its own page.
                onView_Changed: popup.page = 0
                onCloseRequested: root.expanded = false
                onSummoned: root.expanded = true
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !popup.chatting && popup.page !== 0
                PlasmaComponents.ToolButton {
                    icon.name: "go-previous"
                    text: i18n("Back")
                    onClicked: popup.page = 0
                }
                PlasmaExtras.Heading {
                    Layout.fillWidth: true
                    level: 4
                    text: popup.page === 1 ? i18n("Mail") : i18n("Today")
                }
            }

            StackLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: !popup.chatting
                currentIndex: popup.page

                // ── Home, under the island ──────────────────────────────────
                RowLayout {
                    spacing: Kirigami.Units.smallSpacing

                    Card {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 11
                        title: i18n("Sessions · %1", root.sessionCount) + (root.blockedCount > 0 ? "  ·  " + i18n("%1 waiting", root.blockedCount) : "")
                        actionText: i18n("herdr")
                        onAction: root.runTool("page", "herdr")

                        ColumnLayout {
                            spacing: Kirigami.Units.smallSpacing

                            PlasmaComponents.ScrollView {
                                id: projectScroll
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                contentWidth: availableWidth

                                ColumnLayout {
                                    width: projectScroll.availableWidth
                                    spacing: 0

                                    Repeater {
                                        model: root.workspaces
                                        delegate: ColumnLayout {
                                            id: project
                                            required property var modelData
                                            Layout.fillWidth: true
                                            spacing: 0

                                            PlasmaExtras.ListSectionHeader {
                                                Layout.fillWidth: true
                                                text: project.modelData.label + (project.modelData.focused ? "  ·  " + i18n("current") : "")
                                            }
                                            PlasmaComponents.Label {
                                                Layout.fillWidth: true
                                                Layout.leftMargin: Kirigami.Units.largeSpacing
                                                visible: text !== ""
                                                text: Lab.projectNote(root.registry, project.modelData.label)
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                font: Kirigami.Theme.smallFont
                                                opacity: 0.6
                                            }
                                            Repeater {
                                                model: root.panes.filter(p => p.ws === project.modelData.id && p.agent !== "")
                                                delegate: PlasmaComponents.ItemDelegate {
                                                    id: row
                                                    required property var modelData
                                                    Layout.fillWidth: true
                                                    highlighted: root.selectedPane === modelData.id
                                                    onClicked: root.select(modelData.id)

                                                    readonly property var unit: root.unitArt[root.unitOf[modelData.id]] || null

                                                    contentItem: RowLayout {
                                                        spacing: Kirigami.Units.smallSpacing
                                                        // The session's Camp unit, with its state as a dot at its feet.
                                                        Item {
                                                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                                                            Layout.preferredHeight: Kirigami.Units.gridUnit * 2
                                                            LeaderSprite {
                                                                anchors.fill: parent
                                                                clip: true
                                                                visible: row.unit !== null
                                                                animations: row.unit ? row.unit.animations : null
                                                                sheetBase: row.unit ? row.unit.base : ""
                                                                state_: root.paneState(row.modelData.id)
                                                                // Only work and waiting move.
                                                                playing: root.expanded && ["working", "blocked", "done"].indexOf(state_) >= 0
                                                            }
                                                            Rectangle {
                                                                anchors.right: parent.right
                                                                anchors.bottom: parent.bottom
                                                                width: Kirigami.Units.smallSpacing * 2
                                                                height: width
                                                                radius: width / 2
                                                                color: root.stateColor(root.paneState(row.modelData.id))
                                                            }
                                                        }
                                                        PlasmaComponents.Label {
                                                            Layout.fillWidth: true
                                                            text: row.modelData.label
                                                            textFormat: Text.PlainText
                                                            elide: Text.ElideRight
                                                        }
                                                        PlasmaComponents.Label {
                                                            text: (row.unit ? root.unitName(root.unitOf[row.modelData.id], row.unit.name) + " · " : "") + row.modelData.agent + " · " + root.paneState(row.modelData.id)
                                                            textFormat: Text.PlainText
                                                            font: Kirigami.Theme.smallFont
                                                            opacity: 0.6
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    PlasmaExtras.PlaceholderMessage {
                                        Layout.fillWidth: true
                                        Layout.margins: Kirigami.Units.largeSpacing
                                        visible: root.workspaces.length === 0
                                        text: root.lastError !== "" ? i18n("herdr is not running") : i18n("Loading…")
                                    }
                                }
                            }

                            // ── The selected session ────────────────────────────────
                            ColumnLayout {
                                Layout.fillWidth: true
                                visible: root.selected !== null
                                spacing: Kirigami.Units.smallSpacing

                                Kirigami.Separator { Layout.fillWidth: true }

                                RowLayout {
                                    Layout.fillWidth: true
                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: root.selected ? root.selected.label + "  " + root.selected.id : ""
                                        textFormat: Text.PlainText
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }
                                    PlasmaComponents.ToolButton {
                                        icon.name: "go-jump"
                                        text: i18n("Open in herdr")
                                        onClicked: root.act("focus", "")
                                    }
                                    PlasmaComponents.ToolButton {
                                        icon.name: "window-close"
                                        onClicked: root.select(root.selectedPane)
                                    }
                                }

                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Kirigami.Units.gridUnit * 9
                                    text: root.screenText !== "" ? root.screenText : "…"
                                    textFormat: Text.PlainText
                                    font.family: "monospace"
                                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                                    wrapMode: Text.NoWrap
                                    elide: Text.ElideRight
                                    verticalAlignment: Text.AlignBottom
                                    clip: true
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    visible: root.selected !== null && root.paneState(root.selectedPane) === "blocked"
                                    PlasmaComponents.Label {
                                        Layout.fillWidth: true
                                        text: i18n("Waiting for an answer:")
                                        color: Kirigami.Theme.negativeTextColor
                                    }
                                    Repeater {
                                        model: Lab.ANSWER_KEYS
                                        delegate: PlasmaComponents.Button {
                                            required property string modelData
                                            text: ({ up: "↑", down: "↓", enter: "Enter", esc: "Esc" })[modelData] || modelData
                                            onClicked: root.act("key", modelData)
                                        }
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    PlasmaComponents.TextField {
                                        id: reply
                                        Layout.fillWidth: true
                                        placeholderText: i18n("Reply to this session…")
                                        onAccepted: if (root.act("reply", text)) text = ""
                                        // A draft belongs to one session only.
                                        Connections {
                                            target: root
                                            function onSelectedPaneChanged() { reply.text = ""; }
                                        }
                                    }
                                    PlasmaComponents.Button {
                                        icon.name: "document-send"
                                        enabled: reply.text.trim() !== ""
                                        onClicked: if (root.act("reply", reply.text)) reply.text = ""
                                    }
                                }

                                PlasmaComponents.Label {
                                    Layout.fillWidth: true
                                    visible: root.actionError !== ""
                                    text: root.actionError
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.negativeTextColor
                                    wrapMode: Text.Wrap
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 9
                        spacing: Kirigami.Units.smallSpacing

                        Card {
                            Layout.fillWidth: true
                            title: root.unreadMail > 0 ? i18n("Mail · %1 unread", root.unreadMail >= 100 ? "100+" : root.unreadMail) : i18n("Mail")
                            actionText: i18n("All mail")
                            onAction: popup.page = 1
                            MailGlance {
                                Layout.fillWidth: true
                                messages: root.mail
                                highlights: root.mailHighlights
                                limit: 3
                                onOpenAll: popup.page = 1
                            }
                        }
                        Card {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            title: i18n("Today")
                            actionText: i18n("Open")
                            onAction: popup.page = 2
                            TodayTab {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                state_: root.labStateData
                                github: root.github
                                githubError: root.githubError
                            }
                        }
                    }
                }

                // ── Mail ────────────────────────────────────────────────────
                MailTab {
                    messages: root.mail
                    highlights: root.mailHighlights
                    dashboard: root.mailBase
                }

                // ── Today ───────────────────────────────────────────────────
                TodayTab {
                    state_: root.labStateData
                    github: root.github
                    githubError: root.githubError
                }
            }
        }
    }
}
