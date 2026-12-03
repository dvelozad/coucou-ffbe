// The same client, loaded outside Plasma by the plain Qt QML runtime.
import QtQuick
import QtQuick.Window
import "../org.coucou.spike3/contents/ui"

Window {
    width: 620
    height: 800
    visible: true
    title: "Coucou spike 3 (standalone)"

    DbLive {
        anchors.fill: parent
    }
}
