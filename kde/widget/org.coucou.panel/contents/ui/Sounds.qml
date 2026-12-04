// The original Coucou sounds, played for a request, a finish, an error, a send
// and a poke. The files were copied to ~/.local/share/coucou-lab/sounds by the
// old widget; Daemon.qml resolves which exist, and the mute toggle is the
// widget's own config (a fresh widget starts silent).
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

    function effectFor(kind) {
        if (kind === "request" || kind === "approval") return approvalSound;
        if (kind === "done" || kind === "finish") return finishSound;
        if (kind === "error") return errorSound;
        if (kind === "send") return sendSound;
        if (kind === "slap" || kind === "poke") return slapSound;
        if (kind === "dizzy") return dizzySound;
        if (kind === "love") return loveSound;
        if (kind === "greet" || kind === "greeting") return greetSound;
        if (kind === "gulp") return gulpSound;
        if (kind === "annoyed") return annoyedSound;
        if (kind === "sleep") return sleepSound;
        return null;
    }

    function play(kind) {
        if (muted)
            return;
        const effect = effectFor(String(kind));
        if (effect && effect.source.toString() !== "")
            effect.play();
    }

    SoundEffect {
        id: approvalSound
        source: sounds.url("approval")
        volume: sounds.volume
    }
    SoundEffect {
        id: finishSound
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
    SoundEffect {
        id: slapSound
        source: sounds.url("slap")
        volume: sounds.volume
    }
    SoundEffect {
        id: dizzySound
        source: sounds.url("dizzy")
        volume: sounds.volume
    }
    SoundEffect {
        id: loveSound
        source: sounds.url("love")
        volume: sounds.volume
    }
    SoundEffect {
        id: greetSound
        source: sounds.url("greet")
        volume: sounds.volume
    }
    SoundEffect {
        id: gulpSound
        source: sounds.url("gulp")
        volume: sounds.volume
    }
    SoundEffect {
        id: annoyedSound
        source: sounds.url("annoyed")
        volume: sounds.volume
    }
    SoundEffect {
        id: sleepSound
        source: sounds.url("sleep")
        volume: sounds.volume
    }
}
