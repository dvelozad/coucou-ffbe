// Probe 6: find the handler name the SignalWatcher looks up.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true
    id: win

    DBus.SignalWatcher {
        id: watcher
        service: "org.coucou.Spike3"
        path: "/org/coucou/Sessions"
        iface: "org.coucou.Sessions1"
    }

    Component.onCompleted: {
        watcher.onDbusChanged = function (m) { console.warn("P6 onDbusChanged fired " + (typeof m)) }
        watcher.onDbusChangedTyped = function (m) { console.warn("P6 onDbusChangedTyped fired") }
        watcher.onReceivedSignal = function (m) { console.warn("P6 onReceivedSignal fired") }
        watcher.onChanged = function (m) { console.warn("P6 onChanged fired") }
        console.warn("P6 assigned handlers, keys=" + Object.keys(watcher).join(","))
    }
    Timer { interval: 3000; running: true; onTriggered: { console.warn("P6 done"); Qt.quit() } }
}
