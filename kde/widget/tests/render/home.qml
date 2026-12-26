// Home, drawn off screen with invented sessions (see ../render-page.py):
// a working session, two that ask (a command, a question), a finish nobody has
// looked at, an error, a space with two tabs, and a request on another machine.
import QtQuick
import QtQuick.Window
import org.kde.kirigami as Kirigami
import "." as Ui

Window {
    id: win
    width: 432
    height: 900
    visible: true
    color: Kirigami.Theme.backgroundColor

    function fill(text, args) {
        for (let i = 0; i < args.length; i++)
            text = text.replace("%" + (i + 1), String(args[i]));
        return text;
    }
    function i18n(text, ...args) { return fill(text, args) }
    function i18np(one, many, ...args) {
        const nums = args.filter(a => typeof a === "number");
        return fill(nums[nums.length - 1] === 1 ? one : many, args);
    }
    function s(id, title, harness, state, tab, extra) {
        return Object.assign({ id: id, machine: "local", harness: harness.toLowerCase(), harnessLabel: harness,
            title: title, cwd: "/srv/work/" + id, state: state, seen: true,
            lastActivity: new Date(Date.now() - 1000 * 60 * (id.length * 7)).toISOString(),
            steps: [], tasks: null, pane: { id: id, workspace: "w", tab: tab } }, extra || {});
    }
    QtObject {
        id: fake
        property bool registered: true
        property string errorText: ""
        property var byId: ({})
        property var usagePlans: [{ id: "claude", label: "Claude", windows: [{ label: "5h", usedPct: 62 }, { label: "7d", usedPct: 41 }], source: "screen", asOf: new Date().toISOString(), stale: false }]
        property bool storageAvailable: true
        property var storageProviders: [{ id: "dropbox", label: "Dropbox", state: "uptodate", detail: "up to date" }, { id: "gdrive", label: "Google Drive", state: "unmounted" }]
        property var recentFiles: [{ path: "/srv/files/figure-3.png" }]
        property var requests: [
            { id: "r1", session: "bb", kind: "permission", tool: "Bash", command: "cargo test --workspace -- --nocapture" },
            { id: "r2", session: "dddd", kind: "question", questions: [{ question: "Which branch should the fix land on?", options: [{ label: "main" }, { label: "release" }] }] },
            { id: "r3", session: "elsewhere", kind: "permission", tool: "Edit", command: "src/lib.rs" }
        ]
        property var rows: [
            { kind: "machine", machine: { id: "local", label: "Laptop", reachable: true } },
            { kind: "workspace", workspace: { id: "w1", label: "Parser rewrite", focused: true, tabs: [{ id: "t1", label: "main" }] } },
            { kind: "session", session: win.s("a", "Tokenizer tests", "Claude Code", "working", "t1", { steps: [{ text: "Edit src/tokenizer.rs" }], tasks: { done: 2, total: 5 } }) },
            { kind: "session", session: win.s("bb", "Grammar cleanup", "Codex", "blocked", "t1") },
            { kind: "session", session: win.s("ccc", "Benchmarks", "opencode", "done", "t1", { seen: false }) },
            { kind: "workspace", workspace: { id: "w2", label: "Docs site", tabs: [{ id: "t1", label: "writing" }, { id: "t2", label: "2" }] } },
            { kind: "session", session: win.s("dddd", "Migration guide with a rather long title that will not fit", "Claude Code", "blocked", "t1") },
            { kind: "session", session: win.s("eeeee", "", "agy", "idle", "t2") },
            { kind: "workspace", workspace: { id: "w3", label: "Ops", tabs: [{ id: "t1", label: "1" }] } },
            { kind: "session", session: win.s("ffffff", "Log rotation", "Claude Code", "idle", "t1") },
            { kind: "session", session: win.s("ggggggg", "Backup check", "Codex", "error", "t1", { steps: [{ text: "rsync: connection refused" }] }) },
            { kind: "machine", machine: { id: "ws", label: "Workstation", reachable: true, remote: true } },
            { kind: "workspace", workspace: { id: "w9", label: "Sim", tabs: [] } },
            { kind: "session", session: win.s("elsewhere", "Long run", "Claude Code", "blocked", "") }
        ]
        function unitFor(session, fallback) { return "" }
        function shownAtFor(id) { return 0 }
        function shown(id) {}
        function loadStorage() {}
    }
    QtObject { id: fakeUnits; property var art: ({}); function load(dir) {} }

    Ui.HomePage {
        anchors.fill: parent
        anchors.margins: 12
        daemon: fake
        units: fakeUnits
        open: true
    }
}
