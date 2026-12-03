// Spike 3: a pure-QML D-Bus client for the mock daemon.
//
// This file has no Plasma imports: main.qml wraps it in a PlasmoidItem and
// qml/standalone.qml loads it in a plain Window, so both processes run exactly
// the same client code. It is a measurement harness as much as a widget: every
// important action prints one `SPIKE3 {...}` line with console.log, and every
// 5 s a cumulative summary is also sent to the mock's Log() so the numbers
// survive if stdout is lost.

import QtQuick
import QtQuick.Controls as C
import QtQuick.Layouts
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: root

    readonly property string service: "org.coucou.Spike3"
    readonly property string objPath: "/org/coucou/Sessions"
    readonly property string iface: "org.coucou.Sessions1"

    property string applyMode: "json"          // json | typed
    property bool autoChecks: true
    property bool registered: nameWatcher.registered

    property var rowIndex: ({})
    property var lastRev: ({})
    property var stats: ({
        recv: 0, typedRecv: 0,
        firstSeq: -1, lastSeq: -1, seqGaps: 0, outOfOrder: 0, revGaps: 0,
        latSum: 0, latMax: 0, latBuckets: [0, 0, 0, 0, 0],
        typedLatSum: 0, typedLatMax: 0,
        applySum: 0, applyMax: 0, applyCount: 0, winLatMax: 0, winTypedLatMax: 0,
        rttN: 0, rttSum: 0, rttMin: 999999, rttMax: 0,
        snapshotN: 0, lost: 0, regained: 0
    })
    property int benchDone: 0
    property int selfTestDone: 0
    property int rttLeft: 10
    property int typedSampleDone: 0
    property int typedStepsSample: 0
    property double startedAt: Date.now()

    function note(obj) {
        // console.log is swallowed with a Window root in the Qt 6.11 qml runtime;
        // console.warn prints with QT_FORCE_STDERR_LOGGING=1 and is still console.*
        console.warn("SPIKE3 " + JSON.stringify(obj))
    }

    function recordRtt(ms) {
        var s = root.stats
        s.rttN += 1
        s.rttSum += ms
        if (ms < s.rttMin) s.rttMin = ms
        if (ms > s.rttMax) s.rttMax = ms
    }

    // ── D-Bus plumbing ──────────────────────────────────────────────────────
    function call(member, args, onOk) {
        var msg = new DBus.dbusMessage({
            service: root.service,
            path: root.objPath,
            interface: root.iface,
            member: member,
            arguments: args || []
        })
        var t0 = Date.now()
        DBus.SessionBus.asyncCall(msg, function (reply) {
            if (reply.isError) {
                note({ ev: "call_error", member: member,
                       error: reply.error ? reply.error.name : "?" })
                if (onOk) onOk(null, reply)
                return
            }
            if (onOk) onOk(reply, null, Date.now() - t0)
        }, function (reply) {
            note({ ev: "call_reject", member: member,
                   error: reply && reply.error ? reply.error.name + ": " + reply.error.message : "?" })
            if (onOk) onOk(null, reply)
        })
    }

    function logRemote(line) {
        // One call per 5 s: keeps the summary in the daemon's file.
        call("Log", [line], null)
    }

    // ── snapshot, parse, fill ───────────────────────────────────────────────
    function takeSnapshot(reason) {
        call("Snapshot", [], function (reply) {
            if (!reply) return
            var payload = reply.value
            if (payload && payload.value !== undefined) payload = payload.value
            var text = String(payload)
            var t1 = Date.now()
            var data = JSON.parse(text)
            var t2 = Date.now()
            root.fillModel(data.sessions)
            var t3 = Date.now()
            var s = root.stats
            s.snapshotN += 1
            note({ ev: "snapshot", reason: reason, bytes: text.length,
                   rows: sessionsModel.count, sessions: data.sessions.length,
                   parseMs: t2 - t1, fillMs: t3 - t2, at: Date.now() })
            if (!root.benchDone) {
                root.benchDone = 1
                root.benchmark(text, data.sessions)
            }
            if (root.autoChecks && !root.selfTestDone) {
                root.selfTestDone = 1
                root.selfTest()
            }
        })
    }

    function fillModel(rows) {
        sessionsModel.clear()
        var index = {}
        var revs = {}
        for (var i = 0; i < rows.length; ++i) {
            var s = rows[i]
            index[s.id] = i
            revs[s.id] = s.rev
            sessionsModel.append({
                sid: s.id, machine: s.machine, workspace: s.workspace,
                label: s.label, harness: s.harness, state: s.state,
                stepsText: (s.steps || []).join("  ·  "), rev: s.rev
            })
        }
        root.rowIndex = index
        root.lastRev = revs
    }

    function benchmark(text, rows) {
        var t0 = Date.now()
        var n = 0
        while (Date.now() - t0 < 50) {
            JSON.parse(text)
            n += 1
        }
        var parseAvg = (Date.now() - t0) / n

        var scratch = Qt.createQmlObject("import QtQuick; ListModel {}", root, "benchModel")
        var t1 = Date.now()
        var reps = 10
        for (var k = 0; k < reps; ++k) {
            scratch.clear()
            for (var i = 0; i < rows.length; ++i) {
                var s = rows[i]
                scratch.append({ sid: s.id, machine: s.machine, workspace: s.workspace,
                                 label: s.label, harness: s.harness, state: s.state,
                                 stepsText: (s.steps || []).join("  ·  "), rev: s.rev })
            }
        }
        var fillAvg = (Date.now() - t1) / reps
        scratch.destroy()
        note({ ev: "bench", parseIters: n, parseAvgMs: Number(parseAvg.toFixed(3)),
               fillRows: rows.length, fillAvgMs: Number(fillAvg.toFixed(3)) })
    }

    // ── live updates ────────────────────────────────────────────────────────
    function applyJson(id, text) {
        var t0 = Date.now()
        var p
        try {
            p = JSON.parse(text)
        } catch (e) {
            note({ ev: "parse_fail", id: id, error: String(e) })
            return
        }
        var s = root.stats
        s.recv += 1
        // sequence continuity (global) and rev continuity (per session)
        if (s.firstSeq < 0) s.firstSeq = p.seq
        if (p.seq <= s.lastSeq) s.outOfOrder += 1
        else {
            if (p.seq !== s.lastSeq + 1 && s.lastSeq >= 0) s.seqGaps += p.seq - s.lastSeq - 1
            s.lastSeq = p.seq
        }
        var expected = root.lastRev[p.id] === undefined ? p.rev : root.lastRev[p.id] + 1
        if (p.rev !== expected) {
            s.revGaps += 1
            note({ ev: "rev_gap", id: p.id, got: p.rev, expected: expected })
        }
        root.lastRev[p.id] = p.rev

        if (root.applyMode === "json")
            root.applyRow(p.id, p.state, p.steps, p.rev)
        var lat = Date.now() - p.ts
        s.latSum += lat
        if (lat > s.latMax) s.latMax = lat
        if (lat > s.winLatMax) s.winLatMax = lat
        s.latBuckets[lat < 5 ? 0 : lat < 10 ? 1 : lat < 20 ? 2 : lat < 50 ? 3 : 4] += 1
        if (lat > 20)
            root.note({ ev: "slow", seq: p.seq, id: p.id, lat: Number(lat.toFixed(1)),
                        elapsed_s: Number(((Date.now() - root.startedAt) / 1000).toFixed(1)) })
        var dt = Date.now() - t0
        s.applyCount += 1
        s.applySum += dt
        if (dt > s.applyMax) s.applyMax = dt
    }

    function unwrap(v) {
        return (v !== null && typeof v === "object" && v.value !== undefined) ? v.value : v
    }

    function applyTyped(d) {
        var s = root.stats
        s.typedRecv += 1
        if (!root.typedSampleDone) {
            root.typedSampleDone = 1
            root.note({ ev: "typed_sample", keys: Object.keys(d).join(","),
                        tsType: typeof d.ts, ts: String(d.ts),
                        revType: typeof d.rev, state: String(d.state) })
        }
        var ts = root.unwrap(d.ts)
        if (ts !== undefined) {
            var lat = Date.now() - ts
            s.typedLatSum += lat
            if (lat > s.typedLatMax) s.typedLatMax = lat
            if (lat > s.winTypedLatMax) s.winTypedLatMax = lat
        }
        if (root.applyMode === "typed") {
            var steps = root.unwrap(d.steps) || []
            if (!root.typedStepsSample) {
                root.typedStepsSample = 1
                root.note({ ev: "typed_steps_sample", stepsType: typeof steps,
                            isArray: Array.isArray(steps), len: steps.length,
                            first: String(root.unwrap(steps[0])) })
            }
            var plainSteps = []
            for (var i = 0; i < steps.length; ++i)
                plainSteps.push(String(root.unwrap(steps[i])))
            root.applyRow(String(root.unwrap(d.id)), String(root.unwrap(d.state)),
                          plainSteps, Number(root.unwrap(d.rev)))
        }
    }

    function applyRow(id, state, steps, rev) {
        var idx = root.rowIndex[id]
        if (idx === undefined || idx < 0 || idx >= sessionsModel.count) {
            note({ ev: "unknown_row", id: id })
            return
        }
        sessionsModel.setProperty(idx, "state", state)
        sessionsModel.setProperty(idx, "rev", rev)
        sessionsModel.setProperty(idx, "stepsText", (steps || []).join("  ·  "))
    }

    function summary(tag) {
        var s = root.stats
        var d = {
            ev: "summary", tag: tag, elapsed_s: Number(((Date.now() - root.startedAt) / 1000).toFixed(1)), rows: sessionsModel.count,
            recv: s.recv, typedRecv: s.typedRecv,
            firstSeq: s.firstSeq, lastSeq: s.lastSeq,
            seqGaps: s.seqGaps, outOfOrder: s.outOfOrder, revGaps: s.revGaps,
            latAvg: s.recv ? Number((s.latSum / s.recv).toFixed(2)) : -1,
            latMax: s.latMax, latWinMax: s.winLatMax, buckets: s.latBuckets,
            typedLatAvg: s.typedRecv ? Number((s.typedLatSum / s.typedRecv).toFixed(2)) : -1,
            typedLatMax: s.typedLatMax, typedWinMax: s.winTypedLatMax,
            applyAvg: s.applyCount ? Number((s.applySum / s.applyCount).toFixed(3)) : -1,
            applyMax: s.applyMax,
            rttN: s.rttN, rttAvg: s.rttN ? Number((s.rttSum / s.rttN).toFixed(2)) : -1,
            rttMin: s.rttN ? s.rttMin : -1, rttMax: s.rttMax,
            snapshots: s.snapshotN, lost: s.lost, regained: s.regained,
            mode: root.applyMode, registered: root.registered
        }
        note(d)
        root.logRemote(JSON.stringify(d))
        s.winLatMax = 0
        s.winTypedLatMax = 0
    }

    // ── self tests: call shapes and the Decide allow-list ───────────────────
    function selfTest() {
        call("AddInt", [2, 3], function (reply) {
            note({ ev: "addint_plain", ok: !!reply,
                   value: reply ? reply.value : null })
            if (!reply) {
                call("AddInt", [new DBus.int32(2), new DBus.int32(3)], function (r2) {
                    note({ ev: "addint_typed", ok: !!r2, value: r2 ? r2.value : null })
                })
            }
        })
        call("EchoDict", [{ hello: "world", n: 7 }], function (reply) {
            note({ ev: "echodict_plain", ok: !!reply,
                   value: reply ? JSON.stringify(reply.value) : null })
        })
        call("Reply", ["s-000", "hello from pure QML"], function (reply) {
            note({ ev: "reply", ok: !!reply, value: reply ? reply.value : null })
        })
        call("Decide", ["spike3-auto", "allow"], function (reply) {
            note({ ev: "decide_allow", ok: !!reply, value: reply ? reply.value : null })
        })
        call("Decide", ["spike3-auto", "deny"], function (reply) {
            note({ ev: "decide_deny", ok: !!reply, value: reply ? reply.value : null })
        })
    }

    // ── name owner watching and recovery ────────────────────────────────────
    DBus.DBusServiceWatcher {
        id: nameWatcher
        busType: DBus.BusType.Session
        watchedService: root.service
        onRegisteredChanged: {
            if (registered) {
                root.stats.regained += 1
                note({ ev: "name_up", at: Date.now() })
                root.takeSnapshot("name-up")
            } else {
                root.stats.lost += 1
                note({ ev: "name_down", at: Date.now() })
            }
        }
    }

    SessionsWatcher {
        id: signals
        service: root.service
        path: root.objPath
        iface: root.iface
        enabled: root.registered
        onChanged: function (id, json) { root.applyJson(id, json) }
        onChangedTyped: function (payload) { root.applyTyped(payload) }
    }

    // Ten Snapshot round trips at start, 100 ms apart.
    Timer {
        id: rttTimer
        interval: 100
        repeat: true
        running: root.registered
        onTriggered: {
            if (root.rttLeft <= 0) {
                stop()
                return
            }
            root.rttLeft -= 1
            root.call("Snapshot", [], function (reply, err, ms) {
                if (reply) {
                    root.recordRtt(ms)
                    note({ ev: "rtt", ms: ms, n: root.rttLeft })
                }
            })
        }
    }

    Timer {
        interval: 5000
        repeat: true
        running: true
        onTriggered: root.summary("t+" + Math.round(Date.now() / 1000))
    }

    Component.onCompleted: {
        note({ ev: "client_start", registered: root.registered, mode: root.applyMode })
        if (root.registered)
            root.takeSnapshot("startup")
    }

    // ── the visible part ────────────────────────────────────────────────────
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 8
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Rectangle {
                width: 10; height: 10; radius: 5
                color: root.registered ? "#2ecc71" : "#e74c3c"
            }
            C.Label {
                text: root.registered ? "daemon up" : "daemon down"
                font.bold: true
            }
            C.Label {
                Layout.fillWidth: true
                text: sessionsModel.count + " sessions · " + root.stats.recv
                      + " updates · " + root.stats.seqGaps + " gaps · "
                      + root.stats.outOfOrder + " reordered · rev gaps "
                      + root.stats.revGaps
            }
            C.Label { text: root.applyMode }
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: ListModel { id: sessionsModel }
            section.property: "workspace"
            section.criteria: ViewSection.FullString
            section.delegate: Rectangle {
                width: list.width
                height: 22
                color: "#eceff1"
                C.Label {
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    text: section
                    font.bold: true
                }
            }
            delegate: Rectangle {
                required property string sid
                required property string machine
                required property string workspace
                required property string label
                required property string harness
                required property string state
                required property string stepsText
                required property int rev
                required property int index
                width: list.width
                height: 30
                color: index % 2 ? "#fafafa" : "#ffffff"
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 6
                    spacing: 8
                    C.Label { text: sid; font.family: "monospace"; Layout.preferredWidth: 60 }
                    C.Label { text: machine; Layout.preferredWidth: 40 }
                    C.Label { text: harness; Layout.preferredWidth: 90 }
                    C.Label {
                        text: state
                        Layout.preferredWidth: 70
                        color: state === "waiting" ? "#d35400"
                             : state === "error" ? "#c0392b"
                             : state === "done" ? "#27ae60" : "#2c3e50"
                        font.bold: state === "waiting" || state === "error"
                    }
                    C.Label {
                        Layout.fillWidth: true
                        text: stepsText
                        elide: Text.ElideRight
                        color: "#546e7a"
                    }
                    C.Label { text: "r" + rev; Layout.preferredWidth: 50 }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            C.TextField {
                id: replyField
                Layout.fillWidth: true
                placeholderText: "reply text"
            }
            C.Button {
                text: "Reply"
                onClicked: {
                    var first = sessionsModel.count > 0 ? sessionsModel.get(0).sid : "s-000"
                    root.call("Reply", [first, replyField.text], function (reply) {
                        root.note({ ev: "reply_button", ok: !!reply,
                                    value: reply ? reply.value : null })
                    })
                }
            }
            C.Button {
                text: "Decide allow"
                onClicked: root.call("Decide", ["button-allow", "allow"], function (reply) {
                    root.note({ ev: "decide_button_allow", ok: !!reply,
                                value: reply ? reply.value : null })
                })
            }
            C.Button {
                text: "Decide deny"
                onClicked: root.call("Decide", ["button-deny", "deny"], function (reply) {
                    root.note({ ev: "decide_button_deny", ok: !!reply,
                                value: reply ? reply.value : null })
                })
            }
        }

        C.Label {
            Layout.fillWidth: true
            text: "last rtt " + root.stats.rttMax + " ms · last signal "
                  + root.stats.latMax + " ms · apply avg "
                  + (root.stats.applyCount
                     ? (root.stats.applySum / root.stats.applyCount).toFixed(3) : "-")
                  + " ms"
            color: "#546e7a"
        }
    }
}
