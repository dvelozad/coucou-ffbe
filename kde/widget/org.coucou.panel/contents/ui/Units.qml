// FFBE sheets, fetched from Mission Control at run time. No art ships with the
// widget; the same two addresses the old widget used are tried in order. A unit
// that cannot be fetched simply has no sprite (the widget stays usable).
import QtQuick

Item {
    id: units
    visible: false

    property var bases: ["http://127.0.0.1:8811", "https://bigmsi.tail500ddf.ts.net:8811"]
    // dir -> { animations, base, name }
    property var art: ({})
    property var asked: ({})
    property int artRevision: 0

    function animationsFor(dir) {
        return dir !== "" && art[dir] !== undefined ? art[dir].animations : null;
    }

    function sheetBaseFor(dir) {
        return dir !== "" && art[dir] !== undefined ? art[dir].base : "";
    }

    function load(dir) {
        if (dir === undefined || dir === null || dir === "" || asked[dir] === true)
            return;
        asked[dir] = true;
        tryBase(String(dir), 0);
    }

    function keep(dir, sheets, manifest) {
        const next = Object.assign({}, units.art);
        next[dir] = {
            animations: manifest.animations,
            base: sheets,
            name: String(manifest.name || dir)
        };
        units.art = next;
        units.artRevision += 1;
        // The unit id, never a path or a sheet URL: enough to see that the art
        // arrived in the scenario logs.
        console.warn("COUCOU " + JSON.stringify({ ev: "unit", dir: dir,
                                                   name: next[dir].name }));
    }

    function tryBase(dir, index) {
        if (index >= units.bases.length) {
            delete units.asked[dir];
            return;
        }
        const sheets = units.bases[index] + "/static/companion/" + encodeURIComponent(dir);
        const xhr = new XMLHttpRequest();
        xhr.timeout = 4000;
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE)
                return;
            if (xhr.status === 200) {
                try {
                    const manifest = JSON.parse(xhr.responseText);
                    if (manifest && manifest.animations && manifest.animations.idle) {
                        units.keep(dir, sheets, manifest);
                        return;
                    }
                } catch (e) {
                    // Not a manifest: try the next address.
                }
            }
            units.tryBase(dir, index + 1);
        };
        xhr.ontimeout = function () { units.tryBase(dir, index + 1); };
        xhr.onerror = function () { units.tryBase(dir, index + 1); };
        xhr.open("GET", sheets + "/manifest.json");
        xhr.send();
    }
}
