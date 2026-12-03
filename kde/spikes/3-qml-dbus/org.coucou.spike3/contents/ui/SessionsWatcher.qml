// The `org.kde.plasma.workspace.dbus` SignalWatcher does not expose QML signal
// handlers. It dispatches each D-Bus signal <Member> to a JS function stored in
// a property named `dbus<Member>` on the watcher object. Properties cannot be
// added to an instance, so this one-file subclass declares them and re-emits
// ordinary QML signals that the rest of the widget can use.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

DBus.SignalWatcher {
    signal changed(string id, string json)
    signal changedTyped(var payload)

    // D-Bus `s` arguments arrive wrapped as objects with a `value` property.
    function plain(a) {
        if (a === undefined || a === null)
            return ""
        return (a.value !== undefined) ? String(a.value) : String(a)
    }

    property var dbusChanged: function (id, json) {
        changed(plain(id), plain(json))
    }
    property var dbusChangedTyped: function (payload) {
        changedTyped(payload)
    }
}
