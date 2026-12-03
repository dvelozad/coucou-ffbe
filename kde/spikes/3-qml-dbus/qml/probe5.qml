// Probe 5: how can QML receive the watcher's signal?
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    Component.onCompleted: {
        var w = Qt.createQmlObject(
            'import org.kde.plasma.workspace.dbus as DBus; DBus.SignalWatcher { service: "org.coucou.Spike3"; path: "/org/coucou/Sessions"; iface: "org.coucou.Sessions1" }',
            this, "p5watcher")
        console.warn("P5 typeof onReceivedSignal=" + (typeof w.onReceivedSignal))
        console.warn("P5 typeof onOnReceivedSignal=" + (typeof w.onOnReceivedSignal))
        try {
            w.onReceivedSignal.connect(function (m) {
                console.warn("P5 CONNECT fired typeof=" + (typeof m))
            })
            console.warn("P5 connect ok")
        } catch (e) { console.warn("P5 connect FAIL " + e) }
        try {
            Qt.createQmlObject(
                'import QtQuick; Connections { target: p5target; ignoreUnknownSignals: true; function onReceivedSignal(m) { console.warn("P5 CONN fired") } function onOnReceivedSignal(m) { console.warn("P5 CONN2 fired") } }',
                this, "p5conn")
        } catch (e) { console.warn("P5 Connections FAIL " + e) }
    }
    property QtObject p5target: null

    Timer { interval: 3000; running: true; onTriggered: { console.warn("P5 done"); Qt.quit() } }
}
