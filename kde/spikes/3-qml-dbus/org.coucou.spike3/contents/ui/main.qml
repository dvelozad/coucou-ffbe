// Plasma wrapper: the spike's logic and UI live in DbLive.qml so the same file
// can also be loaded by /usr/lib64/qt6/bin/qml.
import QtQuick
import org.kde.plasma.plasmoid

PlasmoidItem {
    id: root

    preferredRepresentation: fullRepresentation

    fullRepresentation: DbLive {
        implicitWidth: 560
        implicitHeight: 760
    }
}
