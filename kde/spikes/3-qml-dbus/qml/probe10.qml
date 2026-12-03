// Probe 10: what exactly does the resolve callback receive?
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Window {
    width: 200; height: 100; visible: true

    function call(member, args, onOk) {
        var msg = new DBus.dbusMessage({
            service: "org.coucou.Spike3", path: "/org/coucou/Sessions",
            interface: "org.coucou.Sessions1", member: member, arguments: args || []
        })
        DBus.SessionBus.asyncCall(msg, onOk, function (pr) {
            console.warn("P10 " + member + " ERR")
        })
    }

    function describe(label, r) {
        var keys = ""
        try { keys = Object.keys(r).join(",") } catch (e) { keys = "fail" }
        console.warn("P10 " + label + " typeof=" + (typeof r) + " keys=[" + keys + "]"
                     + " isArray=" + Array.isArray(r)
                     + " value=" + (typeof r.value) + ":" + String(r.value && r.value.value !== undefined ? r.value.value : r.value).slice(0, 60)
                     + " values=" + (r.values ? r.values.length : "null")
                     + " isFinished=" + r.isFinished + " isError=" + r.isError
                     + " toString=" + String(r).slice(0, 40))
    }

    Component.onCompleted: {
        call("Snapshot", [], function (r) {
            describe("Snapshot", r)
            var s = r.value
            if (s && s.value !== undefined) s = s.value
            console.warn("P10 snapshot first 40=" + String(s).slice(0, 40))
            Qt.quit()
        })
    }
    Timer { interval: 4000; running: true; onTriggered: { console.warn("P10 timeout"); Qt.quit() } }
}
