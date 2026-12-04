// A session in Home's list, in the chosen style: a battle strip, a compact
// one, or a plain line.
pragma ComponentBehavior: Bound

import QtQuick

Loader {
    id: row

    property var session: null
    property var units: null
    property string unitDir: ""
    // battles | compact | lines
    property string style: "battles"
    property string level: "full"
    property bool playing: true
    property bool dimmed: false
    property int order: 0
    property bool instant: false
    property real backdrop: 1

    signal opened()

    sourceComponent: row.style === "lines" ? plainLine : battle

    Component {
        id: battle
        BattleStrip {
            width: row.width
            compact: row.style === "compact"
            session: row.session
            // The space and tab are the headers above; no need to repeat them.
            workspaceLabel: ""
            units: row.units
            unitDir: row.unitDir
            level: row.level
            playing: row.playing
            dimmed: row.dimmed
            order: row.order
            instant: row.instant
            backdrop: row.backdrop
            onOpened: row.opened()
        }
    }
    Component {
        id: plainLine
        SessionLine {
            width: row.width
            session: row.session
            level: row.level
            playing: row.playing
            dimmed: row.dimmed
            onOpened: row.opened()
        }
    }
}
