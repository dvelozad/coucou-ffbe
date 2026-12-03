// Probe 3: message construction keys and reply shapes.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    function tryCall(label, data, usePending) {
        var msg = new DBus.dbusMessage(data)
        console.warn("P3 " + label + " -> service=[" + msg.service + "] path=[" + msg.path
                     + "] iface=[" + msg.iface + "] member=[" + msg.member + "] args=" + msg.arguments.length)
        if (usePending) {
            var pr = DBus.SessionBus.asyncCall(msg)
            pr.finished.connect(function () {
                console.warn("P3 " + label + " pending finished isError=" + pr.isError
                             + " value=" + (typeof pr.value)
                             + " values=" + (pr.values ? pr.values.length : "null")
                             + " err=" + (pr.error && pr.error.isValid ? pr.error.name + ":" + pr.error.message : "-"))
                var v = pr.values && pr.values.length ? pr.values[0] : null
                if (v !== null)
                    console.warn("P3 " + label + " payload=" + String(v).slice(0, 50))
            })
        } else {
            DBus.SessionBus.asyncCall(msg, function (r) {
                console.warn("P3 " + label + " resolve r=" + (typeof r) + " " + (r ? r.length : "null"))
                Qt.quit()
            }, function (prr) {
                console.warn("P3 " + label + " reject isError=" + prr.isError
                             + " err=" + (prr.error ? prr.error.name + ":" + prr.error.message : "-"))
                Qt.quit()
            })
        }
    }

    Component.onCompleted: {
        tryCall("iface-key", {
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            iface: "org.coucou.Sessions1", member: "Snapshot"
        }, true)
        tryCall("interface-key", {
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: "Snapshot"
        }, false)
    }
    Timer { interval: 4000; running: true; onTriggered: { console.warn("P3 timeout"); Qt.quit() } }
}
