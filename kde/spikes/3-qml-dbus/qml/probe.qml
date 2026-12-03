// Probe: learn the module's real API before writing the widget.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    id: win
    width: 200; height: 100
    visible: true

    function probe() {
        console.log("PROBE import ok")
        console.log("PROBE SessionBus=" + (typeof DBus.SessionBus) + " DBusMessage=" + (typeof DBus.DBusMessage)
                    + " SignalWatcher=" + (typeof DBus.SignalWatcher) + " string=" + (typeof DBus.string))
        // 1. structured value construction
        var msg
        try {
            msg = new DBus.DBusMessage({
                service: "org.coucou.Spike3",
                path: "/org/coucou/Sessions",
                iface: "org.coucou.Sessions1",
                member: "Snapshot",
                signature: "",
                arguments: []
            })
            console.log("PROBE msg-ctor=ok service=" + msg.service + " member=" + msg.member)
        } catch (e) {
            console.log("PROBE msg-ctor=FAIL " + e)
            return
        }
        // 2. asyncCall with resolve/reject callbacks
        try {
            DBus.SessionBus.asyncCall(msg, function (reply) {
                console.log("PROBE asyncCall-resolve type=" + (typeof reply) + " len=" + (reply ? reply.length : "null"))
                console.log("PROBE asyncCall-value[0]=" + JSON.stringify(reply && reply[0]).slice(0, 80))
            }, function (err) {
                console.log("PROBE asyncCall-reject " + JSON.stringify(err))
            })
        } catch (e) {
            console.log("PROBE asyncCall=FAIL " + e)
        }
        // 3. signal watcher
        try {
            var w = Qt.createQmlObject(
                'import QtQuick; import org.kde.plasma.workspace.dbus as DBus; DBus.SignalWatcher { service: "org.coucou.Spike3"; path: "/org/coucou/Sessions"; iface: "org.coucou.Sessions1" }',
                win, "probeWatcher")
            w.onReceivedSignal.connect(function (message) {
                console.log("PROBE signal type=" + (typeof message))
                try {
                    console.log("PROBE message.member=[" + message.member + "] iface=[" + message.iface + "]")
                    console.log("PROBE args=" + JSON.stringify(message.arguments).slice(0, 120))
                } catch (e) {
                    console.log("PROBE message-read=FAIL " + e)
                }
            })
            console.log("PROBE watcher=ok")
        } catch (e) {
            console.log("PROBE watcher=FAIL " + e)
        }
    }

    Component.onCompleted: probe()
    Timer { interval: 3000; running: true; onTriggered: Qt.quit() }
}
