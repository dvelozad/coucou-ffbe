// The dashboard as a drawer: a layer-shell window of the panel's own process,
// held against the left or the right edge of the screen and as tall as the
// room the panels leave. Its ground is the panel's own: the Plasma style's
// panel background, as see-through as the panels are, over the compositor's
// blur, with the style's edge along the inner side only. How it comes and
// goes is the compositor's business (linux/kde/kwin-effect/coucou-drawer).
//
// It closes when another window is clicked (unless it is kept open), on
// Escape, and when whoever opened it asks again. Its inner edge can be dragged
// to choose the width; the new width is taken when the edge is let go, so the
// window is resized once rather than at every step of the drag.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Window
import org.kde.layershell as LayerShell
import org.kde.kirigami as Kirigami
import org.kde.ksvg as KSvg
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Window {
    id: drawer

    // left | right
    property string side: "left"
    // Kept open when another window takes the focus.
    property bool pinned: false
    // Whether showing it takes the keyboard. Not when it opens on its own (a
    // request arrived): what is being typed elsewhere must not land here. It
    // then has no keyboard at all until it is clicked.
    property bool takesFocus: true
    // Clicked since it was shown.
    property bool engaged: false
    property int minimumDrawerWidth: Kirigami.Units.gridUnit * 22
    property int maximumDrawerWidth: Kirigami.Units.gridUnit * 60
    default property alias content: host.data

    signal closeAsked()
    // It opened without the keyboard and has now been clicked.
    signal taken()
    signal widthPicked(int width)

    // Whether it has held the focus since it was shown: only then does losing
    // it mean "the user went elsewhere".
    property bool held: false

    // The window is Plasma's for one thing only: it asks the compositor for
    // the blur behind it. Its own ground is the style's popup background,
    // which is more opaque than a panel, so that is faded out and the panel's
    // background is drawn in its place (the popup does the same to follow its
    // opacity setting). No frame of its own, hence no padding.
    // (No edge at all, written as a sum: a bare 0 is not taken as a set of edges.)
    borders: Qt.TopEdge & Qt.BottomEdge
    function clearGround() {
        const items = drawer.contentItem ? drawer.contentItem.children : [];
        for (let i = 0; i < items.length; i++) {
            if (String(items[i]).indexOf("DialogBackground") >= 0)
                items[i].opacity = 0;
        }
    }
    Component.onCompleted: drawer.clearGround()
    height: Screen.desktopAvailableHeight > 0 ? Screen.desktopAvailableHeight : 800

    LayerShell.Window.scope: "coucou-dashboard"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
        | (drawer.side === "right" ? LayerShell.Window.AnchorRight : LayerShell.Window.AnchorLeft)
    // 0: the panels' room is respected, and no room is taken from other windows.
    LayerShell.Window.exclusionZone: 0
    // The compositor gives a new layer surface the keyboard when it may have
    // it, whatever activateOnShow says: one that must not take it has none.
    LayerShell.Window.keyboardInteractivity: drawer.takesFocus || drawer.engaged
        ? LayerShell.Window.KeyboardInteractivityOnDemand
        : LayerShell.Window.KeyboardInteractivityNone
    LayerShell.Window.activateOnShow: drawer.takesFocus
    // The screen in use: an edge pushed on a second monitor opens it there.
    LayerShell.Window.wantsToBeOnActiveScreen: true

    onVisibleChanged: {
        drawer.clearGround();
        drawer.held = false;
        drawer.engaged = false;
        if (drawer.visible && drawer.takesFocus)
            drawer.requestActivate();
    }

    /** The user clicked in it: from here on it may have the keyboard. */
    function engage() {
        if (drawer.engaged || drawer.takesFocus)
            return;
        drawer.engaged = true;
        drawer.taken();
        drawer.requestActivate();
    }
    // Without the keyboard (opened for a request, not yet clicked) the focus
    // says nothing about the user, so it is not listened to.
    onActiveChanged: {
        if (!drawer.takesFocus && !drawer.engaged)
            return;
        if (drawer.active)
            drawer.held = true;
        else if (drawer.visible && drawer.held && !drawer.pinned && !grip.pressed)
            drawer.closeAsked();
    }

    // The window lays its main item out inside the popup style's padding,
    // which it keeps even without a frame; the drawer's own ground and
    // contents take the whole window.
    mainItem: Item {
      Item {
        id: frame
        x: -drawer.leftPadding
        y: -drawer.topPadding
        width: drawer.width
        height: drawer.height

        // The panel's background, with its edge on the inner side alone: the
        // other three sides lie against the screen's edge and the panels.
        KSvg.FrameSvgItem {
            id: ground
            anchors.fill: parent
            imagePath: "widgets/panel-background"
            prefix: [drawer.side === "right" ? "east" : "west", ""]
            enabledBorders: drawer.side === "right" ? KSvg.FrameSvg.LeftBorder : KSvg.FrameSvg.RightBorder
        }

        FocusScope {
            id: host
            anchors.fill: parent
            anchors.leftMargin: drawer.side === "right" ? ground.margins.left : 0
            anchors.rightMargin: drawer.side === "right" ? 0 : ground.margins.right
            focus: true
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            // A page that uses Escape itself (a field, a menu) gets it first.
            Keys.onEscapePressed: drawer.closeAsked()
        }

        // Sees every press without taking it: what is under it still gets the click.
        Item {
            anchors.fill: parent
            z: 1000
            TapHandler {
                acceptedButtons: Qt.AllButtons
                gesturePolicy: TapHandler.DragThreshold
                onPressedChanged: if (pressed) drawer.engage()
            }
        }

        // The grip on the inner edge.
        MouseArea {
            id: grip
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            x: drawer.side === "right" ? 0 : parent.width - width
            width: 6
            cursorShape: Qt.SizeHorCursor
            preventStealing: true
            // The width the pointer asks for, while it is held.
            property int wanted: 0
            function ask(mouseX) {
                // The pointer's place across the window.
                const sceneX = frame.x + grip.x + mouseX;
                const width = drawer.side === "right" ? drawer.width - sceneX : sceneX;
                grip.wanted = Math.round(Math.max(drawer.minimumDrawerWidth,
                                                  Math.min(drawer.maximumDrawerWidth, width)));
            }
            onPressed: function (mouse) { grip.ask(mouse.x) }
            onPositionChanged: function (mouse) { if (grip.pressed) grip.ask(mouse.x) }
            onReleased: {
                if (grip.wanted > 0 && Math.abs(grip.wanted - drawer.width) > 2)
                    drawer.widthPicked(grip.wanted);
                grip.wanted = 0;
            }

            Rectangle {
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                x: drawer.side === "right" ? 0 : parent.width - width
                width: 2
                visible: grip.pressed || grip.containsMouse
                color: host.Kirigami.Theme.highlightColor
            }
            hoverEnabled: true
        }
      }
    }
}
