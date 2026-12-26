// A plain surface for a block that stands apart from the page: a solid ground,
// one thin line around it, a small radius. No gradient, no shadow.
//   selected: the one of several that is chosen (the line takes the highlight colour)
//   hot:      the pointer is over it (the ground lightens; colour only)
import QtQuick
import org.kde.kirigami as Kirigami

Rectangle {
    id: surface
    property bool selected: false
    property bool hot: false

    radius: 6
    color: surface.hot ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.textColor, 0.06))
                       : Kirigami.Theme.backgroundColor
    border.width: 1
    border.color: surface.selected ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.2)
    Behavior on color { ColorAnimation { duration: 120 } }
}
