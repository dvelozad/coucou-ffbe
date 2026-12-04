// The allow-rules page's D-Bus client. Like the harness page, it cannot reach
// the widget's Daemon.qml, so it makes its own calls: Approvals1.Rules to read
// and RemoveRule to forget one (caller-checked by the daemon). It writes
// nothing itself; Apply-style changes happen only after the page's second click.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: bus

    readonly property string service: "org.coucou.Daemon"
    readonly property string objectPath: "/org/coucou/Daemon"

    readonly property bool available: watcher.registered
    property var rules: []
    property bool loading: false

    // Lifecycle facts only (counts, opaque rule ids, error names): never a
    // command, a folder or a rule's text.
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
                bus.rules = [];
                bus.loading = false;
                bus.note({ ev: "name_down" });
            }
        }
    }

    Component.onCompleted: if (watcher.registered) bus.reload()

    /** The rules as Approvals1.Rules returns them: a JSON array of Rule. */
    function reload() {
        if (!watcher.registered) {
            bus.rules = [];
            bus.loading = false;
            return;
        }
        if (bus.loading)
            return;
        bus.loading = true;
        bus.call("org.coucou.Approvals1", "Rules", [], function (json) {
            bus.loading = false;
            let list = null;
            try {
                list = JSON.parse(String(json));
            } catch (e) {
                list = null;
            }
            if (!Array.isArray(list)) {
                bus.note({ ev: "rules_shape" });
                bus.rules = [];
                bus.failed("rules", "Invalid", "Coucou sent a rule list this page cannot read.");
                return;
            }
            bus.rules = list.filter(function (row) {
                return row && typeof row === "object" && typeof row.id === "string" && row.id !== "";
            });
            bus.note({ ev: "rules", count: bus.rules.length });
        }, function (name, message) {
            bus.loading = false;
            bus.note({ ev: "rules_error", error: name });
            bus.failed("rules", name, message);
        });
    }

    /** RemoveRule: true when the rule is gone, false when the daemon refused. */
    function remove(id, ok, err) {
        const rule = String(id === undefined || id === null ? "" : id);
        if (rule === "") {
            if (err) err("Invalid", "No rule was named.");
            return;
        }
        bus.call("org.coucou.Approvals1", "RemoveRule", [rule], function (removed) {
            const gone = removed === true;
            bus.note({ ev: "remove_rule", rule: rule, removed: gone });
            if (ok) ok(gone);
            if (gone) bus.reload();
        }, function (name, message) {
            bus.note({ ev: "remove_rule_error", rule: rule, error: name });
            if (err) err(name, message);
        });
    }
}
