// Probe 12: explicit type wrappers for arguments.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    id: root
    width: 100; height: 100; visible: true

    function call(member, args, label) {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: member, arguments: args
        })
        DBus.SessionBus.asyncCall(msg, function (r) {
            var v = r.value
            var shown = JSON.stringify(v && v.value !== undefined ? v.value : v)
            console.warn("P12 " + label + " ok " + String(shown).slice(0, 80))
        }, function (r) {
            console.warn("P12 " + label + " ERR " + (r.error ? r.error.name + ": " + r.error.message : "?"))
        })
    }

    Component.onCompleted: {
        call("EchoVariant", [new DBus.variant("boxed")], "variant-string")
        call("EchoDict", [new DBus.dict({ a: "b" })], "dict-wrapper")
        call("Reply", [new DBus.string("s-000"), new DBus.string("typed arg")], "string-wrapper")
        call("AddInt", [new DBus.int32(4), new DBus.int32(5)], "int32-wrapper")
    }
    Timer { interval: 3000; running: true; onTriggered: Qt.quit() }
}
