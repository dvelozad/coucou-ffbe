// A page's button in the popup's header: a drawn mark, no words. The page on
// show is gold with a bar under it; the name is in the tooltip and for screen
// readers. Marks: home | chat | drop | new | lab | recap | links.
//
// The marks are ShapePaths instead of a Canvas: a Canvas paints on the CPU and
// re-uploads a texture on every repaint, while the marks sit in the panel
// header and are asked to repaint on every hover, press and page change. They
// are drawn in a 24-unit square, as the Canvas was, and scaled to the button.
import QtQuick
import QtQuick.Shapes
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
    Item {
        id: art
        anchors.centerIn: parent
        width: Math.round(Kirigami.Units.gridUnit * 1.2)
        height: width
        opacity: nav.current || hover.hovered ? 1 : 0.75
        scale: tap.pressed ? 0.88 : 1
        Behavior on scale { ScaleAnimator { duration: 90 } }

        // The Canvas drew in a 24-unit square and scaled it to the item; the
        // shapes keep that square so the coordinates below are the Canvas's.
        Item {
            width: 24
            height: 24
            anchors.centerIn: parent
            scale: art.width / 24

            Shape {
                anchors.fill: parent
                visible: nav.mark === "home"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 3; y: 11.5 }
                    PathLine { x: 12; y: 3.5 }
                    PathLine { x: 21; y: 11.5 }
                    PathMove { x: 5.5; y: 10 }
                    PathLine { x: 5.5; y: 20 }
                    PathLine { x: 18.5; y: 20 }
                    PathLine { x: 18.5; y: 10 }
                    PathMove { x: 10; y: 20 }
                    PathLine { x: 10; y: 14.5 }
                    PathLine { x: 14; y: 14.5 }
                    PathLine { x: 14; y: 20 }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark === "chat"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 6; y: 4.5 }
                    PathLine { x: 18; y: 4.5 }
                    PathAngleArc {
                        centerX: 18; centerY: 7.5; radiusX: 3; radiusY: 3
                        startAngle: 270; sweepAngle: 90
                    }
                    PathLine { x: 21; y: 13.5 }
                    PathAngleArc {
                        centerX: 18; centerY: 13.5; radiusX: 3; radiusY: 3
                        startAngle: 0; sweepAngle: 90
                    }
                    PathLine { x: 11; y: 16.5 }
                    PathLine { x: 6.5; y: 20.5 }
                    PathLine { x: 6.5; y: 16.5 }
                    PathLine { x: 6; y: 16.5 }
                    PathAngleArc {
                        centerX: 6; centerY: 13.5; radiusX: 3; radiusY: 3
                        startAngle: 90; sweepAngle: 90
                    }
                    PathLine { x: 3; y: 7.5 }
                    PathAngleArc {
                        centerX: 6; centerY: 7.5; radiusX: 3; radiusY: 3
                        startAngle: 180; sweepAngle: 90
                    }
                }
                ShapePath {
                    strokeWidth: -1
                    fillColor: nav.ink
                    PathAngleArc {
                        centerX: 8; centerY: 10.5; radiusX: 1.15; radiusY: 1.15
                        startAngle: 0; sweepAngle: 360
                    }
                    PathAngleArc {
                        centerX: 12; centerY: 10.5; radiusX: 1.15; radiusY: 1.15
                        startAngle: 0; sweepAngle: 360
                    }
                    PathAngleArc {
                        centerX: 16; centerY: 10.5; radiusX: 1.15; radiusY: 1.15
                        startAngle: 0; sweepAngle: 360
                    }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark === "drop"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 12; y: 3 }
                    PathLine { x: 12; y: 14 }
                    PathMove { x: 7.5; y: 10 }
                    PathLine { x: 12; y: 14.5 }
                    PathLine { x: 16.5; y: 10 }
                    PathMove { x: 3.5; y: 14.5 }
                    PathLine { x: 3.5; y: 19 }
                    PathAngleArc {
                        centerX: 5; centerY: 19; radiusX: 1.5; radiusY: 1.5
                        startAngle: 180; sweepAngle: -90
                    }
                    PathLine { x: 19; y: 20.5 }
                    PathAngleArc {
                        centerX: 19; centerY: 19; radiusX: 1.5; radiusY: 1.5
                        startAngle: 90; sweepAngle: -90
                    }
                    PathLine { x: 20.5; y: 14.5 }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark === "recap"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 4; y: 21 }
                    PathLine { x: 20; y: 21 }
                    PathMove { x: 6.5; y: 19 }
                    PathLine { x: 6.5; y: 12 }
                    PathMove { x: 12; y: 19 }
                    PathLine { x: 12; y: 7 }
                    PathMove { x: 17.5; y: 19 }
                    PathLine { x: 17.5; y: 10 }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark === "lab"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 6; y: 21 }
                    PathLine { x: 6; y: 3 }
                    PathMove { x: 6.5; y: 4 }
                    PathLine { x: 16; y: 4 }
                    PathLine { x: 13.5; y: 8 }
                    PathLine { x: 16; y: 12 }
                    PathLine { x: 6.5; y: 12 }
                    PathLine { x: 6.5; y: 4 }
                    PathMove { x: 17; y: 13 }
                    PathLine { x: 18.06; y: 15.54 }
                    PathLine { x: 20.8; y: 15.76 }
                    PathLine { x: 18.71; y: 17.56 }
                    PathLine { x: 19.35; y: 20.24 }
                    PathLine { x: 17; y: 18.8 }
                    PathLine { x: 14.65; y: 20.24 }
                    PathLine { x: 15.29; y: 17.56 }
                    PathLine { x: 13.2; y: 15.76 }
                    PathLine { x: 15.94; y: 15.54 }
                    PathLine { x: 17; y: 13 }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark === "links"
                preferredRendererType: Shape.CurveRenderer
                transform: Rotation { origin.x: 12; origin.y: 12; angle: -45 }
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    // The left capsule.
                    PathMove { x: 6.1; y: 8.9 }
                    PathLine { x: 9.1; y: 8.9 }
                    PathAngleArc {
                        centerX: 9.1; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 270; sweepAngle: 90
                    }
                    PathAngleArc {
                        centerX: 9.1; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 0; sweepAngle: 90
                    }
                    PathLine { x: 6.1; y: 15.1 }
                    PathAngleArc {
                        centerX: 6.1; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 90; sweepAngle: 90
                    }
                    PathAngleArc {
                        centerX: 6.1; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 180; sweepAngle: 90
                    }
                }
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    // The right capsule, overlapping the left one.
                    PathMove { x: 14.9; y: 8.9 }
                    PathLine { x: 17.9; y: 8.9 }
                    PathAngleArc {
                        centerX: 17.9; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 270; sweepAngle: 90
                    }
                    PathAngleArc {
                        centerX: 17.9; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 0; sweepAngle: 90
                    }
                    PathLine { x: 14.9; y: 15.1 }
                    PathAngleArc {
                        centerX: 14.9; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 90; sweepAngle: 90
                    }
                    PathAngleArc {
                        centerX: 14.9; centerY: 12; radiusX: 3.1; radiusY: 3.1
                        startAngle: 180; sweepAngle: 90
                    }
                }
            }

            Shape {
                anchors.fill: parent
                visible: nav.mark !== "home" && nav.mark !== "chat" && nav.mark !== "drop"
                         && nav.mark !== "recap" && nav.mark !== "lab" && nav.mark !== "links"
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: nav.ink
                    strokeWidth: 2
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    fillColor: "transparent"
                    PathMove { x: 12; y: 2.5 }
                    PathLine { x: 20.5; y: 12 }
                    PathLine { x: 12; y: 21.5 }
                    PathLine { x: 3.5; y: 12 }
                    PathLine { x: 12; y: 2.5 }
                    PathMove { x: 12; y: 8.5 }
                    PathLine { x: 12; y: 15.5 }
                    PathMove { x: 8.5; y: 12 }
                    PathLine { x: 15.5; y: 12 }
                }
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
