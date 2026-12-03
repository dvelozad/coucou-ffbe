// Probe 7: is the handler a plain JS function in the file's scope?
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true
    id: win

    function dbusChanged(m) { console.warn("P7 root dbusChanged fired") }
    function dbusChangedTyped(m) { console.warn("P7 root dbusChangedTyped fired") }

    DBus.SignalWatcher {
        id: watcher
        service: "org.coucou.Spike3"
        path: "/org/coucou/Sessions"
        iface: "org.coucou.Sessions1"
    }

    Timer { interval: 2500; running: true; onTriggered: { console.warn("P7 done"); Qt.quit() } }
}
