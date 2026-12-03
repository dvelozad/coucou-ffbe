// A button that reports the pointer it was clicked with.
//
// Plasma's Button gives no access to the click itself, and a decision must
// carry the real ClickEvidence (pointer type and position), so the card's
// buttons are drawn from Kirigami's theme colours and clicked through a
// TapHandler. That also makes the 600 ms guard impossible to bypass: the only
// path to `tapped` is a real press on this item.
import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: button

    property string text: ""
    property string kind: "normal"   // normal | primary | destructive | selected
    signal tapped(real sceneX, real sceneY, int pointerType)

    implicitHeight: Math.max(Kirigami.Units.gridUnit * 1.7,
                             label.implicitHeight + Kirigami.Units.smallSpacing * 2)
    implicitWidth: label.implicitWidth + Kirigami.Units.gridUnit * 1.8

    Rectangle {
        anchors.fill: parent
        radius: Kirigami.Units.smallSpacing * 1.5
        color: {
            if (button.kind === "primary")
                return hover.hovered ? Qt.lighter(Kirigami.Theme.positiveBackgroundColor, 1.08)
                                     : Kirigami.Theme.positiveBackgroundColor;
            if (button.kind === "destructive")
                return hover.hovered ? Qt.lighter(Kirigami.Theme.negativeBackgroundColor, 1.08)
                                     : Kirigami.Theme.negativeBackgroundColor;
            if (button.kind === "selected")
                return Kirigami.Theme.highlightColor;
            return hover.hovered ? Kirigami.Theme.hoverColor : Kirigami.Theme.backgroundColor;
        }
        border.width: button.kind === "normal" ? 1 : 0
        border.color: Kirigami.Theme.disabledTextColor
        opacity: button.enabled ? 1 : 0.5
    }

    Text {
        id: label
        anchors.centerIn: parent
        text: button.text
        font: Kirigami.Theme.defaultFont
        color: button.kind === "selected" ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
        elide: Text.ElideRight
    }

    HoverHandler { id: hover }

    TapHandler {
        enabled: button.enabled
        onTapped: function (eventPoint) {
            const device = eventPoint.device;
            button.tapped(eventPoint.scenePosition.x, eventPoint.scenePosition.y,
                          device ? device.type : 1);
        }
    }
}
