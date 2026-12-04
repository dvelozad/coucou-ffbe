// The chat page's 1.8 calls: ModelsOf, Regenerate, Persona and SetPersona.
// They live here rather than in Daemon.qml so the page owns all of them; the
// object is created by ChatPage and uses Daemon.call(), the same route every
// other chat call takes. Nothing is logged but lengths and error names.
import QtQuick
import "../code/chat.js" as Chat

QtObject {
    id: extras

    property var daemon: null

    signal failed(string where, string name, string message)

    function note(fields) {
        console.warn("COUCOU " + JSON.stringify(fields));
    }

    function call(member, args, ok, where, err) {
        if (extras.daemon === null) {
            extras.failed(where, "Unavailable", "Coucou is not running.");
            return;
        }
        extras.daemon.call("org.coucou.Chat1", member, args || [], ok, function (name, message) {
            extras.note({ ev: "chat_extra_error", where: where, error: String(name || "?") });
            if (err) err(name, message);
            else extras.failed(where, name, message);
        });
    }

    /** The models one provider can run: [{ id, label, current }]. */
    function modelsOf(provider, ok, err) {
        const id = String(provider === undefined || provider === null ? "" : provider);
        if (id === "") {
            if (err) err("Invalid", "No provider was named.");
            else extras.failed("models_of", "Invalid", "No provider was named.");
            return;
        }
        extras.call("ModelsOf", [id], function (json) {
            let list = null;
            try {
                list = JSON.parse(String(json));
            } catch (e) {
                list = null;
            }
            if (!Array.isArray(list)) {
                const said = "Coucou sent a model list this page cannot read.";
                if (err) err("Invalid", said);
                else extras.failed("models_of", "Invalid", said);
                return;
            }
            const rows = list.filter(function (row) {
                return row && typeof row === "object" && typeof row.id === "string" && row.id !== "";
            }).map(function (row) {
                return { id: String(row.id), label: String(row.label || row.id),
                         current: row.current === true };
            });
            extras.note({ ev: "models_of", provider: id, count: rows.length });
            if (ok) ok(rows);
        }, "models_of", err);
    }

    /** Redo the last question; the answer streams as it does for Send. */
    function regenerate(conversation, ok, err) {
        const id = String(conversation === undefined || conversation === null ? "" : conversation);
        extras.call("Regenerate", [id], function (turn) {
            const answer = String(turn === undefined || turn === null ? "" : turn);
            extras.note({ ev: "regenerate", conversationChars: id.length, turn: answer });
            if (ok) ok(answer);
        }, "regenerate", err);
    }

    /** The persona every provider is given, "" when unset. */
    function persona(ok, err) {
        extras.call("Persona", [], function (text) {
            const value = String(text === undefined || text === null ? "" : text);
            extras.note({ ev: "persona", chars: value.length });
            if (ok) ok(value);
        }, "persona", err);
    }

    /** Remember a persona (cleaned and bounded here as the daemon does it). */
    function savePersona(text, ok, err) {
        const clean = Chat.cleanPersona(text);
        extras.call("SetPersona", [clean], function () {
            extras.note({ ev: "persona_saved", chars: clean.length });
            if (ok) ok(clean);
        }, "set_persona", err);
    }
}
