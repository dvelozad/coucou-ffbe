// One FFBE sheet from Mission Control, drawn frame by frame. No art ships with
// the widget: the sheet is fetched at run time (see Units.qml).
//
// The scale is set by the idle frame, so the character keeps its size when a
// wider animation plays; its effects may spill past the box.
import QtQuick
import "../code/logic.js" as Logic

Item {
    id: sprite

    property var animations: null
    property string sheetBase: ""
    property string state_: "idle"
    property bool playing: true
    // A reaction's sheet, played over the state's own animation.
    property string forcedAnim: ""
    // For tiny boxes: fit the character itself rather than its whole frame.
    property bool iconFit: false
    readonly property bool ready: animations !== null && sheet.status === Image.Ready

    readonly property string animName: (forcedAnim !== "" && animations && animations[forcedAnim])
        ? forcedAnim : Logic.animFor(state_, animations)
    readonly property var anim: animations ? animations[animName] : null
    readonly property var idle: animations ? animations["idle"] : null
    readonly property var place: (anim && idle)
        ? (iconFit ? Logic.iconPlace : Logic.framePlace)(anim, idle, width, height)
        : ({ x: 0, y: 0, zoom: 0 })
    readonly property real zoom: place.zoom
    property int frame: 0

    implicitWidth: idle ? Math.round(height * idle.frameW / idle.frameH) : height

    onAnimNameChanged: frame = 0

    Timer {
        interval: Logic.frameMs(sprite.anim, sprite.frame)
        running: sprite.playing && sprite.visible && sprite.anim !== null && sprite.anim.count > 1
        repeat: true
        onTriggered: sprite.frame = (sprite.frame + 1) % sprite.anim.count
    }

    Item {
        x: sprite.place.x
        y: sprite.place.y
        width: sprite.anim ? sprite.anim.frameW * sprite.zoom : 0
        height: sprite.anim ? sprite.anim.frameH * sprite.zoom : 0
        clip: true

        Image {
            id: sheet
            source: sprite.anim ? sprite.sheetBase + "/" + encodeURIComponent(sprite.anim.sheet) : ""
            smooth: false
            asynchronous: true
            readonly property var origin: sprite.anim ? Logic.frameOrigin(sprite.anim, sprite.frame) : ({ x: 0, y: 0 })
            x: -origin.x * sprite.zoom
            y: -origin.y * sprite.zoom
            width: implicitWidth * sprite.zoom
            height: implicitHeight * sprite.zoom
        }
    }
}
