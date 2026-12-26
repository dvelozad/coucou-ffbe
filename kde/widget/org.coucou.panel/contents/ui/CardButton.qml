// A button that reports the pointer it was clicked with.
//
// Plasma's Button gives no access to the click itself, and a decision must
// carry the real ClickEvidence (pointer type and position), so the card's
// buttons are drawn from the desktop's colours and clicked through a
// TapHandler. That also makes the 600 ms guard impossible to bypass: the only
// path to `tapped` is a real press on this item.
import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: button

    property string text: ""
    property string kind: "normal"   // normal | primary | destructive | selected
    signal tapped(real sceneX, real sceneY, int pointerType)

    // One height for every button, a small radius, a solid fill or a plain
    // border. Hover changes the colour and nothing else.
    implicitHeight: Math.max(Math.round(Kirigami.Units.gridUnit * 1.75),
                             label.implicitHeight + Kirigami.Units.smallSpacing * 2)
    implicitWidth: label.implicitWidth + Kirigami.Units.gridUnit * 1.5
    opacity: button.enabled ? 1 : 0.5

    readonly property color line: Qt.alpha(Kirigami.Theme.textColor, 0.25)

    // The words on a filled button: the scheme's own colour for them when it
    // can be read on the fill (4.5:1), else black or white, whichever reads.
    function luminance(c) {
        function lin(v) { return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }
        return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    }
    function contrast(a, b) {
        const la = button.luminance(a), lb = button.luminance(b);
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
    }
    readonly property color onFill: {
        const fill = Kirigami.Theme.highlightColor, own = Kirigami.Theme.highlightedTextColor;
        if (button.contrast(fill, own) >= 4.5)
            return own;
        return button.luminance(fill) > 0.18 ? "#000000" : "#ffffff";
    }

    Rectangle {
        anchors.fill: parent
        radius: 6
        color: {
            if (button.kind === "primary" || button.kind === "selected")
                return hover.hovered ? Qt.lighter(Kirigami.Theme.highlightColor, 1.1)
                                     : Kirigami.Theme.highlightColor;
            return hover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent";
        }
        border.width: button.kind === "primary" || button.kind === "selected" ? 0 : 1
        border.color: button.kind === "destructive" ? Qt.alpha(Kirigami.Theme.negativeTextColor, 0.6)
                                                    : button.line
        Behavior on color { ColorAnimation { duration: 120 } }
    }

    Text {
        id: label
        anchors.centerIn: parent
        width: Math.min(implicitWidth, button.width - Kirigami.Units.smallSpacing * 2)
        text: button.text
        font: Kirigami.Theme.defaultFont
        color: button.kind === "primary" || button.kind === "selected" ? button.onFill
             : button.kind === "destructive" ? Kirigami.Theme.negativeTextColor
             : Kirigami.Theme.textColor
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
