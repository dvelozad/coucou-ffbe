// The widget's data layer: one place that talks to org.coucou.Daemon.
//
// It takes a Snapshot when the name appears (and again whenever it comes back),
// applies the incremental signals, keeps the presenter alive, and exposes the
// session list, the approval queue and the actions the popup calls. The UI
// never talks D-Bus itself and never decides anything: every Decide/Answer
// comes from ApprovalCard's real click handler.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus
import org.kde.plasma.plasma5support as P5Support
import "../code/logic.js" as Logic

Item {
    id: daemon

    readonly property string service: "org.coucou.Daemon"
    readonly property string objectPath: "/org/coucou/Daemon"
    readonly property string surface: "widget"

    // The contract (kde/dbus/CONTRACT.md) is versioned; a UI refuses a major
    // version it does not know rather than guessing at new shapes.
    property bool registered: nameWatcher.registered
    property bool contractOk: true
    property string errorText: ""
    property string token: ""
    property bool presenterAlive: token !== ""

    property var sessions: []
    property var byId: ({})
    property var machines: []
    property var projects: []
    property var requests: []
    property var harnesses: []
    property var summary: Logic.summary([], [])
    property int revision: -1

    // What the daemon says the character acts out (Daemon1.Companion): the
    // overall state, the companion the user picked, and each session's unit.
    // The panel uses it when it answers, the model otherwise.
    property var companion: ({})
    // Settings the daemon serves (Daemon1.GetSettings); {} when it does not.
    property var settings: ({})

    // The tree is only built while something shows it (the popup); the panel
    // needs the summary alone, so a burst of changes stays cheap.
    property bool wantsTree: false
    property var rows: []

    // request id -> ms the Requested signal arrived (for the Shown latency), and
    // -> ms the card went on screen (the 600 ms click guard counts from there).
    property var requestedAt: ({})
    property var shownAt: ({})
    property var announced: ({})
    property int lastActivityMs: Date.now()

    // Sound files resolved once at start-up by the shell; the widget asks
    // plasma5support because QML has no home directory.
    property var soundPaths: ({})

    property string screenSession: ""
    property string screenText: ""
    property string screenError: ""

    signal reaction(string mood)
    signal requestArrived(var request)
    signal launched(string session)
    signal launchFailed(string message)

    // ── Instrumentation ──────────────────────────────────────────────────────
    // Lifecycle facts only (ids, kinds, counts, durations): never text, titles
    // or paths. The scenario tests read these lines from the widget's stderr.
    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    function fail(where, error) {
        daemon.errorText = error;
        note({ ev: "error", where: where, error: String(error) });
    }

    // ── D-Bus calls ──────────────────────────────────────────────────────────
    function call(iface, member, args, ok, err) {
        const message = new DBus.dbusMessage({
            service: daemon.service,
            path: daemon.objectPath,
            interface: iface,
            member: member,
            arguments: args || []
        });
        DBus.SessionBus.asyncCall(message, function (reply) {
            if (reply.isError) {
                const name = reply.error ? String(reply.error.name) : "?";
                if (err) err(name);
                else note({ ev: "call_error", member: member, error: name });
                return;
            }
            let value = reply.value;
            if (value !== undefined && value !== null && value.value !== undefined)
                value = value.value;
            if (ok) ok(value);
        }, function (reply) {
            const name = reply && reply.error ? String(reply.error.name) : "?";
            if (err) err(name);
            else note({ ev: "call_reject", member: member, error: name });
        });
    }

    // ── The daemon's name and the presenter ──────────────────────────────────
    DBus.DBusServiceWatcher {
        id: nameWatcher
        busType: DBus.BusType.Session
        watchedService: daemon.service
        onRegisteredChanged: {
            if (nameWatcher.registered) {
                daemon.errorText = "";
                daemon.contractOk = true;
                // Register first: an approval that arrives while the snapshot
                // is in flight must find a live presenter.
                daemon.register();
                daemon.takeSnapshot("name-up");
                daemon.loadHarnesses();
                daemon.loadSettings();
                daemon.refreshCompanion();
                daemon.note({ ev: "name_up" });
            } else {
                daemon.token = "";
                daemon.clearAll();
                daemon.note({ ev: "name_down" });
            }
        }
    }

    function register() {
        if (daemon.token !== "" || !daemon.registered)
            return;
        daemon.call("org.coucou.Approvals1", "RegisterPresenter", [daemon.surface], function (value) {
            daemon.token = String(value === undefined || value === null ? "" : value);
            daemon.note({ ev: "presenter", ok: daemon.token !== "", surface: daemon.surface });
        }, function (error) {
            daemon.note({ ev: "presenter_error", error: error });
        });
    }

    function heartbeat() {
        if (daemon.token === "")
            return;
        daemon.call("org.coucou.Approvals1", "Heartbeat", [daemon.token], function () {
        }, function (error) {
            // A dead token means the daemon restarted under us: take a new one
            // and a new snapshot now, not at the next name event.
            daemon.note({ ev: "heartbeat_lost", error: error });
            daemon.token = "";
            if (daemon.registered) {
                daemon.register();
                daemon.takeSnapshot("heartbeat");
            }
        });
    }

    Timer {
        interval: 2000
        repeat: true
        running: daemon.token !== ""
        onTriggered: daemon.heartbeat()
    }

    // One line every five seconds: counts only, so a long scenario shows that
    // the model and the presenter are alive without logging any agent text.
    Timer {
        interval: 5000
        repeat: true
        running: true
        onTriggered: daemon.note({ ev: "status", sessions: daemon.sessions.length,
                                   waiting: daemon.summary.waiting,
                                   working: daemon.summary.working,
                                   unseen: daemon.summary.unseen,
                                   pending: daemon.requests.length,
                                   presenter: daemon.token !== "",
                                   revision: daemon.revision })
    }

    // ── Snapshots and signals ────────────────────────────────────────────────
    function takeSnapshot(reason) {
        daemon.call("org.coucou.Sessions1", "Snapshot", [], function (json) {
            daemon.applySnapshot(json, reason);
        }, function (error) {
            daemon.fail("snapshot", error);
        });
    }

    function applySnapshot(json, reason) {
        let data = null;
        try {
            data = JSON.parse(String(json));
        } catch (e) {
            daemon.fail("snapshot_parse", "the daemon sent a snapshot that is not JSON");
            return;
        }
        if (!data || typeof data !== "object") {
            daemon.fail("snapshot_shape", "the daemon sent an empty snapshot");
            return;
        }
        if (!Logic.acceptsContract(data.contract)) {
            daemon.contractOk = false;
            daemon.fail("contract", "This Coucou speaks contract " + String(data.contract)
                        + ", which this widget does not know.");
            return;
        }
        daemon.contractOk = true;
        daemon.errorText = "";
        daemon.revision = Number(data.revision) || 0;
        daemon.machines = Array.isArray(data.machines) ? data.machines : [];
        daemon.projects = Array.isArray(data.projects) ? data.projects : [];
        daemon.sessions = Logic.visibleSessions(Array.isArray(data.sessions) ? data.sessions : []);
        daemon.rebuildIndex();
        // A request that arrived while the snapshot was in flight is not in the
        // snapshot; keep it. Only Resolved (or a restart) removes a card.
        const known = {};
        daemon.requests.forEach(function (r) { known[r.id] = true; });
        const merged = daemon.requests.slice();
        (Array.isArray(data.pending) ? data.pending : []).forEach(function (r) {
            if (r && known[r.id] !== true) {
                merged.push(r);
                known[r.id] = true;
            }
        });
        daemon.setRequests(merged);
        daemon.touch();
        // Requests the daemon already held when this snapshot was taken still
        // need a card, so the UI gets the same signal as a fresh one.
        daemon.requests.forEach(function (r) {
            if (daemon.announced[r.id] !== true) {
                daemon.announced[r.id] = true;
                daemon.requestArrived(r);
            }
        });
        daemon.note({ ev: "snapshot", reason: reason, revision: daemon.revision,
                      sessions: daemon.sessions.length, pending: daemon.requests.length });
        // The character's view may have changed with the sessions.
        daemon.refreshCompanion();
    }

    function clearAll() {
        daemon.sessions = [];
        daemon.byId = ({});
        daemon.machines = [];
        daemon.projects = [];
        daemon.requests = [];
        daemon.rows = [];
        daemon.requestedAt = ({});
        daemon.shownAt = ({});
        daemon.announced = ({});
        daemon.revision = -1;
        daemon.companion = ({});
        daemon.settings = ({});
        daemon.screenSession = "";
        daemon.screenText = "";
        daemon.screenError = "";
        daemon.touch();
    }

    function rebuildIndex() {
        const map = {};
        for (let i = 0; i < daemon.sessions.length; ++i)
            map[daemon.sessions[i].id] = daemon.sessions[i];
        daemon.byId = map;
    }

    /** Recompute counts now and rebuild the tree soon (while it is shown). */
    function touch() {
        daemon.summary = Logic.summary(daemon.sessions, daemon.requests);
        daemon.lastActivityMs = Date.now();
        if (daemon.wantsTree)
            treeTimer.restart();
    }

    Timer {
        id: treeTimer
        interval: 200
        onTriggered: daemon.rebuildTree()
    }

    onWantsTreeChanged: if (daemon.wantsTree) daemon.rebuildTree()

    function rebuildTree() {
        daemon.rows = Logic.flattenTree({ machines: daemon.machines, sessions: daemon.sessions });
    }

    function applyChanged(id, json) {
        let session = null;
        try {
            session = JSON.parse(String(json));
        } catch (e) {
            daemon.note({ ev: "changed_parse" });
            return;
        }
        if (!session || typeof session.id !== "string")
            return;
        const map = daemon.byId;
        if (session.state === "gone")
            delete map[session.id];
        else
            map[session.id] = session;
        daemon.byId = map;
        daemon.sessions = Object.keys(map).map(function (key) { return map[key]; });
        daemon.touch();
    }

    function applyRemoved(id) {
        const map = daemon.byId;
        if (map[id] === undefined)
            return;
        delete map[id];
        daemon.byId = map;
        daemon.sessions = Object.keys(map).map(function (key) { return map[key]; });
        if (daemon.screenSession === id) {
            daemon.screenSession = "";
            daemon.screenText = "";
            daemon.screenError = "";
        }
        daemon.touch();
    }

    function refreshTopology() {
        daemon.takeSnapshot("topology");
    }

    // ── Approvals ────────────────────────────────────────────────────────────
    function setRequests(list) {
        const sorted = Logic.sortRequests(list);
        const live = {};
        for (let i = 0; i < sorted.length; ++i) {
            live[sorted[i].id] = true;
            if (daemon.requestedAt[sorted[i].id] === undefined)
                daemon.requestedAt[sorted[i].id] = Date.now();
        }
        // Forget ids that are gone, so a long day does not grow two maps.
        for (const id in daemon.requestedAt) if (!live[id]) delete daemon.requestedAt[id];
        for (const id in daemon.shownAt) if (!live[id]) delete daemon.shownAt[id];
        for (const id in daemon.announced) if (!live[id]) delete daemon.announced[id];
        daemon.requests = sorted;
    }

    function addRequest(json) {
        let request = null;
        try {
            request = JSON.parse(String(json));
        } catch (e) {
            daemon.note({ ev: "requested_parse" });
            return;
        }
        if (!request || typeof request.id !== "string")
            return;
        const list = daemon.requests.filter(function (r) { return r.id !== request.id; });
        list.push(request);
        daemon.setRequests(list);
        daemon.note({ ev: "requested", id: request.id, kind: String(request.kind || ""),
                      pending: daemon.requests.length });
        daemon.touch();
        daemon.announced[request.id] = true;
        daemon.requestArrived(request);
    }

    function resolveRequest(requestId, outcome, by) {
        const left = daemon.requests.filter(function (r) { return r.id !== requestId; });
        daemon.setRequests(left);
        daemon.note({ ev: "resolved", id: requestId, outcome: String(outcome),
                      by: String(by), pending: daemon.requests.length });
        daemon.touch();
    }

    /** The card is on screen now: acknowledge it and start the click guard. */
    function shown(requestId) {
        if (daemon.token === "" || requestId === "")
            return;
        if (daemon.shownAt[requestId] !== undefined)
            return;
        daemon.shownAt[requestId] = Date.now();
        const started = daemon.requestedAt[requestId];
        daemon.call("org.coucou.Approvals1", "Shown", [daemon.token, requestId], function () {
            daemon.note({ ev: "shown", id: requestId,
                          ms: started === undefined ? -1 : Date.now() - started });
        }, function (error) {
            daemon.note({ ev: "shown_error", id: requestId, error: error });
        });
    }

    function shownAtFor(requestId) {
        const at = daemon.shownAt[requestId];
        return at === undefined ? 0 : Number(at);
    }

    function decide(requestId, decision, evidence) {
        if (daemon.token === "" || requestId === "")
            return;
        daemon.call("org.coucou.Approvals1", "Decide", [daemon.token, requestId, decision, evidence],
                    function (accepted) {
            daemon.note({ ev: "decide", id: requestId, decision: decision,
                          accepted: accepted === true });
        }, function (error) {
            daemon.note({ ev: "decide_error", id: requestId, error: error });
        });
    }

    function answer(requestId, answers, evidence) {
        if (daemon.token === "" || requestId === "" || answers === "")
            return;
        daemon.call("org.coucou.Approvals1", "Answer", [daemon.token, requestId, answers, evidence],
                    function (accepted) {
            daemon.note({ ev: "answer", id: requestId, accepted: accepted === true });
        }, function (error) {
            daemon.note({ ev: "answer_error", id: requestId, error: error });
        });
    }

    function handBack(requestId) {
        if (daemon.token === "" || requestId === "")
            return;
        daemon.call("org.coucou.Approvals1", "HandBack", [daemon.token, requestId], function () {
            daemon.note({ ev: "hand_back", id: requestId });
        }, function (error) {
            daemon.note({ ev: "hand_back_error", id: requestId, error: error });
        });
    }

    // ── Sessions ─────────────────────────────────────────────────────────────
    function focusSession(sessionId) {
        if (sessionId === "")
            return;
        daemon.call("org.coucou.Sessions1", "Focus", [sessionId], function () {
        }, function (error) {
            daemon.fail("focus", error);
        });
    }

    function reply(sessionId, text) {
        const clean = Logic.replyText(text);
        if (sessionId === "" || clean === "")
            return false;
        daemon.call("org.coucou.Sessions1", "Reply", [sessionId, clean, true], function () {
            daemon.note({ ev: "reply_sent", textChars: clean.length });
        }, function (error) {
            daemon.fail("reply", error);
        });
        return true;
    }

    function sendKey(sessionId, key) {
        if (sessionId === "" || !Logic.keyAllowed(key))
            return false;
        daemon.call("org.coucou.Sessions1", "SendKeys", [sessionId, [String(key)]], function () {
            daemon.note({ ev: "key", key: String(key) });
        }, function (error) {
            daemon.fail("send_keys", error);
        });
        return true;
    }

    function markSeen(sessionId) {
        if (sessionId === "")
            return;
        daemon.call("org.coucou.Sessions1", "MarkSeen", [sessionId], function () {
            // The daemon emits the new Session too; this keeps the badge off
            // while that arrives.
            const session = daemon.byId[sessionId];
            if (session && session.seen === false) {
                session.seen = true;
                daemon.touch();
            }
        }, function (error) {
            daemon.note({ ev: "mark_seen_error", error: error });
        });
    }

    function readScreen(sessionId) {
        if (sessionId === "")
            return;
        daemon.call("org.coucou.Sessions1", "ReadScreen", [sessionId, 40], function (text) {
            if (daemon.screenSession !== sessionId && daemon.screenSession !== "")
                return;
            daemon.screenSession = sessionId;
            daemon.screenText = String(text === undefined || text === null ? "" : text);
            daemon.screenError = "";
        }, function (error) {
            daemon.screenSession = sessionId;
            daemon.screenText = "";
            daemon.screenError = error;
        });
    }

    function launch(json) {
        if (json === "")
            return;
        daemon.call("org.coucou.Sessions1", "Launch", [json], function (session) {
            daemon.note({ ev: "launched", session: String(session || "") });
            daemon.launched(String(session || ""));
        }, function (error) {
            daemon.launchFailed(error);
            daemon.fail("launch", error);
        });
    }

    function loadHarnesses() {
        daemon.call("org.coucou.Harnesses1", "List", [], function (json) {
            let list = null;
            try {
                list = JSON.parse(String(json));
            } catch (e) {
                daemon.note({ ev: "harnesses_parse" });
                return;
            }
            if (!Array.isArray(list))
                return;
            daemon.harnesses = list;
            daemon.note({ ev: "harnesses", count: list.length });
        }, function (error) {
            daemon.note({ ev: "harnesses_error", error: error });
        });
    }

    // ── The character ────────────────────────────────────────────────────────
    // Daemon1.Companion is authoritative when it answers: the overall state and
    // the units the daemon assigned. The panel falls back to the model.
    function refreshCompanion() {
        if (!daemon.registered)
            return;
        daemon.call("org.coucou.Daemon1", "Companion", [], function (json) {
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                daemon.note({ ev: "companion_parse" });
                return;
            }
            if (!data || typeof data !== "object")
                return;
            daemon.companion = data;
            daemon.note({ ev: "companion", state: String(data.state || ""),
                          units: data.units ? Object.keys(data.units).length : 0 });
        }, function (error) {
            daemon.note({ ev: "companion_error", error: error });
        });
    }

    /** A session's unit: the daemon's assignment first, the session's own next. */
    function unitFor(session, fallback) {
        const id = session && session.id ? String(session.id) : "";
        const assigned = id !== "" && daemon.companion.units ? daemon.companion.units[id] : undefined;
        if (assigned !== undefined && assigned !== null && assigned !== "")
            return String(assigned);
        if (session && session.unit)
            return String(session.unit);
        return fallback === undefined ? "" : String(fallback);
    }

    function loadSettings() {
        daemon.call("org.coucou.Daemon1", "GetSettings", [], function (json) {
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                daemon.note({ ev: "settings_parse" });
                return;
            }
            if (!data || typeof data !== "object")
                return;
            daemon.settings = data;
            daemon.note({ ev: "settings", keys: Object.keys(data).length,
                          companion: data.companion ? String(data.companion) : "" });
        }, function (error) {
            daemon.note({ ev: "settings_error", error: error });
        });
    }

    /**
     * The companion choice goes to the daemon when the daemon accepts it
     * (SetSettings), and the widget's own config is always written by the
     * caller as well, so the choice survives either way. Returns nothing; the
     * outcome is logged for the tests.
     */
    function setCompanion(dir) {
        if (!daemon.registered)
            return;
        const changes = JSON.stringify({ companion: String(dir) });
        daemon.call("org.coucou.Daemon1", "SetSettings", [changes], function (json) {
            daemon.note({ ev: "companion_set", ok: true });
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                return;
            }
            if (data && typeof data === "object")
                daemon.settings = data;
        }, function (error) {
            // The mock refuses keys its fixture does not hold; the widget's own
            // config still carries the choice.
            daemon.note({ ev: "companion_set", ok: false, error: error });
        });
    }

    // ── Starting the service ─────────────────────────────────────────────────
    // executable engine the old widget used.
    P5Support.DataSource {
        id: runner
        engine: "executable"
        onNewData: function (source, data) {
            runner.disconnectSource(source);
            if (source === daemon.startCommand) {
                const code = data["exit code"];
                daemon.note({ ev: "start_service", exit: Number(code) });
                if (code !== 0)
                    daemon.fail("start_service", String(data["stderr"] || "").trim().slice(0, 200));
            } else if (source === daemon.soundCommand) {
                daemon.readSoundPaths(String(data["stdout"] || ""));
            }
        }
    }

    readonly property string startCommand: "systemctl --user start coucoud.service"
    readonly property string soundCommand:
        'd="$HOME/.local/share/coucou-lab/sounds"; for n in approval finish error send; ' +
        'do [ -f "$d/$n.wav" ] && echo "$n|$d/$n.wav"; done'

    function startService() {
        runner.connectSource(daemon.startCommand);
    }

    function readSoundPaths(output) {
        const map = {};
        const lines = String(output || "").split("\n");
        for (let i = 0; i < lines.length; ++i) {
            const bar = lines[i].indexOf("|");
            if (bar <= 0)
                continue;
            map[lines[i].slice(0, bar)] = lines[i].slice(bar + 1);
        }
        daemon.soundPaths = map;
        daemon.note({ ev: "sounds", files: Object.keys(map).length });
    }

    Component.onCompleted: {
        daemon.note({ ev: "client_start", registered: daemon.registered });
        runner.connectSource(daemon.soundCommand);
    }

    // ── The wires ────────────────────────────────────────────────────────────
    Watcher {
        id: sessionsWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Sessions1"
        enabled: daemon.registered
        onChanged: function (id, json) { daemon.applyChanged(id, json) }
        onRemoved: function (id) { daemon.applyRemoved(id) }
        onTopologyChanged: function () { daemon.refreshTopology() }
    }

    Watcher {
        id: approvalsWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Approvals1"
        enabled: daemon.registered
        onRequested: function (json) { daemon.addRequest(json) }
        onResolved: function (request, outcome, by) { daemon.resolveRequest(request, outcome, by) }
    }

    Watcher {
        id: daemonWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Daemon1"
        enabled: daemon.registered
        onReaction: function (mood) {
            daemon.note({ ev: "reaction", mood: String(mood) });
            daemon.reaction(mood);
            // The daemon's view of the character may have moved with the mood.
            daemon.refreshCompanion();
        }
        onSettingsChanged: function (json) {
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                return;
            }
            if (data && typeof data === "object")
                daemon.settings = data;
        }
    }

    // The companion is a small value; polling it every 10 s costs nothing and
    // keeps the panel right when a state change came from a source the widget
    // does not model itself.
    Timer {
        interval: 10000
        repeat: true
        running: daemon.registered
        onTriggered: daemon.refreshCompanion()
    }

    Watcher {
        id: harnessesWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Harnesses1"
        enabled: daemon.registered
        onChanged: function () { daemon.loadHarnesses() }
    }
}
