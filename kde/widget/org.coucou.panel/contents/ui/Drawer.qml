// The dashboard as a drawer: a layer-shell window of the panel's own process,
// held against the left or the right edge of the screen and as tall as the
// room the panels leave. A solid surface with one line along its inner edge;
// it appears and goes at once.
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

Window {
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

    color: host.Kirigami.Theme.backgroundColor
    flags: Qt.FramelessWindowHint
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

    FocusScope {
        id: host
        anchors.fill: parent
        anchors.leftMargin: drawer.side === "right" ? 1 : 0
        anchors.rightMargin: drawer.side === "right" ? 0 : 1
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

    // The line along the inner edge.
    Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        x: drawer.side === "right" ? 0 : parent.width - 1
        width: 1
        color: Qt.alpha(host.Kirigami.Theme.textColor, 0.2)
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
            // Scene x: the pointer's place across the window.
            const sceneX = grip.x + mouseX;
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
