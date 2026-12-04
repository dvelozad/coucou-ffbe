// The screen saver's lock state, so the companion can stop moving while the
// screen is locked (nothing should animate behind a lock screen). The standard
// org.freedesktop.ScreenSaver service answers GetActive and emits
// ActiveChanged; when it is absent the screen is treated as unlocked.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

DBus.SignalWatcher {
    id: lock

    service: "org.freedesktop.ScreenSaver"
    path: "/ScreenSaver"
    iface: "org.freedesktop.ScreenSaver"
    enabled: true

    property bool active: false
    // Whether the service answered at least once; the companion only trusts
    // `active` when it did.
    property bool known: false

    function unwrap(value) {
        if (value === undefined || value === null)
            return false;
        if (typeof value === "boolean")
            return value;
        if (value.value !== undefined)
            return value.value === true;
        return false;
    }

    function refresh() {
        const message = new DBus.dbusMessage({
            service: "org.freedesktop.ScreenSaver",
            path: "/ScreenSaver",
            interface: "org.freedesktop.ScreenSaver",
            member: "GetActive",
            arguments: []
        });
        DBus.SessionBus.asyncCall(message, function (reply) {
            if (reply.isError) {
                lock.known = false;
                return;
            }
            let value = reply.value;
            if (value !== undefined && value !== null && value.value !== undefined)
                value = value.value;
            lock.active = lock.unwrap(value);
            lock.known = true;
            console.warn("COUCOU " + JSON.stringify({ ev: "screen_active",
                                                       active: lock.active, known: true }));
        }, function (reply) {
            lock.known = false;
        });
    }

    property var dbusActiveChanged: function (value) {
        lock.active = lock.unwrap(value);
        lock.known = true;
        console.warn("COUCOU " + JSON.stringify({ ev: "screen_changed",
                                                   active: lock.active }));
    }

    Component.onCompleted: lock.refresh()
}
