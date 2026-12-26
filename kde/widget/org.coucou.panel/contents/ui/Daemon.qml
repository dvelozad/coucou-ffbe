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
import "../code/chat.js" as Chat
import "../code/drop.js" as Drop
import "../code/voice.js" as Voice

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

    // ── Contract 1.1: chat, storage, voice ───────────────────────────────────
    // "unknown" until the daemon answers, "ok" when it does, "absent" when it
    // replies UnknownInterface: the UI hides an interface it cannot have rather
    // than showing a broken page.
    property string chatState: "unknown"
    property string storageState: "unknown"
    property string voiceState: "unknown"
    readonly property bool chatAvailable: chatState === "ok"
    readonly property bool storageAvailable: storageState === "ok"
    readonly property bool voiceAvailable: voiceState === "ok"

    property var chatModels: []
    property string chatModel: ""
    property var chatTurns: []
    property var chatAttachments: []
    property string chatStreamTurn: ""
    property string chatError: ""
    property string deltaNotedFor: ""

    property var storageProviders: []
    property var storageProjects: []
    property var recentFiles: []
    property var projectRecents: ({})
    // The drop sheet's job: one transfer at a time, the way a user drops one
    // set of files; retry flags and the last request live with it.
    property var transfer: ({})
    // Destination paths from finished FileTo jobs, per source path: they are
    // what "Copy share link" works on.
    property var copiedTo: ({})

    property var voiceStatus: ({})
    property var dictations: []
    property var dictationText: ({})
    property var meetings: []
    property string voiceNotice: ""
    property string voiceError: ""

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
    // The open session's conversation (contract 1.2); source "none" means "show the screen".
    property string transcriptSession: ""
    property string transcriptSource: ""
    property string transcriptRaw: ""
    property var transcriptItems: []
    // What it is doing now ({ text, kind }), its status lines and its input draft.
    property var transcriptActivity: null
    property var transcriptStatus: ({})
    property string transcriptDraft: ""
    // The parts of a session that are not lines: its task list ({ items, done,
    // total, more } or null) and the sub-agents it started.
    property var transcriptTasks: null
    property var transcriptAgents: []
    property string screenError: ""

    signal reaction(string mood)
    signal requestArrived(var request)
    signal filesOffered(var paths)
    /** A screen edge given to Coucou was reached: "" or the edge's name. */
    signal revealAsked(string edge)
    signal launched(string session)
    signal launchFailed(string message)
    signal shareLinkReady(string url, string path)
    signal chatReplied()
    signal chatReplyFailed()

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
                const text = reply.error && reply.error.message ? String(reply.error.message) : "";
                if (err) err(name, text);
                else note({ ev: "call_error", member: member, error: name });
                return;
            }
            let value = reply.value;
            if (value !== undefined && value !== null && value.value !== undefined)
                value = value.value;
            if (ok) ok(value);
        }, function (reply) {
            const name = reply && reply.error ? String(reply.error.name) : "?";
            const text = reply && reply.error && reply.error.message ? String(reply.error.message) : "";
            if (err) err(name, text);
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
                daemon.loadChat();
                daemon.loadStorage();
                daemon.loadUsage();
                daemon.loadVoice();
                daemon.note({ ev: "name_up" });
            } else {
                daemon.token = "";
                daemon.clearAll();
                daemon.chatState = "unknown";
                daemon.storageState = "unknown";
                daemon.voiceState = "unknown";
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
        daemon.chatModels = [];
        daemon.chatModel = "";
        daemon.chatTurns = [];
        daemon.chatAttachments = [];
        daemon.chatStreamTurn = "";
        daemon.chatError = "";
        daemon.storageProviders = [];
        daemon.storageProjects = [];
        daemon.recentFiles = [];
        daemon.projectRecents = ({});
        daemon.transfer = ({});
        daemon.copiedTo = ({});
        daemon.voiceStatus = ({});
        daemon.dictations = [];
        daemon.dictationText = ({});
        daemon.meetings = [];
        daemon.voiceNotice = "";
        daemon.voiceError = "";
        daemon.lab = null;
        daemon.labState = "unknown";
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

    // ── Contract 1.6: allow rules, typed answers, plan usage ────────────────
    // Allow this request and remember it as a rule (the daemon decides whether
    // a rule may be made; `done` gets { allowed, rule, why }).
    function decideAlways(requestId, evidence, done) {
        if (daemon.token === "" || requestId === "")
            return;
        daemon.call("org.coucou.Approvals1", "DecideAlways", [daemon.token, requestId, evidence], function (json) {
            let reply = null;
            try { reply = JSON.parse(String(json)); } catch (e) { reply = null; }
            daemon.note({ ev: "decide_always", id: requestId, allowed: !!(reply && reply.allowed), rule: !!(reply && reply.rule) });
            daemon.loadRules();
            if (done) done(reply);
        }, function (error) {
            daemon.note({ ev: "decide_always_error", id: requestId, error: error });
            if (done) done(null);
        });
    }

    // A question answered with words the user typed ("Other…").
    function answerText(requestId, text, evidence) {
        if (daemon.token === "" || requestId === "" || String(text).trim() === "")
            return;
        daemon.call("org.coucou.Approvals1", "AnswerText", [daemon.token, requestId, String(text), evidence],
                    function (accepted) {
            daemon.note({ ev: "answer_text", id: requestId, accepted: accepted === true });
        }, function (error) {
            daemon.note({ ev: "answer_text_error", id: requestId, error: error });
        });
    }

    // The allow rules: [{ id, harness, tool, match, cwd, createdAt }].
    property var allowRules: []
    function loadRules() {
        daemon.call("org.coucou.Approvals1", "Rules", [], function (json) {
            const list = parseArray(json);
            daemon.allowRules = list === null ? [] : list;
        }, function () { daemon.allowRules = []; });
    }
    function removeRule(id) {
        daemon.call("org.coucou.Approvals1", "RemoveRule", [String(id)], function () {
            daemon.loadRules();
        }, function (error) { daemon.note({ ev: "remove_rule_error", error: error }); });
    }

    // Plan usage: [{ id, label, windows: [{ label, usedPct, resetsAt }], source, asOf, stale }].
    property var usagePlans: []
    function loadUsage() {
        daemon.call("org.coucou.Usage1", "Snapshot", [], function (json) {
            let data = null;
            try { data = JSON.parse(String(json)); } catch (e) { data = null; }
            daemon.usagePlans = data && Array.isArray(data.plans) ? data.plans : [];
        }, function () { daemon.usagePlans = []; });
    }

    // Usage1.Changed carries the whole snapshot, exactly as Snapshot returns it
    // (CONTRACT.md, "Added in 1.6: plan usage").
    function applyUsage(json) {
        let data = null;
        try { data = JSON.parse(String(json)); } catch (e) { data = null; }
        daemon.usagePlans = data && Array.isArray(data.plans) ? data.plans : [];
    }

    // ── Contract 1.7: Mission Control (Lab1) ────────────────────────────────
    // The dashboard's last snapshot, or null before it answers. Its sections
    // stay while the dashboard is away and `reachable` says whether the last
    // poll got an answer. Folded sections live here, not in the page, so
    // switching pages and coming back keeps them while the popup lives.
    property var lab: null
    property string labState: "unknown"
    property var labFolded: ({})

    /** Ask for the last snapshot; this is also what keeps the daemon polling. */
    function loadLab() {
        if (!daemon.registered || daemon.labState === "absent")
            return;
        daemon.call("org.coucou.Lab1", "Snapshot", [], function (json) {
            daemon.applyLab(json);
            daemon.labState = "ok";
            daemon.note({ ev: "lab", reachable: daemon.lab !== null && daemon.lab.reachable === true });
        }, function (error, message) {
            if (daemon.isUnknownInterface(error, message)) {
                daemon.labState = "absent";
                daemon.lab = null;
                daemon.note({ ev: "interface", name: "lab", available: false });
                return;
            }
            // A failed read is not the popup's error band: Mission Control's
            // own reachability is what the page shows, from the last snapshot.
            daemon.note({ ev: "lab_error", error: String(error || "?") });
        });
    }

    function applyLab(json) {
        let data = null;
        try { data = JSON.parse(String(json)); } catch (e) { data = null; }
        if (!data || typeof data !== "object")
            return;
        daemon.lab = data;
        daemon.labState = "ok";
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

    // Formulas LaTeX drew (contract 1.3): "d|#colour|tex" -> { path, width,
    // height } or false. mathRev moves when one arrives, so texts are redrawn.
    property var mathStore: ({})
    property int mathRev: 0
    property bool mathBump: false

    function mathFor(tex, display, color, scale) {
        const key = (display ? "d|" : "i|") + String(color) + "|" + scale + "|" + String(tex);
        const have = daemon.mathStore[key];
        if (have !== undefined)
            return have === false || have === "pending" ? null : have;
        daemon.mathStore[key] = "pending";
        daemon.call("org.coucou.Daemon1", "RenderMath", [String(tex), display === true, String(color), Math.round(scale)], function (text) {
            let got = null;
            try { got = JSON.parse(String(text)); } catch (e) { got = null; }
            daemon.mathStore[key] = got && got.ok === true ? got : false;
            if (!daemon.mathBump) {
                daemon.mathBump = true;
                Qt.callLater(function () { daemon.mathBump = false; daemon.mathRev += 1; });
            }
        }, function () { daemon.mathStore[key] = false; });
        return null;
    }

    // One read of a session at a time: a session on another machine can take
    // seconds, and the page asks again before that.
    property string transcriptAsking: ""

    function loadTranscript(sessionId) {
        if (sessionId === "" || daemon.transcriptAsking === sessionId)
            return;
        daemon.transcriptAsking = sessionId;
        daemon.call("org.coucou.Sessions1", "Transcript", [sessionId, 120], function (text) {
            if (daemon.transcriptAsking === sessionId)
                daemon.transcriptAsking = "";
            const raw = String(text === undefined || text === null ? "" : text);
            if (daemon.transcriptSession === sessionId && daemon.transcriptRaw === raw)
                return;
            let data = null;
            try { data = JSON.parse(raw); } catch (e) { data = null; }
            daemon.transcriptSession = sessionId;
            daemon.transcriptRaw = raw;
            daemon.transcriptSource = data && data.source ? String(data.source) : "none";
            daemon.transcriptItems = data && Array.isArray(data.items) ? data.items : [];
            daemon.transcriptActivity = data && data.activity ? data.activity : null;
            daemon.transcriptStatus = data && data.status ? data.status : ({});
            daemon.transcriptDraft = data && data.draft ? String(data.draft) : "";
            daemon.transcriptTasks = data && data.tasks ? data.tasks : null;
            daemon.transcriptAgents = data && Array.isArray(data.agents) ? data.agents : [];
        }, function (error) {
            // An older daemon, or a session that left: the screen is shown instead.
            if (daemon.transcriptAsking === sessionId)
                daemon.transcriptAsking = "";
            daemon.transcriptSession = sessionId;
            daemon.transcriptRaw = "";
            daemon.transcriptSource = "none";
            daemon.transcriptItems = [];
            daemon.transcriptActivity = null;
            daemon.transcriptStatus = ({});
            daemon.transcriptDraft = "";
            daemon.transcriptTasks = null;
            daemon.transcriptAgents = [];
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

    // ── Chat (Chat1) ─────────────────────────────────────────────────────────
    // The conversation is "" (the contract's main one). The daemon streams into
    // an assistant turn that History already carries, so the view only has to
    // append Delays and re-read History when a turn it never saw starts.
    function isUnknownInterface(errorName, message) {
        return Logic.interfaceMissing(errorName, message);
    }

    function loadChat() {
        if (!daemon.registered || daemon.chatState === "absent")
            return;
        daemon.call("org.coucou.Chat1", "Models", [], function (json) {
            const list = parseArray(json);
            if (list === null)
                return;
            const shown = Chat.shownModels(list);
            daemon.chatModels = shown;
            daemon.chatModel = Chat.currentModel(shown);
            daemon.chatState = "ok";
            daemon.note({ ev: "chat_models", count: list.length,
                          available: list.filter(function (m) { return m && m.available !== false; }).length });
        }, function (error, message) {
            daemon.interfaceFailed("chat", error, message, "Chat1.Models");
        });
        daemon.chatHistory();
    }

    function chatHistory() {
        if (!daemon.registered)
            return;
        daemon.call("org.coucou.Chat1", "History", [daemon.chatConversation], function (json) {
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                daemon.note({ ev: "chat_history_parse" });
                return;
            }
            if (!data || typeof data !== "object")
                return;
            daemon.chatTurns = Array.isArray(data.turns) ? data.turns : [];
            if (data.model !== undefined && data.model !== null && String(data.model) !== "")
                daemon.chatModel = String(data.model);
            daemon.chatState = "ok";
            daemon.chatError = "";
            daemon.chatStreamTurn = Chat.streamingTurn(daemon.chatTurns);
            daemon.note({ ev: "chat_history", turns: daemon.chatTurns.length,
                          streaming: daemon.chatStreamTurn !== "" });
        }, function (error, message) {
            daemon.interfaceFailed("chat", error, message, "Chat1.History");
        });
    }

    function parseArray(json) {
        let list = null;
        try {
            list = JSON.parse(String(json));
        } catch (e) {
            return null;
        }
        return Array.isArray(list) ? list : null;
    }

    /** One interface answered UnknownInterface: hide its UI until a restart. */
    function interfaceFailed(which, error, message, where) {
        if (daemon.isUnknownInterface(error, message)) {
            if (which === "chat") daemon.chatState = "absent";
            else if (which === "storage") daemon.storageState = "absent";
            else if (which === "voice") daemon.voiceState = "absent";
            daemon.note({ ev: "interface", name: which, available: false });
        } else {
            // The error's text can name a file or a path; only its name is safe.
            daemon.note({ ev: "call_error", where: where, error: String(error || "?") });
        }
    }

    function chatSend() {
        if (daemon.chatModel === "" && daemon.chatModels.length === 0)
            return false;
        const text = Chat.cleanMessage(daemon.chatDraftText);
        if (text === "")
            return false;
        daemon.chatError = "";
        daemon.call("org.coucou.Chat1", "Send",
                    [daemon.chatConversation, text, daemon.chatAttachments.slice(), daemon.chatModel],
                    function (turn) {
            const id = String(turn === undefined || turn === null ? "" : turn);
            if (id !== "")
                daemon.chatStreamTurn = id;
            daemon.chatDraftText = "";
            daemon.note({ ev: "chat_send", turn: id, chars: text.length,
                          attachments: daemon.chatAttachments.length });
            daemon.chatHistory();
            daemon.chatList();
        }, function (error, message) {
            if (daemon.isUnknownInterface(error, message)) {
                daemon.interfaceFailed("chat", error, message, "Chat1.Send");
                return;
            }
            daemon.chatError = String(message || error || "");
            daemon.note({ ev: "chat_send_error", error: String(error || "?"),
                          chars: String(message || "").length });
        });
        return true;
    }

    // The draft box's text is owned here so a page reload (page switch) does
    // not lose what was typed.
    property string chatDraftText: ""

    function chatStop() {
        const turn = daemon.chatStreamTurn !== "" ? daemon.chatStreamTurn : Chat.streamingTurn(daemon.chatTurns);
        if (turn === "")
            return;
        daemon.call("org.coucou.Chat1", "Stop", [turn], function () {
            daemon.note({ ev: "chat_stop", turn: turn });
        }, function (error, message) {
            daemon.note({ ev: "chat_stop_error", error: String(error || "?") });
        });
    }

    // ── Several conversations (contract 1.6) ────────────────────────────────
    // The one on show ("" is the main one), and the saved ones, newest first.
    property string chatConversation: ""
    property var chatConversations: []

    function chatList() {
        daemon.call("org.coucou.Chat1", "Conversations", [], function (json) {
            const list = parseArray(json);
            daemon.chatConversations = list === null ? [] : list;
        }, function () { daemon.chatConversations = []; });
    }

    /** A fresh conversation; the one that was open stays saved. */
    function chatNew() {
        daemon.chatConversation = "c-" + Date.now().toString(36);
        daemon.chatTurns = [];
        daemon.chatAttachments = [];
        daemon.chatError = "";
        daemon.chatStreamTurn = "";
        daemon.chatDraftText = "";
        daemon.note({ ev: "chat_new" });
    }

    function chatOpen(id) {
        daemon.chatConversation = String(id);
        daemon.chatAttachments = [];
        daemon.chatError = "";
        daemon.chatStreamTurn = "";
        daemon.chatHistory();
    }

    /** Deletes a saved conversation (the daemon's Reset). */
    function chatDelete(id) {
        const which = String(id);
        daemon.call("org.coucou.Chat1", "Reset", [which], function () {
            daemon.note({ ev: "chat_delete" });
            if (daemon.chatConversation === which)
                daemon.chatNew();
            daemon.chatList();
        }, function (error, message) {
            daemon.chatError = String(message || error || "");
        });
    }

    function chatReset() {
        daemon.chatNew();
    }

    function chatSetModel(modelId) {
        const id = String(modelId === undefined || modelId === null ? "" : modelId);
        if (id === "" || id === daemon.chatModel)
            return;
        daemon.call("org.coucou.Chat1", "SetModel", [id], function () {
            daemon.chatModel = id;
            daemon.chatError = "";
            daemon.note({ ev: "chat_model", id: id });
            // Models is where `current` moves; read it again.
            daemon.loadChat();
        }, function (error, message) {
            if (daemon.isUnknownInterface(error, message)) {
                daemon.interfaceFailed("chat", error, message, "Chat1.SetModel");
                return;
            }
            daemon.chatError = String(message || error || "");
            daemon.note({ ev: "chat_model_error", error: String(error || "?") });
        });
    }

    function chatAttach(paths) {
        const added = daemon.chatAttachments.slice();
        (paths || []).forEach(function (path) {
            if (String(path) !== "" && added.indexOf(String(path)) < 0)
                added.push(String(path));
        });
        daemon.chatAttachments = added;
        daemon.note({ ev: "chat_attach", count: added.length });
    }

    function chatDetach(path) {
        const wanted = String(path === undefined || path === null ? "" : path);
        daemon.chatAttachments = daemon.chatAttachments.filter(function (p) { return p !== wanted; });
    }

    // Delta, Done, Failed. A turn we have never seen came from another surface
    // (a phone, or a dictation): re-read History once, not once per chunk.
    function onChatDelta(turn, text) {
        const id = String(turn || "");
        if (daemon.deltaNotedFor !== id) {
            daemon.deltaNotedFor = id;
            daemon.note({ ev: "chat_delta", turn: id,
                          chars: String(text === undefined || text === null ? "" : text).length });
        }
        if (!Chat.hasTurn(daemon.chatTurns, id)) {
            if (daemon.chatStreamTurn !== id) {
                daemon.chatStreamTurn = id;
                chatUnknownTimer.restart();
            }
            return;
        }
        daemon.chatTurns = Chat.appendDelta(daemon.chatTurns, id, text);
        if (daemon.chatStreamTurn === "")
            daemon.chatStreamTurn = id;
    }

    Timer {
        id: chatUnknownTimer
        interval: 250
        onTriggered: daemon.chatHistory()
    }

    function onChatDone(turn, json) {
        const id = String(turn || "");
        let payload = null;
        try {
            payload = JSON.parse(String(json));
        } catch (e) {
            payload = null;
        }
        if (!Chat.hasTurn(daemon.chatTurns, id)) {
            chatUnknownTimer.restart();
        } else {
            daemon.chatTurns = Chat.completeTurn(daemon.chatTurns, id, payload);
        }
        if (daemon.chatStreamTurn === id)
            daemon.chatStreamTurn = "";
        daemon.note({ ev: "chat_done", turn: id,
                      chars: payload && typeof payload.text === "string" ? payload.text.length : 0,
                      stopped: payload && payload.stopped === true });
        daemon.chatReplied();
    }

    function onChatFailed(turn, error) {
        const id = String(turn || "");
        if (Chat.hasTurn(daemon.chatTurns, id))
            daemon.chatTurns = Chat.failTurn(daemon.chatTurns, id, error);
        if (daemon.chatStreamTurn === id)
            daemon.chatStreamTurn = "";
        daemon.chatError = String(error || "");
        daemon.note({ ev: "chat_failed", turn: id });
        daemon.chatReplyFailed();
    }

    // ── Storage (Storage1) ───────────────────────────────────────────────────
    function loadStorage() {
        if (!daemon.registered || daemon.storageState === "absent")
            return;
        daemon.call("org.coucou.Storage1", "Status", [], function (json) {
            let data = null;
            try {
                data = JSON.parse(String(json));
            } catch (e) {
                return;
            }
            if (!data || typeof data !== "object")
                return;
            daemon.storageProviders = Array.isArray(data.providers) ? data.providers : [];
            daemon.storageState = "ok";
            daemon.note({ ev: "storage", providers: daemon.storageProviders.length });
        }, function (error, message) {
            daemon.interfaceFailed("storage", error, message, "Storage1.Status");
        });
        daemon.call("org.coucou.Storage1", "Projects", [], function (json) {
            const list = daemon.parseArray(json);
            if (list === null)
                return;
            daemon.storageProjects = list;
            daemon.storageState = "ok";
            daemon.note({ ev: "storage_projects", count: list.length });
            daemon.loadProjectRecents();
        }, function (error, message) {
            daemon.interfaceFailed("storage", error, message, "Storage1.Projects");
        });
        daemon.call("org.coucou.Storage1", "Recent", ["", 5], function (json) {
            const list = daemon.parseArray(json);
            if (list === null)
                return;
            daemon.recentFiles = list;
            daemon.note({ ev: "storage_recent", count: list.length });
        }, function (error, message) {
            daemon.interfaceFailed("storage", error, message, "Storage1.Recent");
        });
    }

    /** Three newest files per project, for the card next to a workspace. */
    function loadProjectRecents() {
        const projects = daemon.storageProjects.slice(0, 12);
        projects.forEach(function (project) {
            if (!project || String(project.id || "") === "")
                return;
            daemon.call("org.coucou.Storage1", "Recent", [String(project.id), 3], function (json) {
                const list = daemon.parseArray(json);
                if (list === null)
                    return;
                const next = {};
                for (const key in daemon.projectRecents)
                    next[key] = daemon.projectRecents[key];
                next[String(project.id)] = list;
                daemon.projectRecents = next;
            }, function (error, message) {
                daemon.interfaceFailed("storage", error, message, "Storage1.Recent");
            });
        });
    }

    /** FileTo: copy a dropped file into a project's cloud folder. */
    function fileTo(files, project, subdir, optionsJson) {
        const paths = (files || []).map(String).filter(function (p) { return p !== ""; });
        if (paths.length === 0 || String(project || "") === "")
            return false;
        daemon.startTransfer({
            kind: "project", files: paths, project: String(project),
            subdir: String(subdir || ""), target: "",
            options: String(optionsJson || Drop.transferOptions())
        });
        daemon.call("org.coucou.Storage1", "FileTo",
                    [paths, String(project), String(subdir || ""),
                     daemon.transfer.options],
                    function (job) {
            daemon.transferRunning(String(job === undefined || job === null ? "" : job));
        }, function (error, message) {
            daemon.transferRefused(error, message);
        });
        return true;
    }

    /** Upload: copy a dropped file to a provider path such as gdrive:Shared/x. */
    function upload(files, target, optionsJson) {
        const paths = (files || []).map(String).filter(function (p) { return p !== ""; });
        const where = String(target || "");
        if (paths.length === 0 || where.indexOf(":") < 0)
            return false;
        daemon.startTransfer({
            kind: "upload", files: paths, project: "", subdir: "", target: where,
            options: String(optionsJson || Drop.transferOptions())
        });
        daemon.call("org.coucou.Storage1", "Upload", [paths, where, daemon.transfer.options],
                    function (job) {
            daemon.transferRunning(String(job === undefined || job === null ? "" : job));
        }, function (error, message) {
            daemon.transferRefused(error, message);
        });
        return true;
    }

    function startTransfer(request) {
        daemon.transfer = {
            job: "", kind: request.kind, files: request.files,
            project: request.project, subdir: request.subdir, target: request.target,
            options: request.options, state: "sending", percent: 0,
            message: "", flag: "", done: null
        };
    }

    function transferRunning(job) {
        const next = {};
        for (const key in daemon.transfer)
            next[key] = daemon.transfer[key];
        next.job = String(job);
        next.state = "running";
        next.percent = 0;
        daemon.transfer = next;
        daemon.note({ ev: "job", job: next.job, state: "running",
                      files: next.files.length });
    }

    /** A refusal is not a failure: the sheet asks for the missing confirmation. */
    function transferRefused(error, message) {
        const refused = Drop.refusal(error, message);
        const next = {};
        for (const key in daemon.transfer)
            next[key] = daemon.transfer[key];
        next.job = "";
        next.state = refused === null ? "error" : "refused";
        next.flag = refused === null ? "" : refused.flag;
        next.message = String(message || error || "");
        daemon.transfer = next;
        daemon.note({ ev: "job", state: next.state, flag: next.flag,
                      error: String(error || "?"), files: next.files.length });
    }

    /** "Send anyway": the same transfer with the confirmation the daemon asked for. */
    function retryTransfer(flag) {
        const t = daemon.transfer;
        if (!t || !t.files || t.files.length === 0)
            return false;
        const options = Drop.optionsWithFlag(t.options, String(flag || ""));
        if (t.kind === "project")
            return daemon.fileTo(t.files, t.project, t.subdir, options);
        return daemon.upload(t.files, t.target, options);
    }

    function onJobProgress(job, json) {
        let data = null;
        try {
            data = JSON.parse(String(json));
        } catch (e) {
            return;
        }
        if (!data)
            return;
        daemon.note({ ev: "job_progress", job: String(data.job || job || ""),
                      percent: Drop.progressPercent(data) });
        if (String(data.job || job) !== String(daemon.transfer.job || ""))
            return;
        const next = {};
        for (const key in daemon.transfer)
            next[key] = daemon.transfer[key];
        next.percent = Drop.progressPercent(data);
        next.file = String(data.file || "");
        daemon.transfer = next;
    }

    function onJobDone(job, json) {
        let data = null;
        try {
            data = JSON.parse(String(json));
        } catch (e) {
            data = null;
        }
        const finished = data || {};
        const files = Array.isArray(finished.files) ? finished.files : [];
        const copied = {};
        for (const key in daemon.copiedTo)
            copied[key] = daemon.copiedTo[key];
        files.forEach(function (file) {
            if (file && file.from && file.to)
                copied[String(file.from)] = String(file.to);
        });
        daemon.copiedTo = copied;
        daemon.note({ ev: "job_done", job: String(job || ""),
                      ok: finished.ok !== false, files: files.length });
        if (String(job || "") !== String(daemon.transfer.job || ""))
            return;
        const next = {};
        for (const key in daemon.transfer)
            next[key] = daemon.transfer[key];
        next.state = finished.ok === false ? "error" : "done";
        next.percent = finished.ok === false ? next.percent : 100;
        next.done = files;
        next.message = finished.ok === false ? String(finished.error || "") : "";
        daemon.transfer = next;
        daemon.loadStorage();
    }

    function shareLink(path) {
        const file = String(path === undefined || path === null ? "" : path);
        if (file === "")
            return;
        daemon.call("org.coucou.Storage1", "ShareLink", [file], function (url) {
            const link = String(url === undefined || url === null ? "" : url);
            daemon.note({ ev: "share_link", chars: link.length });
            daemon.shareLinkReady(link, file);
        }, function (error, message) {
            daemon.interfaceFailed("storage", error, message, "Storage1.ShareLink");
            daemon.note({ ev: "share_link_error", error: String(error || "?") });
        });
    }

    function reveal(path) {
        if (String(path || "") === "")
            return;
        daemon.call("org.coucou.Storage1", "Reveal", [String(path)], function () {
        }, function (error, message) {
            daemon.interfaceFailed("storage", error, message, "Storage1.Reveal");
        });
    }

    /** Copy dropped files into a session's prompt (not submitted). */
    function dropFiles(sessionId, paths) {
        const id = String(sessionId || "");
        const files = (paths || []).map(String).filter(function (p) { return p !== ""; });
        if (id === "" || files.length === 0)
            return false;
        daemon.call("org.coucou.Sessions1", "DropFiles", [id, files], function () {
            daemon.note({ ev: "drop_files", session: id, files: files.length });
        }, function (error, message) {
            daemon.fail("drop_files", error);
            daemon.note({ ev: "drop_files_error", error: String(error || "?") });
        });
        return true;
    }

    // ── Voice (Voice1) ───────────────────────────────────────────────────────
    function loadVoice() {
        if (!daemon.registered || daemon.voiceState === "absent")
            return;
        daemon.call("org.coucou.Voice1", "Status", [], function (json) {
            const data = daemon.parseObject(json);
            if (data === null)
                return;
            daemon.voiceStatus = data;
            daemon.voiceState = "ok";
            daemon.note({ ev: "voice", hex: String(data.hex || ""),
                          state: Voice.stateOf(data), meetings: daemon.meetings.length });
        }, function (error, message) {
            daemon.interfaceFailed("voice", error, message, "Voice1.Status");
        });
        daemon.voiceHistory(false);
        daemon.voiceMeetings();
    }

    function parseObject(json) {
        let data = null;
        try {
            data = JSON.parse(String(json));
        } catch (e) {
            return null;
        }
        return data && typeof data === "object" ? data : null;
    }

    /**
     * Dictations without their text unless the user expands one: `withText`
     * is only turned on by that click, and text is kept in memory only.
     */
    function voiceHistory(withText) {
        daemon.call("org.coucou.Voice1", "History", ["", 20, withText === true],
                    function (json) {
            const list = daemon.parseArray(json);
            if (list === null)
                return;
            if (withText === true) {
                const texts = {};
                list.forEach(function (entry) {
                    if (entry && typeof entry.text === "string")
                        texts[Voice.dictationKey(entry)] = entry.text;
                });
                daemon.dictationText = texts;
            }
            daemon.dictations = list.map(Voice.dictationRow);
            daemon.voiceState = "ok";
            daemon.note({ ev: "voice_history", count: list.length, text: withText === true });
        }, function (error, message) {
            daemon.interfaceFailed("voice", error, message, "Voice1.History");
        });
    }

    function voiceMeetings() {
        daemon.call("org.coucou.Voice1", "Meetings", ["", 20], function (json) {
            const list = daemon.parseArray(json);
            if (list === null)
                return;
            daemon.meetings = list.map(Voice.meetingRow);
            daemon.voiceState = "ok";
            daemon.note({ ev: "voice_meetings", count: list.length });
        }, function (error, message) {
            daemon.interfaceFailed("voice", error, message, "Voice1.Meetings");
        });
    }

    /** Microphone click: start where the user is looking; the second click stops. */
    function toggleDictation(target) {
        if (!daemon.voiceAvailable)
            return;
        const phase = Voice.stateOf(daemon.voiceStatus);
        if (phase === "recording") {
            daemon.stopDictation();
            return;
        }
        if (phase === "transcribing")
            return;
        if (!Voice.hexRunning(daemon.voiceStatus)) {
            daemon.voiceNotice = "hex-missing";
            daemon.note({ ev: "dictation", state: "unavailable", target: "none" });
            return;
        }
        const where = String(target || "");
        if (where === "") {
            daemon.voiceNotice = "no-target";
            return;
        }
        daemon.voiceNotice = "";
        daemon.voiceError = "";
        daemon.call("org.coucou.Voice1", "StartDictation", [where], function () {
            daemon.note({ ev: "dictation", state: "recording",
                          target: Voice.targetKind(where) });
        }, function (error, message) {
            if (daemon.isUnknownInterface(error, message)) {
                daemon.interfaceFailed("voice", error, message, "Voice1.StartDictation");
                return;
            }
            daemon.voiceError = String(message || error || "");
            daemon.note({ ev: "dictation_error", error: String(error || "?") });
        });
    }

    function stopDictation() {
        daemon.call("org.coucou.Voice1", "StopDictation", [], function (result) {
            let data = null;
            try {
                data = JSON.parse(String(result));
            } catch (e) {
                data = null;
            }
            const ok = data ? data.ok === true : false;
            const delivered = data ? String(data.delivered || "") : "";
            daemon.note({ ev: "dictation", state: "stopped", ok: ok,
                          delivered: delivered });
            daemon.voiceError = ok ? "" : (data && data.error ? String(data.error) : "");
            // A chat dictation starts a chat turn; read it, never copy its text.
            if (delivered === "chat")
                daemon.chatHistory();
            daemon.loadVoice();
        }, function (error, message) {
            daemon.voiceError = String(message || error || "");
            daemon.note({ ev: "dictation_error", error: String(error || "?") });
        });
    }

    function cancelDictation() {
        daemon.call("org.coucou.Voice1", "CancelDictation", [], function () {
            daemon.note({ ev: "dictation", state: "cancelled" });
            daemon.loadVoice();
        }, function (error) {
            daemon.note({ ev: "dictation_error", error: String(error || "?") });
        });
    }

    function onVoiceState(json) {
        const data = daemon.parseObject(json);
        if (data === null)
            return;
        daemon.voiceStatus = data;
        daemon.voiceState = "ok";
        daemon.note({ ev: "voice_state", state: Voice.stateOf(data),
                      hex: String(data.hex || "") });
        // When a dictation ends without the widget asking (a shortcut), the chat
        // may have gained a turn.
        if (Voice.stateOf(data) === "idle" && daemon.chatState === "ok")
            daemon.chatHistory();
    }

    function meetingToProject(meetingId, projectId) {
        const meeting = String(meetingId || "");
        const project = String(projectId || "");
        if (meeting === "" || project === "")
            return false;
        daemon.call("org.coucou.Voice1", "MeetingToProject", [meeting, project],
                    function (job) {
            daemon.note({ ev: "meeting_saved", job: String(job || ""), project: project });
            daemon.loadStorage();
        }, function (error, message) {
            daemon.interfaceFailed("voice", error, message, "Voice1.MeetingToProject");
            daemon.voiceError = String(message || error || "");
        });
        return true;
    }

    function openHex() {
        daemon.call("org.coucou.Voice1", "OpenHex", [""], function () {
            daemon.note({ ev: "voice", action: "open_hex" });
        }, function (error, message) {
            daemon.interfaceFailed("voice", error, message, "Voice1.OpenHex");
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
        // Files handed over from the desktop (Dolphin, coucouctl): the Drop page takes them.
        onFilesOffered: function (json) {
            let offer = null;
            try { offer = JSON.parse(String(json)); } catch (e) { offer = null; }
            const paths = offer && Array.isArray(offer.files) ? offer.files.map(f => String(f.path || "")).filter(p => p !== "") : [];
            if (paths.length > 0)
                daemon.filesOffered(paths);
        }
        onRevealAsked: function (edge) {
            daemon.revealAsked(String(edge));
        }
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

    Watcher {
        id: chatWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Chat1"
        enabled: daemon.registered
        onChatDelta: function (turn, text) { daemon.onChatDelta(turn, text) }
        onChatDone: function (turn, json) { daemon.onChatDone(turn, json) }
        onChatFailed: function (turn, error) { daemon.onChatFailed(turn, error) }
    }

    Watcher {
        id: storageWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Storage1"
        enabled: daemon.registered
        // Storage1.Changed has no arguments: it means "read them again".
        onChanged: function () { daemon.loadStorage() }
        onJobProgress: function (job, json) { daemon.onJobProgress(job, json) }
        onJobDone: function (job, json) { daemon.onJobDone(job, json) }
    }

    Watcher {
        id: usageWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Usage1"
        enabled: daemon.registered
        // Usage1.Changed(json): the whole snapshot; the first one is Snapshot.
        onChanged: function (id, json) { daemon.applyUsage(json) }
    }

    Watcher {
        id: labWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Lab1"
        enabled: daemon.registered
        // Lab1.Changed(json) carries one string: the watcher hands it over as
        // the second argument (the first is the id of two-argument signals).
        onChanged: function (id, json) { daemon.applyLab(json) }
    }

    Watcher {
        id: voiceWatch
        service: daemon.service
        path: daemon.objectPath
        iface: "org.coucou.Voice1"
        enabled: daemon.registered
        onStateChanged: function (json) { daemon.onVoiceState(json) }
    }
}
