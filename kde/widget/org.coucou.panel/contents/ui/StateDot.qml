// The panel's state dot. The only place with a fixed palette: four names, each
// a Kirigami theme colour (design section 7 asks exactly for this).
import QtQuick
import org.kde.kirigami as Kirigami

Rectangle {
    id: dot
    property string token: "neutral"

    width: Math.round(Kirigami.Units.gridUnit * 0.42)
    height: width
    radius: width / 2
    color: token === "positive" ? Kirigami.Theme.positiveTextColor
         : token === "negative" ? Kirigami.Theme.negativeTextColor
         : token === "disabled" ? Kirigami.Theme.disabledTextColor
         : Kirigami.Theme.neutralTextColor
}
