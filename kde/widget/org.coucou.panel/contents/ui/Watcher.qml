// One shared watcher for every signal the widget needs.
//
// `org.kde.plasma.workspace.dbus` does not expose QML signal handlers: it
// dispatches a D-Bus signal <Member> to a JavaScript function kept in a
// property named `dbus<Member>` on the watcher. Properties cannot be added to
// an instance, so the properties are declared here once and re-emitted as
// ordinary QML signals. Re-test this file on a Plasma upgrade.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

DBus.SignalWatcher {
    id: watcher

    signal changed(string id, string json)
    signal removed(string id)
    signal topologyChanged(var revision)
    signal requested(string json)
    signal resolved(string request, string outcome, string by)
    signal reaction(string mood)
    signal settingsChanged(string json)

    // D-Bus `s` arguments arrive wrapped as objects with a `value` property.
    function plain(a) {
        if (a === undefined || a === null)
            return ""
        return (a.value !== undefined) ? String(a.value) : String(a)
    }

    property var dbusChanged: function (id, json) {
        watcher.changed(watcher.plain(id), watcher.plain(json))
    }
    property var dbusRemoved: function (id) {
        watcher.removed(watcher.plain(id))
    }
    property var dbusTopologyChanged: function (revision) {
        watcher.topologyChanged(watcher.plain(revision))
    }
    property var dbusRequested: function (json) {
        watcher.requested(watcher.plain(json))
    }
    property var dbusResolved: function (request, outcome, by) {
        watcher.resolved(watcher.plain(request), watcher.plain(outcome), watcher.plain(by))
    }
    property var dbusReaction: function (mood) {
        watcher.reaction(watcher.plain(mood))
    }
    property var dbusSettingsChanged: function (json) {
        watcher.settingsChanged(watcher.plain(json))
    }
}
