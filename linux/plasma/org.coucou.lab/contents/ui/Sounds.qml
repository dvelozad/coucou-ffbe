// The original Coucou's sounds. They are its author's artwork, so no copy ships
// in this package: install.sh copies them from the repository to
// ~/.local/share/coucou-lab/sounds on this machine. A missing file is silence.

import QtQuick
import QtCore
import QtMultimedia
import "../code/lab.js" as Lab

Item {
    id: sounds
    property bool enabled_: true
    readonly property string folder: StandardPaths.writableLocation(StandardPaths.GenericDataLocation) + "/coucou-lab/sounds"
    property var effects: ({})

    Component {
        id: effect
        SoundEffect { volume: 0.12 }
    }

    function play(event) {
        const name = Lab.MOOD_SOUNDS[event];
        if (!sounds.enabled_ || !name) return;
        let e = sounds.effects[name];
        if (!e) {
            e = effect.createObject(sounds, { source: sounds.folder + "/" + name + ".wav" });
            sounds.effects[name] = e;
        }
        e.play();
    }
}
