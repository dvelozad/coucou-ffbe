// Probe 11: JSON string vs typed snapshot, and typed arguments.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    id: root
    width: 100; height: 100; visible: true

    function call(member, args, ok, err) {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: member, arguments: args || []
        })
        DBus.SessionBus.asyncCall(msg, ok, err || function (r) {
            console.warn("P11 " + member + " REJECT " + (r.error ? r.error.name + ": " + r.error.message : "?"))
        })
    }

    function val(x) { return (x && x.value !== undefined) ? x.value : x }

    function time(fn, ms) {
        var t0 = Date.now(); var n = 0
        while (Date.now() - t0 < ms) { fn(); n += 1 }
        return (Date.now() - t0) / n
    }

    Component.onCompleted: {
        call("Snapshot", [], function (r) {
            var text = String(val(r.value))
            var rows = JSON.parse(text).sessions
            var parseAvg = time(function () { JSON.parse(text) }, 80)
            var scratch = Qt.createQmlObject("import QtQuick; ListModel {}", root, "p11m")
            var fillAvg = time(function () {
                scratch.clear()
                for (var i = 0; i < rows.length; ++i) {
                    var s = rows[i]
                    scratch.append({ sid: s.id, workspace: s.workspace, state: s.state, rev: s.rev })
                }
            }, 80)
            scratch.destroy()
            console.warn("P11 json rows=" + rows.length + " jsonBytes=" + text.length
                         + " parseMs=" + parseAvg.toFixed(3) + " fillMs=" + fillAvg.toFixed(3))

            call("SnapshotTyped", [], function (tr) {
                var trows = val(tr.value)
                var row0 = trows[0]
                var iterateAvg = time(function () {
                    for (var i = 0; i < trows.length; ++i) {
                        var s = trows[i]
                        var x = val(s.id) + val(s.state) + val(s.rev)
                    }
                }, 80)
                var scratch2 = Qt.createQmlObject("import QtQuick; ListModel {}", root, "p11m2")
                var tfillAvg = time(function () {
                    scratch2.clear()
                    for (var i = 0; i < trows.length; ++i) {
                        var s = trows[i]
                        scratch2.append({ sid: String(val(s.id)), workspace: String(val(s.workspace)),
                                          state: String(val(s.state)), rev: Number(val(s.rev)) })
                    }
                }, 80)
                scratch2.destroy()
                console.warn("P11 typed rows=" + trows.length
                             + " row0keys=" + Object.keys(row0).join(",")
                             + " idType=" + (typeof row0.id) + " idVal=" + String(val(row0.id))
                             + " revType=" + (typeof row0.rev) + " revVal=" + String(val(row0.rev))
                             + " stepsIsArray=" + Array.isArray(val(row0.steps))
                             + " iterateMs=" + iterateAvg.toFixed(3)
                             + " fillMs=" + tfillAvg.toFixed(3))

                // typed arguments
                call("EchoDict", [{ hello: "world", n: 7 }], function (dr) {
                    console.warn("P11 echodict plain ok value=" + JSON.stringify(val(dr.value)))
                })
                call("EchoVariant", ["plain-string"], function (vr) {
                    console.warn("P11 echovariant plain ok value=" + JSON.stringify(val(vr.value)))
                })
                call("AddInt", [40, 2], function (ar) {
                    console.warn("P11 addint plain value=" + JSON.stringify(val(ar.value)))
                    Qt.quit()
                })
            })
        })
    }
    Timer { interval: 6000; running: true; onTriggered: { console.warn("P11 timeout"); Qt.quit() } }
}
