// FFBE sheets, fetched from Mission Control at run time. No art ships with the
// widget; the same two addresses the old widget used are tried in order. A unit
// that cannot be fetched simply has no sprite (the widget stays usable).
import QtQuick
import "../code/anim.js" as Anim

Item {
    id: units
    visible: false

    // Mission Control addresses, tried in order: this machine, then whatever
    // the daemon's settings list (missionControl). No address is built in.
    property var configured: []
    readonly property var bases: ["http://127.0.0.1:8811"].concat(
        (configured || []).filter(b => typeof b === "string" && b !== "http://127.0.0.1:8811"))
    // dir -> { animations, base, name }
    property var art: ({})
    property var asked: ({})
    property int artRevision: 0

    // The dashboard's live party (leader and members), for the companion picker.
    property var party: null
    property bool partyAsked: false

    // Foes and battle grounds for the session strips: a small pool the user's
    // Mission Control serves ({ enemies: [{dir,name,bodyH}], backgrounds: [file] }).
    property var pool: null
    property bool poolAsked: false
    property string poolBase: ""

    function loadPool() {
        if (units.poolAsked)
            return;
        units.poolAsked = true;
        fetchPool(0);
    }
    function fetchPool(index) {
        if (index >= units.bases.length) {
            units.poolAsked = false;
            return;
        }
        const xhr = new XMLHttpRequest();
        xhr.timeout = 4000;
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE)
                return;
            if (xhr.status === 200) {
                try {
                    const data = JSON.parse(xhr.responseText);
                    if (data && Array.isArray(data.enemies)) {
                        units.poolBase = units.bases[index];
                        units.pool = data;
                        return;
                    }
                } catch (e) {
                    // Try the next address.
                }
            }
            units.fetchPool(index + 1);
        };
        xhr.ontimeout = function () { units.fetchPool(index + 1); };
        xhr.onerror = function () { units.fetchPool(index + 1); };
        xhr.open("GET", units.bases[index] + "/static/enemies/coucou-pool.json");
        xhr.send();
    }
    function backgroundUrl(file) {
        return units.poolBase !== "" && file ? units.poolBase + "/static/ffbe/battle-bg/" + encodeURIComponent(file) : "";
    }
    /** A foe's sheets (native-size strips: idle and atk). */
    function enemyFor(dir) {
        return units.unitFor("enemy:" + String(dir || ""));
    }

    /** { animations, base, name, sourceHeight } for a unit, loading it if needed; null until it arrives. */
    function unitFor(dir) {
        const key = String(dir || "");
        if (key === "" || key === "enemy:")
            return null;
        if (units.art[key] === undefined) {
            units.load(key);
            return null;
        }
        return units.art[key];
    }

    function animationsFor(dir) {
        return dir !== "" && art[dir] !== undefined ? art[dir].animations : null;
    }

    function sheetBaseFor(dir) {
        return dir !== "" && art[dir] !== undefined ? art[dir].base : "";
    }

    function load(dir) {
        if (dir === undefined || dir === null || dir === "")
            return;
        const key = String(dir);
        if (asked[key] === true)
            return;
        asked[key] = true;
        tryBase(key, 0);
    }

    function keep(dir, sheets, manifest) {
        const next = Object.assign({}, units.art);
        next[dir] = {
            animations: manifest.animations,
            base: sheets,
            name: String(manifest.name || dir),
            // The unit's native height: every unit is drawn at one density, so
            // a tall unit really is taller (Actor.qml).
            sourceHeight: Number(manifest.sourceHeight) || 70,
            // Unit sheets are built to a 240 px body; a foe's are native size.
            sheetBody: dir.indexOf("enemy:") === 0 ? (Number(manifest.sourceHeight) || 70) : 240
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
        const foe = dir.indexOf("enemy:") === 0;
        const sheets = units.bases[index] + (foe ? "/static/enemies/" + encodeURIComponent(dir.slice(6))
                                                 : "/static/companion/" + encodeURIComponent(dir));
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

    /** The party, once, for the companion picker; a failure is not an error. */
    function loadParty() {
        if (units.partyAsked)
            return;
        units.partyAsked = true;
        fetchParty(0);
    }

    function fetchParty(index) {
        if (index >= units.bases.length)
            return;
        const xhr = new XMLHttpRequest();
        xhr.timeout = 4000;
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE)
                return;
            if (xhr.status === 200) {
                try {
                    const data = JSON.parse(xhr.responseText);
                    if (data && Array.isArray(data.members)) {
                        units.party = data;
                        units.partyAsked = false;
                        console.warn("COUCOU " + JSON.stringify({
                            ev: "party", members: data.members.length,
                            choices: Anim.partyChoices(data).length }));
                        return;
                    }
                } catch (e) {
                    // Try the next address.
                }
            }
            units.fetchParty(index + 1);
        };
        xhr.ontimeout = function () { units.fetchParty(index + 1); };
        xhr.onerror = function () { units.fetchParty(index + 1); };
        xhr.open("GET", units.bases[index] + "/api/party");
        xhr.send();
    }

    /** Party members as picker entries ([] until the party arrives). */
    function partyChoices() {
        return Anim.partyChoices(units.party);
    }
}
