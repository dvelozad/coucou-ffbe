// The widget's configuration page: one category, the companion's settings.
// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
import QtQuick
import org.kde.plasma.configuration

ConfigModel {
    ConfigCategory {
        name: i18n("Companion")
        icon: "preferences-desktop-theme"
        source: "config/ConfigCompanion.qml"
    }
    ConfigCategory {
        name: i18n("Appearance")
        icon: "preferences-desktop-color"
        source: "config/ConfigAppearance.qml"
    }
}
