// Probe 9: typed payload, method with two string args, name owner watching.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    function call(member, args, onOk) {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: member, arguments: args || []
        })
        DBus.SessionBus.asyncCall(msg, onOk, function (pr) {
            console.warn("P9 " + member + " ERR " + (pr.error ? pr.error.name + ":" + pr.error.message : "?"))
        })
    }

    DBus.DBusServiceWatcher {
        id: nameWatch
        busType: DBus.BusType.Session
        watchedService: "org.coucou.Spike3"
        onRegisteredChanged: console.warn("P9 registered=" + registered)
    }

    Component.onCompleted: {
        console.warn("P9 initial registered=" + nameWatch.registered)
        call("SnapshotTyped", [], function (r) {
            var rows = r[0]
            var row = rows[0]
            console.warn("P9 typed rows=" + rows.length + " id=" + row.id + " rev=" + row.rev
                         + " steps=" + row.steps.length + " state=" + row.state
                         + " revType=" + (typeof row.rev) + " stepsIsArray=" + Array.isArray(row.steps))
        })
        call("Reply", ["s-000", "probe9 text"], function (r) {
            console.warn("P9 Reply result=" + r[0] + " type=" + (typeof r[0]) + " len=" + r.length)
            Qt.quit()
        })
    }
    Timer { interval: 4000; running: true; onTriggered: { console.warn("P9 timeout"); Qt.quit() } }
}
