// The harness page's D-Bus client. A widget's config page cannot reach
// Daemon.qml (it is a separate component with its own connection), so this
// makes the calls itself, the same way Daemon.call() does. It reads and it
// previews; a write happens only when the page's "Write these changes" handler
// asks for it.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: bus

    readonly property string service: "org.coucou.Daemon"
    readonly property string objectPath: "/org/coucou/Daemon"

    // Whether the daemon is on the bus right now; the page says so in words.
    readonly property bool available: watcher.registered
    property var harnesses: []
    property bool loading: false

    // Lifecycle facts only (ids, states, counts, error names): never a path,
    // a diff or a diff's text. Mirrors Daemon.note so the probes read one shape.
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

    DBus.DBusServiceWatcher {
        id: watcher
        busType: DBus.BusType.Session
        watchedService: bus.service
        onRegisteredChanged: {
            if (watcher.registered) {
                bus.reload();
                bus.note({ ev: "name_up" });
            } else {
                bus.harnesses = [];
                bus.loading = false;
                bus.note({ ev: "name_down" });
            }
        }
    }

    Component.onCompleted: if (watcher.registered) bus.reload()

    /** The registry and each entry's state: Harnesses1.List. */
    function reload() {
        if (!watcher.registered) {
            bus.harnesses = [];
            bus.loading = false;
            return;
        }
        // Both the watcher and Component.onCompleted ask for the first read;
        // one List is enough, and a reply in flight is the freshest there is.
        if (bus.loading)
            return;
        bus.loading = true;
        bus.call("org.coucou.Harnesses1", "List", [], function (json) {
            bus.loading = false;
            const list = parseArray(json);
            if (list === null) {
                bus.note({ ev: "list_shape" });
                bus.harnesses = [];
                bus.failed("list", "Invalid", "Coucou sent a harness list this page cannot read.");
                return;
            }
            bus.harnesses = list.filter(function (row) {
                return row && typeof row === "object" && typeof row.id === "string" && row.id !== "";
            });
            bus.note({ ev: "list", count: bus.harnesses.length });
        }, function (name, message) {
            bus.loading = false;
            bus.note({ ev: "list_error", error: name });
            bus.failed("list", name, message);
        });
    }

    /** The plan installing (or removing) one harness's hooks; writes nothing. */
    function preview(harness, install, ok, err) {
        const member = install ? "PreviewInstall" : "PreviewRemove";
        const id = String(harness === undefined || harness === null ? "" : harness);
        if (id === "") {
            if (err) err("Invalid", "No harness was named.");
            return;
        }
        bus.call("org.coucou.Harnesses1", member, [id], function (json) {
            const plan = parseObject(json);
            if (plan === null) {
                bus.note({ ev: "preview_shape", harness: id, install: install === true });
                if (err) err("Invalid", "Coucou sent a plan this page cannot read.");
                return;
            }
            bus.note({ ev: "preview", harness: id, install: install === true,
                       files: Array.isArray(plan.files) ? plan.files.length : 0 });
            if (ok) ok(plan);
        }, function (name, message) {
            bus.note({ ev: "preview_error", harness: id, install: install === true, error: name });
            if (err) err(name, message);
        });
    }

    /** Writes exactly the plan whose fingerprint the user read. */
    function apply(harness, install, fingerprint, ok, err) {
        const member = install ? "ApplyInstall" : "ApplyRemove";
        const id = String(harness === undefined || harness === null ? "" : harness);
        const print = String(fingerprint === undefined || fingerprint === null ? "" : fingerprint);
        if (id === "") {
            if (err) err("Invalid", "No harness was named.");
            return;
        }
        bus.call("org.coucou.Harnesses1", member, [id, print], function (json) {
            bus.note({ ev: "apply", harness: id, install: install === true });
            if (ok) ok(json);
        }, function (name, message) {
            bus.note({ ev: "apply_error", harness: id, install: install === true, error: name });
            if (err) err(name, message);
        });
    }

    function parseArray(json) {
        let value = null;
        try {
            value = JSON.parse(String(json));
        } catch (e) {
            return null;
        }
        return Array.isArray(value) ? value : null;
    }

    function parseObject(json) {
        let value = null;
        try {
            value = JSON.parse(String(json));
        } catch (e) {
            return null;
        }
        if (!value || typeof value !== "object" || Array.isArray(value))
            return null;
        return value;
    }
}
