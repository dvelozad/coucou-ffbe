// The Integrations page's own D-Bus client.
//
// The page is opened from the popup's header, which Daemon.qml does not route:
// the page therefore makes its own calls, the same way config/HooksBus.qml does,
// and does not touch Daemon.qml. It reads `org.coucou.Integrations1` (contract
// 2.0); `OpenUrl` and `Ping` are the only writes and only a click sends them.
//
// `state` is "absent" when the daemon answers UnknownInterface/UnknownMethod
// (a daemon that does not serve it yet): the page then hides the sections
// instead of showing an empty page that looks broken.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus
import "../code/integrations.js" as Integrations

Item {
    id: bus

    readonly property string service: "org.coucou.Daemon"
    readonly property string objectPath: "/org/coucou/Daemon"

    readonly property bool daemonUp: watcher.registered
    // unknown | ok | absent: whether the daemon serves Integrations1.
    property string ifaceState: "unknown"
    // The last IntegrationsSnapshot, or null before the first answer.
    property var snapshot: null
    property bool loading: false

    // Lifecycle facts only: an interface name, an error name, a count.
    signal failed(string where, string name, string message)

    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    function call(iface, member, args, ok, err) {
        const message = new DBus.dbusMessage({
            service: bus.service,
            path: bus.objectPath,
            interface: iface,
            member: member,
            arguments: args || []
        });
        DBus.SessionBus.asyncCall(message, function (reply) {
            if (reply.isError) {
                const name = reply.error ? String(reply.error.name) : "?";
                const text = reply.error && reply.error.message ? String(reply.error.message) : "";
                if (err) err(name, text);
                else bus.note({ ev: "call_error", member: member, error: name });
                return;
            }
            let value = reply.value;
            if (value !== undefined && value !== null && value.value !== undefined)
                value = value.value;
            if (ok) ok(value);
        }, function (reply) {
            const name = reply && reply.error ? String(reply.error.name) : "?";
            const text = reply && reply.error && reply.error.message ? String(reply.error.message) : "";
            if (err) err(name, text);
            else bus.note({ ev: "call_reject", member: member, error: name });
        });
    }

    // D-Bus `s` arguments arrive wrapped as objects with a `value` property.
    function plain(a) {
        if (a === undefined || a === null)
            return "";
        return (a.value !== undefined) ? String(a.value) : String(a);
    }

    /** The same test as Daemon.qml (logic.interfaceMissing): hide what is absent. */
    function isUnknownInterface(name, message) {
        return Integrations.interfaceMissing(name, message);
    }

    DBus.DBusServiceWatcher {
        id: watcher
        busType: DBus.BusType.Session
        watchedService: bus.service
        onRegisteredChanged: {
            if (watcher.registered) {
                // A new or restarted daemon may serve Integrations1 where the
                // last one did not, so "absent" is forgotten here.
                bus.ifaceState = "unknown";
                bus.load();
            } else {
                bus.ifaceState = "unknown";
                bus.snapshot = null;
                bus.loading = false;
            }
        }
    }

    Component.onCompleted: if (watcher.registered) bus.load()

    /** Snapshot: the last answer, and the sign that this page is looking. */
    function load() {
        // A daemon that answered "no such interface" is not asked again until
        // its name comes back (the watcher forgets "absent" then).
        if (!watcher.registered || bus.loading || bus.ifaceState === "absent")
            return;
        bus.loading = true;
        bus.call("org.coucou.Integrations1", "Snapshot", [], function (json) {
            bus.loading = false;
            bus.apply(json);
        }, function (name, message) {
            bus.loading = false;
            if (bus.isUnknownInterface(name, message)) {
                bus.ifaceState = "absent";
                bus.snapshot = null;
                bus.note({ ev: "interface", name: "integrations", available: false });
                return;
            }
            bus.note({ ev: "integrations_error", where: "snapshot", error: name });
            bus.failed("snapshot", name, message);
        });
    }

    function apply(json) {
        let data = null;
        try {
            data = JSON.parse(String(json));
        } catch (e) {
            data = null;
        }
        if (!data || typeof data !== "object" || Array.isArray(data)) {
            bus.note({ ev: "snapshot_shape" });
            return false;
        }
        bus.snapshot = data;
        bus.ifaceState = "ok";
        return true;
    }

    /** Opens one GitHub link. Caller-checked on the daemon; a click is the only caller. */
    function openUrl(url, ok, err) {
        bus.call("org.coucou.Integrations1", "OpenUrl", [String(url)], function (opened) {
            bus.note({ ev: "open_url", opened: opened === true });
            if (ok) ok(opened === true);
        }, function (name, message) {
            bus.note({ ev: "open_url_error", error: name });
            if (err) err(name, message);
        });
    }

    /** Pings one paired device. Caller-checked on the daemon. */
    function ping(device, ok, err) {
        bus.call("org.coucou.Integrations1", "Ping", [String(device)], function (sent) {
            bus.note({ ev: "ping", sent: sent === true });
            if (ok) ok(sent === true);
        }, function (name, message) {
            bus.note({ ev: "ping_error", error: name });
            if (err) err(name, message);
        });
    }

    DBus.SignalWatcher {
        id: signals
        service: bus.service
        path: bus.objectPath
        iface: "org.coucou.Integrations1"
        enabled: bus.daemonUp
        // Integrations1.Changed(json) carries the whole snapshot.
        property var dbusChanged: function (json) {
            bus.apply(bus.plain(json));
        }
    }
}
