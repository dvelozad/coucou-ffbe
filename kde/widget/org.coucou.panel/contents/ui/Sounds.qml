// The original Coucou sounds, played for a request, a finish, an error and a
// send. The files were copied to ~/.local/share/coucou-lab/sounds by the old
// widget; Daemon.qml resolves which exist, and the mute toggle is the widget's
// own config (a fresh widget starts silent).
import QtQuick
import QtMultimedia

Item {
    id: sounds

    property var paths: ({})
    property bool muted: true
    property real volume: 0.8

    function url(name) {
        const file = paths[name];
        return file === undefined ? "" : "file://" + String(file);
    }

    function play(kind) {
        if (muted)
            return;
        const effect = kind === "request" ? requestSound
                     : kind === "done" ? doneSound
                     : kind === "error" ? errorSound
                     : kind === "send" ? sendSound : null;
        if (effect && effect.source.toString() !== "")
            effect.play();
    }

    SoundEffect {
        id: requestSound
        source: sounds.url("approval")
        volume: sounds.volume
    }
    SoundEffect {
        id: doneSound
        source: sounds.url("finish")
        volume: sounds.volume
    }
    SoundEffect {
        id: errorSound
        source: sounds.url("error")
        volume: sounds.volume
    }
    SoundEffect {
        id: sendSound
        source: sounds.url("send")
        volume: sounds.volume
    }
}
