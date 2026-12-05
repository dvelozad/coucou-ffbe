// The companion on the desktop: a layer-shell window of the panel's own
// process (no second process, unlike the spike's qml runtime), only as large as
// the character so the rest of the screen stays clickable. It is layer Top,
// anchored to the bottom edge, never takes the keyboard, and stays on the
// panel's screen.
//
// It walks along the bottom edge (the move sheet, mirrored when walking right),
// stops to idle, lies down when asleep, runs to the panel's edge and jumps when
// a request arrives, and celebrates a finish. A click pokes it; dragging it
// carries it, and it falls back to the bottom edge where released. It hides
// while a request card is on screen so it can never cover one.
import QtQuick
import org.kde.layershell as LayerShell
import "../code/anim.js" as Anim

Window {
    id: win

    property var animations: null
    property string sheetBase: ""
    property string state_: "idle"
    property bool asleep: false
    property string level: "full"
    // False when the screen is locked, the widget is hidden, or motion is off.
    property bool allowed: true
    // False while a request card is on screen (it must never be covered).
    property bool shown: true
    property string panelSide: "bottom"
    property int panelThickness: 0
    property var desktopScreen: null
    property int screenWidth: 1280
    property int characterSize: 96

    // walk | idle | flee | celebrate
    property string mode: "walk"
    property real walkX: 40
    property int dir: 1
    property real targetX: 40
    property real bottomMargin: 0
    property bool carried: false
    property bool arrived: false

    signal poked()
    signal pokeDizzy()

    readonly property real minX: panelSide === "left" ? panelThickness : 0
    readonly property real maxX: Math.max(minX, screenWidth - width - (panelSide === "right" ? panelThickness : 0))
    readonly property bool moving: shown && allowed && !asleep && Anim.animates(level)
    readonly property bool walking: moving && (mode === "walk" || mode === "flee") && !carried
    readonly property int speed: mode === "flee" ? Math.max(90, Anim.walkSpeed(level) * 3)
                                                 : Anim.walkSpeed(level)

    width: Math.max(48, Math.round(characterSize))
    height: Math.max(48, Math.round(characterSize))
    visible: shown
    color: "transparent"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "coucou-companion"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorLeft
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
    LayerShell.Window.activateOnShow: false
    LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

    // Spike 6's lesson: the attached object must be the window's, so margins are
    // set from a function of the window, never from inside a Timer's scope.
    property bool placed: false

    function place() {
        if (!win.placed)
            return;
        const left = Math.round(win.walkX);
        const bottom = Math.round(win.bottomMargin);
        try {
            const margins = LayerShell.Window.margins;
            margins.left = left;
            margins.bottom = bottom;
            LayerShell.Window.margins = margins;
        } catch (e) {
            LayerShell.Window.margins = { left: left, top: 0, right: 0, bottom: bottom };
        }
    }

    onWalkXChanged: win.place()
    onBottomMarginChanged: win.place()
    onWidthChanged: win.place()
    onPanelThicknessChanged: {
        if (!win.carried)
            win.bottomMargin = win.panelThickness;
        win.place();
    }
    onDesktopScreenChanged: {
        if (desktopScreen)
            LayerShell.Window.screen = desktopScreen;
    }
    Component.onCompleted: {
        if (desktopScreen)
            LayerShell.Window.screen = desktopScreen;
        win.bottomMargin = panelThickness;
        win.walkX = Math.max(win.minX, Math.min(win.maxX, win.walkX));
        win.placed = true;
        win.place();
        win.note();
        console.warn("COUCOU " + JSON.stringify({
            ev: "desktop_config", width: win.width, height: win.height,
            anchors: Number(LayerShell.Window.anchors), layer: Number(LayerShell.Window.layer),
            keyboard: Number(LayerShell.Window.keyboardInteractivity),
            exclusion: Number(LayerShell.Window.exclusionZone),
            screen: !!win.desktopScreen,
            margins: String(LayerShell.Window.margins)
        }));
        decideTimer.start();
    }

    onShownChanged: console.warn("COUCOU " + JSON.stringify({ ev: "desktop_shown",
                                                               on: win.shown }))

    // Lifecycle facts only: mode, direction and counts, never a screen name.
    function note() {
        console.warn("COUCOU " + JSON.stringify({ ev: "desktop", mode: win.mode,
                                                   x: Math.round(win.walkX), dir: win.dir,
                                                   ms: Date.now() }));
    }

    onModeChanged: note()

    // ── The character ────────────────────────────────────────────────────────
    Companion {
        id: kid
        tag: "desktop"
        anchors.fill: parent
        animations: win.animations
        sheetBase: win.sheetBase
        state_: win.mode === "flee" ? "blocked" : win.state_
        asleep: win.asleep
        level: win.level
        playing: win.allowed && win.shown
        interactive: false
        mirrored: win.walking && win.dir > 0
        sheetOverride: win.mode === "celebrate" ? "win"
                     : (win.walking || win.carried ? "move" : "")
    }

    Connections {
        target: kid
        function onPoked() { win.poked() }
        function onPokeDizzy() { win.pokeDizzy() }
    }

    function jump() {
        kid.react("alert");
    }

    /** Forward a daemon reaction to the character; its emote layer draws it. */
    function react(name) {
        kid.react(String(name));
    }

    function celebrate() {
        if (!win.shown || !Anim.animates(win.level))
            return;
        win.mode = "celebrate";
        kid.react("happy");
        celebrateTimer.restart();
        decideTimer.stop();
    }

    function startle() {
        win.mode = "flee";
        win.targetX = Anim.fleeX(win.panelSide, win.walkX, win.minX, win.maxX);
        win.arrived = false;
    }

    function wake() {
        win.mode = "idle";
        decideTimer.restart();
    }

    // ── Walking ──────────────────────────────────────────────────────────────
    Timer {
        id: walkTimer
        interval: 66
        repeat: true
        running: win.walking
        onTriggered: {
            const s = Anim.walkStep({ x: win.walkX, dir: win.dir },
                                    { mode: win.mode, targetX: win.targetX,
                                      minX: win.minX, maxX: win.maxX,
                                      speed: win.speed, dt: 0.066 });
            win.walkX = s.x;
            win.dir = s.dir;
            win.arrived = s.arrived;
            if (!s.arrived)
                return;
            if (win.mode === "flee") {
                win.jump();
                win.mode = "idle";
            } else {
                win.mode = "idle";
            }
            decideTimer.restart();
        }
    }

    // Where to go next, or how long to stand still: a calm rhythm.
    Timer {
        id: decideTimer
        repeat: true
        running: win.moving
        onTriggered: {
            if (win.mode === "celebrate")
                return;
            if (win.mode === "walk") {
                win.mode = "idle";
                interval = 2200 + Math.random() * 4200;
                return;
            }
            const next = Anim.nextWanderTarget(win.walkX, win.dir, win.minX, win.maxX);
            win.targetX = next.x;
            win.dir = next.dir;
            win.mode = "walk";
            interval = 4500 + Math.random() * 4500;
        }
    }

    Timer {
        id: celebrateTimer
        interval: 2600
        onTriggered: win.wake()
    }

    // ── Pointer: poke, carry, drop ───────────────────────────────────────────
    Item {
        id: pointer
        anchors.fill: parent

        TapHandler {
            acceptedButtons: Qt.LeftButton
            gesturePolicy: TapHandler.WithinBounds
            onTapped: kid.poke()
        }

        DragHandler {
            id: drag
            target: null
            onActiveChanged: {
                win.carried = drag.active;
                if (drag.active) {
                    win.mode = "idle";
                    win.dragStartX = win.walkX;
                    win.dragStartBottom = win.bottomMargin;
                } else {
                    fall.restart();
                }
            }
            onTranslationChanged: {
                if (!drag.active)
                    return;
                win.walkX = Math.max(win.minX, Math.min(win.maxX, win.dragStartX + drag.translation.x));
                win.bottomMargin = Math.max(0, win.dragStartBottom - drag.translation.y);
            }
        }
    }

    property real dragStartX: 0
    property real dragStartBottom: 0

    NumberAnimation {
        id: fall
        target: win
        property: "bottomMargin"
        to: win.panelThickness
        duration: 280
        easing.type: Easing.InQuad
        onFinished: kid.react("annoyed")
    }

    // The idle sheet still breathes through Companion; nothing else runs while
    // the character stands still.
}
