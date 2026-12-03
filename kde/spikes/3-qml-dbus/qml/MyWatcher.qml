// A SignalWatcher subclass that declares JS handler properties by D-Bus member name.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

DBus.SignalWatcher {
    property var dbusChanged: function () {
        var list = Array.prototype.slice.call(arguments)
        var out = []
        for (var i = 0; i < list.length; ++i) {
            var a = list[i]
            out.push(typeof a + ":" + String(a && a.value !== undefined ? a.value : a).slice(0, 90))
        }
        console.warn("ARGS n=" + list.length + " " + out.join(" | "))
    }
    property var dbusChangedTyped: function () {
        var list = Array.prototype.slice.call(arguments)
        var out = []
        for (var i = 0; i < list.length; ++i) {
            var a = list[i]
            if (a && a.steps !== undefined) out.push("dict id=" + a.id + " rev=" + a.rev)
            else out.push(typeof a + ":" + String(a && a.value !== undefined ? a.value : a).slice(0, 60))
        }
        console.warn("ARGST n=" + list.length + " " + out.join(" | "))
    }
}
