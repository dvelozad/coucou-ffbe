// Probe 2: smallest possible call, to find the API by experiment.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    Component.onCompleted: {
        console.warn("PROBE2 start")
        console.warn("PROBE2 SessionBus=" + (typeof DBus.SessionBus)
                     + " dbusMessage=" + (typeof DBus.dbusMessage)
                     + " DBusMessage=" + (typeof DBus.DBusMessage))
        var msg
        try {
            msg = new DBus.dbusMessage({
                service: "org.coucou.Spike3",
                path: "/org/coucou/Sessions",
                iface: "org.coucou.Sessions1",
                member: "Snapshot"
            })
            console.warn("PROBE2 msg ok service=" + msg.service + " iface=" + msg.iface
                         + " member=" + msg.member + " args=" + msg.arguments.length)
        } catch (e) {
            console.warn("PROBE2 msg FAIL " + e)
            Qt.quit()
            return
        }
        try {
            var reply = DBus.SessionBus.asyncCall(msg, function (r) {
                console.warn("PROBE2 resolve type=" + (typeof r) + " len=" + (r && r.length)
                             + " s0=" + String(r && r[0]).slice(0, 60))
                Qt.quit()
            }, function (e) {
                console.warn("PROBE2 reject " + e)
                Qt.quit()
            })
            console.warn("PROBE2 asyncCall returned " + reply)
        } catch (e) {
            console.warn("PROBE2 call FAIL " + e)
            Qt.quit()
        }
    }
    Timer { interval: 4000; running: true; onTriggered: { console.warn("PROBE2 timeout"); Qt.quit() } }
}
