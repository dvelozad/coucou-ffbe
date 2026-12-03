// One Decide call, for the executable allow-list test.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 100; height: 100; visible: true
    Component.onCompleted: {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: "Decide",
            arguments: ["symlink-qml", "allow"]
        })
        DBus.SessionBus.asyncCall(msg, function (reply) {
            console.warn("SEC qml result=" + (reply.value && reply.value.value !== undefined
                                                ? reply.value.value : reply.value))
            Qt.quit()
        }, function (reply) {
            console.warn("SEC qml error " + (reply.error ? reply.error.name : "?"))
            Qt.quit()
        })
    }
    Timer { interval: 3000; running: true; onTriggered: Qt.quit() }
}
