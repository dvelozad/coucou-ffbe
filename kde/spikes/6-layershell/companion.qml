// Spike 6: a small layer-shell surface that is only as large as the character,
// placed by anchors and margins, above normal windows, never taking the keyboard.
import QtQuick
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell

Window {
    id: win
    width: 96; height: 96
    visible: true
    color: "transparent"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "coucou-companion"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
    LayerShell.Window.activateOnShow: false

    property int step: 0
    Component.onCompleted: {
        console.log("spike6: shown", width, height, "platform", Qt.platform.pluginName);
        try { LayerShell.Window.margins = Qt.margins ? Qt.margins(0, 0, 400, 300) : { left: 0, top: 0, right: 400, bottom: 300 }; }
        catch (e) { console.log("spike6: margins assign failed:", e); }
        console.log("spike6: margins now", JSON.stringify(LayerShell.Window.margins), String(LayerShell.Window.margins));
    }

    Rectangle {
        anchors.fill: parent
        radius: 48
        color: "#ff2d8f"
        border.color: "white"; border.width: 3
        Text { anchors.centerIn: parent; text: "kupo " + win.step; color: "white"; font.bold: true }
        MouseArea { anchors.fill: parent; onClicked: console.log("spike6: clicked the body") }
    }

    // "Walk": the margins are set from a function of the window, so the attached
    // object is the window's (inside the Timer it would be the Timer's).
    function walkTo(right) {
        const m = LayerShell.Window.margins;
        m.right = right;
        LayerShell.Window.margins = m;
    }
    property real t0: Date.now()
    Timer {
        interval: 33; running: true; repeat: true
        onTriggered: {
            win.step++;
            win.walkTo(400 + Math.round((Date.now() - win.t0) / 1000 * 120));
            if (win.step % 30 === 0) console.log("spike6: frame", win.step, "margins", String(LayerShell.Window.margins));
        }
    }
}
