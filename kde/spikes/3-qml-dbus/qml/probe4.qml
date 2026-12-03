// Probe 4: typed reply, arguments, signals, name watching.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    function call(member, args, onOk, onErr) {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: member,
            arguments: args || []
        })
        DBus.SessionBus.asyncCall(msg, onOk, function (pr) {
            console.warn("P4 " + member + " reject " + (pr.error ? pr.error.name + ":" + pr.error.message : "?"))
            if (onErr) onErr(pr)
        })
    }

    Component.onCompleted: {
        // typed reply
        call("SnapshotTyped", [], function (r) {
            var v = r[0]
            console.warn("P4 typed typeof=" + (typeof v) + " isArray=" + Array.isArray(v)
                         + " len=" + (v ? v.length : "null"))
            if (v && v.length) {
                var row = v[0]
                console.warn("P4 typed row0 typeof=" + (typeof row) + " keys=" + Object.keys(row).join(","))
                console.warn("P4 typed row0 id=" + row.id + " rev=" + row.rev + " steps=" + row.steps
                             + " stepsType=" + (typeof row.steps) + " json=" + JSON.stringify(row).slice(0, 120))
            }
            Qt.quit()
        })
        // two string arguments
        call("Reply", ["s-000", "hello from QML"], function (r) {
            console.warn("P4 Reply ok value=" + r[0] + " typeof=" + (typeof r[0]))
        })
    }

    // signal watcher, declarative form: onReceivedSignal as handler
    DBus.SignalWatcher {
        id: watcher
        service: "org.coucou.Spike3"
        path: "/org/coucou/Sessions"
        iface: "org.coucou.Sessions1"
        onReceivedSignal: function (message) {
            console.warn("P4 signal handler fired typeof=" + (typeof message))
            try { console.warn("P4 msg.member=" + message.member + " iface=" + message.iface) }
            catch (e) { console.warn("P4 msg.member FAIL " + e) }
            try { console.warn("P4 msg.arguments=" + JSON.stringify(message.arguments)) }
            catch (e) { console.warn("P4 msg.arguments FAIL " + e) }
            try { console.warn("P4 keys=" + Object.keys(message).join(",")) }
            catch (e) { console.warn("P4 keys FAIL " + e) }
        }
    }

    DBus.DBusServiceWatcher {
        id: nameWatch
        busType: DBus.BusType.Session
        watchedService: "org.coucou.Spike3"
        onRegisteredChanged: console.warn("P4 name registered=" + registered)
    }

    Timer { interval: 4000; running: true; onTriggered: { console.warn("P4 timeout"); Qt.quit() } }
}
