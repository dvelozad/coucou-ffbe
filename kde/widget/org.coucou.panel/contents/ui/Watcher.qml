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
    signal filesOffered(string json)
    signal revealAsked(string edge)
    signal settingsChanged(string json)
    // Contract 1.1. Storage1.Changed carries no arguments, so it reuses the
    // `changed` signal with empty strings; Chat1 and Voice1 bring their own.
    signal chatDelta(string turn, string text)
    signal chatDone(string turn, string json)
    signal chatFailed(string turn, string error)
    signal jobProgress(string job, string json)
    signal jobDone(string job, string json)
    signal stateChanged(string json)

    // D-Bus `s` arguments arrive wrapped as objects with a `value` property.
    function plain(a) {
        if (a === undefined || a === null)
            return ""
        return (a.value !== undefined) ? String(a.value) : String(a)
    }

    // Sessions1.Changed(id, json) and Usage1.Changed(json) are one member name;
    // Storage1.Changed() has neither argument.
    property var dbusChanged: function (a, b) {
        if (b === undefined)
            watcher.changed("", watcher.plain(a))
        else
            watcher.changed(watcher.plain(a), watcher.plain(b))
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
    property var dbusFilesOffered: function (json) {
        watcher.filesOffered(watcher.plain(json))
    }
    // Contract 1.11: the pointer reached a screen edge given to Coucou.
    property var dbusRevealAsked: function (edge) {
        watcher.revealAsked(watcher.plain(edge))
    }
    property var dbusReaction: function (mood) {
        watcher.reaction(watcher.plain(mood))
    }
    property var dbusSettingsChanged: function (json) {
        watcher.settingsChanged(watcher.plain(json))
    }
    property var dbusDelta: function (turn, text) {
        watcher.chatDelta(watcher.plain(turn), watcher.plain(text))
    }
    property var dbusDone: function (turn, json) {
        watcher.chatDone(watcher.plain(turn), watcher.plain(json))
    }
    property var dbusFailed: function (turn, error) {
        watcher.chatFailed(watcher.plain(turn), watcher.plain(error))
    }
    property var dbusJobProgress: function (job, json) {
        watcher.jobProgress(watcher.plain(job), watcher.plain(json))
    }
    property var dbusJobDone: function (job, json) {
        watcher.jobDone(watcher.plain(job), watcher.plain(json))
    }
    property var dbusStateChanged: function (json) {
        watcher.stateChanged(watcher.plain(json))
    }
}
