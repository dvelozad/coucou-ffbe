// A session row's own unit. It animates only while that session is working or
// blocked (the idle sheet of a dozen rows would be a lot of timers for no
// information), and a session that finishes plays its win sheet exactly once.
import QtQuick
import "../code/anim.js" as Anim

Item {
    id: row

    property var session: null
    property var units: null
    property string unitDir: ""
    property string level: "full"
    property bool playing: true

    readonly property string state_: session ? String(session.state || "idle") : "idle"
    readonly property string playback: Anim.sessionPlayback(state_)
    readonly property var art: units && unitDir !== "" ? units.art[unitDir] : undefined
    readonly property bool ready: sprite.ready

    // Tracked per delegate, so reuse by the ListView does not replay a win for
    // another session that was already done.
    property string lastId: ""
    property string lastState: ""
    property bool winActive: false

    implicitWidth: sprite.implicitWidth

    function sync() {
        const id = session ? String(session.id || "") : "";
        const state = session ? String(session.state || "idle") : "";
        if (id !== lastId) {
            lastId = id;
            lastState = state;
            winActive = false;
            return;
        }
        if (state === "done" && lastState !== "done") {
            sprite.playOnce("win");
            winActive = true;
        } else if (state !== "done") {
            sprite.stopOnce();
            winActive = false;
        }
        lastState = state;
    }

    onSessionChanged: sync()

    // Which rows animate (`loop`), which held still (`still`) and which played
    // their win once (`win`): enough to check the rule in a scenario log, with
    // no title, command or path.
    onPlaybackChanged: console.warn("COUCOU " + JSON.stringify({
        ev: "session_anim", state: state_, playback: playback }))

    Component.onCompleted: {
        if (unitDir !== "" && units)
            units.load(unitDir);
        console.warn("COUCOU " + JSON.stringify({ ev: "session_anim", state: state_,
                                                   playback: playback }));
    }
    onUnitDirChanged: if (unitDir !== "" && units) units.load(unitDir)

    LeaderSprite {
        id: sprite
        anchors.fill: parent
        iconFit: true
        animations: row.art ? row.art.animations : null
        sheetBase: row.art ? row.art.base : ""
        // A done session holds its last win frame; the win is played once, not
        // looped.
        state_: row.playback === "win" ? "idle" : row.state_
        playing: row.playing && Anim.animates(row.level)
                 && (row.playback === "loop" || row.winActive)
        speed: row.level === "calm" ? 1.6 : 1
        onOnceFinished: row.winActive = false
    }
}
