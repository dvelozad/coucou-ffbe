// Companion settings: which unit, how much motion, and whether it walks on the
// desktop. The choice is kept in the widget's config and also sent to the daemon
// (SetSettings) when it accepts it.
// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui

KCM.SimpleKCM {
    id: page

    property string cfg_companion: "mog"
    property string cfg_animation: "full"
    property alias cfg_desktopCompanion: desktopBox.checked

    Ui.Units {
        id: units
        Component.onCompleted: units.loadParty()
    }

    // Party members are added when Mission Control answers; the three fixed
    // choices always exist.
    readonly property var companionModel: {
        const fixed = [
            { value: "mog", label: i18n("Mog (the default)") },
            { value: "moogle", label: i18n("Classic Moogle") },
            { value: "leader", label: i18n("Mission Control leader") }
        ];
        return fixed.concat(units.partyChoices());
    }

    function indexOfValue(model, value) {
        for (let i = 0; i < model.length; i++)
            if (model[i].value === value)
                return i;
        return 0;
    }

    Kirigami.FormLayout {
        Controls.ComboBox {
            id: companionBox
            Kirigami.FormData.label: i18n("Companion:")
            model: page.companionModel
            textRole: "label"
            valueRole: "value"
            Component.onCompleted: currentIndex = page.indexOfValue(page.companionModel, page.cfg_companion)
            // The party can arrive after the page opened: keep the user's pick.
            onModelChanged: currentIndex = page.indexOfValue(page.companionModel, page.cfg_companion)
            onActivated: page.cfg_companion = String(currentValue)
        }
        Controls.Label {
            text: i18n("Sessions keep their own unit; this is the one in the panel and on the desktop.")
            opacity: 0.7
            wrapMode: Text.Wrap
            Layout.maximumWidth: Kirigami.Units.gridUnit * 22
        }

        Controls.ComboBox {
            id: levelBox
            Kirigami.FormData.label: i18n("Animation:")
            textRole: "label"
            valueRole: "value"
            model: [
                { value: "full", label: i18n("Full") },
                { value: "calm", label: i18n("Calm") },
                { value: "off", label: i18n("Off") }
            ]
            Component.onCompleted: currentIndex = page.indexOfValue(model, page.cfg_animation)
            onActivated: page.cfg_animation = String(currentValue)
        }

        Controls.CheckBox {
            id: desktopBox
            text: i18n("Walk on the desktop")
            Kirigami.FormData.label: i18n("Desktop:")
        }
    }
}
