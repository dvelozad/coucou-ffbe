// A herdr tab's name on a small plate, tinted by what goes on in it.
import QtQuick
import org.kde.kirigami as Kirigami
import "../code/home.js" as Home

Rectangle {
    id: plate
    property var tab: ({})
    readonly property string mood: Home.mood(plate.tab)
    function tint(mood) {
        return mood === "waiting" ? "#ff6b6b" : mood === "working" ? "#7dffb0" : mood === "unseen" ? "#fff2b8" : "#f5c542";
    }
    width: label.implicitWidth + Kirigami.Units.largeSpacing
    height: Math.round(Kirigami.Units.gridUnit * 1.05)
    radius: 4
    color: plate.mood === "quiet" ? Qt.alpha(Kirigami.Theme.textColor, 0.09) : Qt.alpha(plate.tint(plate.mood), 0.16)
    border.width: 1
    border.color: plate.mood === "quiet" ? Qt.alpha(Kirigami.Theme.textColor, 0.18) : Qt.alpha(plate.tint(plate.mood), 0.6)
    Text {
        id: label
        anchors.centerIn: parent
        text: (plate.mood === "quiet" ? "" : "● ") + String(plate.tab.label || "") + "  " + String(plate.tab.total || "")
        color: Kirigami.Theme.textColor
        opacity: 0.8
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
        font.weight: Font.DemiBold
    }
}
