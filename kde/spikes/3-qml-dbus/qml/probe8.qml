// Probe 8: does a property named dbusChanged on the watcher receive the signal?
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true
    id: win

    property var watcher: MyWatcher {
        service: "org.coucou.Spike3"
        path: "/org/coucou/Sessions"
        iface: "org.coucou.Sessions1"
    }

    Connections {
        target: win.watcher
        ignoreUnknownSignals: true
        function onReceivedSignal(m) { console.warn("P8 Connections onReceivedSignal fired") }
        function onDbusChanged(m) { console.warn("P8 Connections onDbusChanged fired") }
    }

    Timer { interval: 2500; running: true; onTriggered: { console.warn("P8 done"); Qt.quit() } }
}
