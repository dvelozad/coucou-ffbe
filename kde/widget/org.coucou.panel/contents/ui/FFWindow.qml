// The game's menu window: a blue fall-off inside a light rule with an ink line
// under it. Drawn here; no art.
import QtQuick

Rectangle {
    id: box
    property bool lit: true
    property bool hot: false
    radius: 7
    border.width: 2
    border.color: box.lit ? "#f4f6fc" : box.hot ? "#c9d3e6" : "#8794b3"
    gradient: Gradient {
        GradientStop { position: 0; color: box.lit ? "#5578e6" : box.hot ? "#2c3a5e" : "#222c48" }
        GradientStop { position: 0.5; color: box.lit ? "#243fae" : "#141b30" }
        GradientStop { position: 1; color: box.lit ? "#0c1a66" : "#0a0f1e" }
    }
    Behavior on border.color { ColorAnimation { duration: 140 } }
    // The ink line inside the rule.
    Rectangle {
        anchors.fill: parent
        anchors.margins: 2
        radius: box.radius - 2
        color: "transparent"
        border.width: 1
        border.color: "#0a1030"
    }
    // A soft light along the top, as the windows have.
    Rectangle {
        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
        anchors.margins: 3
        height: parent.height * 0.42
        radius: box.radius - 3
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, box.lit ? 0.22 : 0.07) }
            GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0) }
        }
    }
}
