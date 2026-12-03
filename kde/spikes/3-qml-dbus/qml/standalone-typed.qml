// Same client in typed-update mode (applies ChangedTyped instead of Changed).
import QtQuick
import QtQuick.Window
import "../org.coucou.spike3/contents/ui"

Window {
    width: 620
    height: 800
    visible: true
    title: "Coucou spike 3 (typed)"

    DbLive {
        anchors.fill: parent
        applyMode: "typed"
    }
}
