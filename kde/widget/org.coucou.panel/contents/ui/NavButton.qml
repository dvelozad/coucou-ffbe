// A page's button in the popup's header: a drawn mark, no words. The page on
// show is gold with a bar under it; the name is in the tooltip and for screen
// readers. Marks: home | chat | drop | new | lab | recap | links.
import QtQuick
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: nav

    property string mark: "home"
    property string name: ""
    property bool current: false
    // A small red count on the corner (sessions waiting, files held).
    property int badge: 0

    signal chosen()

    implicitWidth: Math.round(Kirigami.Units.gridUnit * 2.3)
    implicitHeight: Math.round(Kirigami.Units.gridUnit * 2)

    readonly property color ink: nav.current ? "#f5c542" : Kirigami.Theme.textColor

    Rectangle {
        anchors.fill: parent
        anchors.margins: 2
        radius: 7
        color: nav.current ? Qt.alpha("#f5c542", 0.14)
             : hover.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.1) : "transparent"
        Behavior on color { ColorAnimation { duration: 120 } }
    }
    Canvas {
        id: art
        anchors.centerIn: parent
        width: Math.round(Kirigami.Units.gridUnit * 1.2)
        height: width
        opacity: nav.current || hover.hovered ? 1 : 0.75
        scale: tap.pressed ? 0.88 : 1
        Behavior on scale { NumberAnimation { duration: 90 } }
        property color ink: nav.ink
        property string mark: nav.mark
        onInkChanged: requestPaint()
        onMarkChanged: requestPaint()
        onWidthChanged: requestPaint()
        onPaint: {
            const c = getContext("2d"), s = width / 24;
            c.reset();
            c.scale(s, s);
            c.strokeStyle = art.ink;
            c.fillStyle = art.ink;
            c.lineWidth = 2;
            c.lineJoin = "round";
            c.lineCap = "round";
            c.beginPath();
            if (art.mark === "home") {
                // A roof and a house with its door.
                c.moveTo(3, 11.5); c.lineTo(12, 3.5); c.lineTo(21, 11.5);
                c.moveTo(5.5, 10); c.lineTo(5.5, 20); c.lineTo(18.5, 20); c.lineTo(18.5, 10);
                c.moveTo(10, 20); c.lineTo(10, 14.5); c.lineTo(14, 14.5); c.lineTo(14, 20);
                c.stroke();
            } else if (art.mark === "chat") {
                // A speech bubble with its tail, and three dots.
                c.moveTo(6, 4.5); c.lineTo(18, 4.5); c.arcTo(21, 4.5, 21, 7.5, 3);
                c.lineTo(21, 13.5); c.arcTo(21, 16.5, 18, 16.5, 3);
                c.lineTo(11, 16.5); c.lineTo(6.5, 20.5); c.lineTo(6.5, 16.5);
                c.arcTo(3, 16.5, 3, 13.5, 3); c.lineTo(3, 7.5); c.arcTo(3, 4.5, 6, 4.5, 3);
                c.stroke();
                [8, 12, 16].forEach(function (x) { c.beginPath(); c.arc(x, 10.5, 1.15, 0, Math.PI * 2); c.fill(); });
            } else if (art.mark === "drop") {
                // An arrow into a tray.
                c.moveTo(12, 3); c.lineTo(12, 14);
                c.moveTo(7.5, 10); c.lineTo(12, 14.5); c.lineTo(16.5, 10);
                c.moveTo(3.5, 14.5); c.lineTo(3.5, 19); c.arcTo(3.5, 20.5, 5, 20.5, 1.5);
                c.lineTo(19, 20.5); c.arcTo(20.5, 20.5, 20.5, 19, 1.5); c.lineTo(20.5, 14.5);
                c.stroke();
            } else if (art.mark === "recap") {
                // A small bar chart on a baseline.
                c.moveTo(4, 21); c.lineTo(20, 21);
                c.moveTo(6.5, 19); c.lineTo(6.5, 12);
                c.moveTo(12, 19); c.lineTo(12, 7);
                c.moveTo(17.5, 19); c.lineTo(17.5, 10);
                c.stroke();
            } else if (art.mark === "lab") {
                // Mission Control: a flag with a star, its pole planted.
                c.moveTo(6, 21); c.lineTo(6, 3);
                c.moveTo(6.5, 4); c.lineTo(16, 4); c.lineTo(13.5, 8);
                c.lineTo(16, 12); c.lineTo(6.5, 12); c.closePath();
                c.stroke();
                // A five-point star beside the flag.
                const cx = 17, cy = 17, r = 4;
                c.beginPath();
                for (let i = 0; i < 5; ++i) {
                    const outer = -Math.PI / 2 + i * 2 * Math.PI / 5;
                    const inner = outer + Math.PI / 5;
                    c.lineTo(cx + Math.cos(outer) * r, cy + Math.sin(outer) * r);
                    c.lineTo(cx + Math.cos(inner) * r * 0.45, cy + Math.sin(inner) * r * 0.45);
                }
                c.closePath();
                c.stroke();
            } else if (art.mark === "links") {
                // A chain: two capsule links, overlapping on a diagonal.
                c.save();
                c.translate(12, 12);
                c.rotate(-Math.PI / 4);
                [-4.4, 4.4].forEach(function (cx) {
                    const x = cx - 4.6, y = -3.1, w = 9.2, h = 6.2, r = 3.1;
                    c.beginPath();
                    c.moveTo(x + r, y);
                    c.lineTo(x + w - r, y);
                    c.arcTo(x + w, y, x + w, y + r, r);
                    c.lineTo(x + w, y + h - r);
                    c.arcTo(x + w, y + h, x + w - r, y + h, r);
                    c.lineTo(x + r, y + h);
                    c.arcTo(x, y + h, x, y + h - r, r);
                    c.lineTo(x, y + r);
                    c.arcTo(x, y, x + r, y, r);
                    c.stroke();
                });
                c.restore();
            } else {
                // A crystal with a plus in it: summon a session.
                c.moveTo(12, 2.5); c.lineTo(20.5, 12); c.lineTo(12, 21.5); c.lineTo(3.5, 12); c.closePath();
                c.moveTo(12, 8.5); c.lineTo(12, 15.5);
                c.moveTo(8.5, 12); c.lineTo(15.5, 12);
                c.stroke();
            }
        }
    }
    // The bar under the page on show.
    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: nav.current ? parent.width * 0.5 : 0
        height: 2.5
        radius: 1.25
        color: "#f5c542"
        Behavior on width { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
    }
    Rectangle {
        visible: nav.badge > 0
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 1
        width: Math.max(height, badgeText.implicitWidth + 6)
        height: Math.round(Kirigami.Units.gridUnit * 0.78)
        radius: height / 2
        color: "#e0484c"
        border.color: "#ffffff"
        Text {
            id: badgeText
            anchors.centerIn: parent
            text: String(nav.badge)
            color: "white"
            font.bold: true
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.52)
        }
    }

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { id: tap; onTapped: nav.chosen() }
    PlasmaComponents.ToolTip.text: nav.name
    PlasmaComponents.ToolTip.visible: hover.hovered
    PlasmaComponents.ToolTip.delay: 400
    Accessible.role: Accessible.Button
    Accessible.name: nav.name
    activeFocusOnTab: true
    Keys.onReturnPressed: nav.chosen()
    Keys.onSpacePressed: nav.chosen()
}
