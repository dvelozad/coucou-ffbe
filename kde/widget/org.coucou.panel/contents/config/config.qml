// The widget's configuration pages: the companion, the appearance, the agents' hooks.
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
    ConfigCategory {
        name: i18n("Agent hooks")
        icon: "preferences-system-network-proxy"
        source: "config/ConfigHooks.qml"
    }
    ConfigCategory {
        name: i18n("Allow rules")
        icon: "object-unlocked"
        source: "config/ConfigRules.qml"
    }
}
