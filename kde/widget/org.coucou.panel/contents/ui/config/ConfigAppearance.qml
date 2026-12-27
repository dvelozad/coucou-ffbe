// Appearance: how a session's conversation is drawn, the way a terminal's
// profile sets it. A colour scheme, the two fonts, the size, the line spacing,
// and how much of a tool's result shows. The sample under the form is drawn by
// the same code as the session page.
// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui
import "../../code/palettes.js" as Palettes
import "../../code/markdown.js" as Md

KCM.SimpleKCM {
    id: page

    property string cfg_palette: "system"
    property string cfg_textFont: ""
    property string cfg_monoFont: ""
    property alias cfg_textSize: sizeBox.value
    property alias cfg_lineSpacing: lineBox.value
    property alias cfg_toolLines: toolBox.value
    property string cfg_openAs: "drawer"
    property string cfg_drawerSide: "left"
    property string cfg_spaceFold: "open"
    property alias cfg_autoHeight: autoBox.checked
    property alias cfg_dropStrip: stripBox.checked
    property alias cfg_popupOpacity: popupSlider.value
    property alias cfg_groundOpacity: groundSlider.value

    readonly property var families: [i18n("The desktop's font")].concat(Qt.fontFamilies())
    readonly property var paletteModel: Palettes.NAMES.map(row => ({ value: row[0], label: row[1] }))

    function indexOf(list, value, key) {
        for (let i = 0; i < list.length; i++)
            if ((key ? list[i][key] : list[i]) === value)
                return i;
        return 0;
    }

    Ui.Look {
        id: looks
        palette: page.cfg_palette
        textFont: page.cfg_textFont
        monoFont: page.cfg_monoFont
        textSize: page.cfg_textSize
        lineSpacing: page.cfg_lineSpacing
        groundOpacity: page.cfg_groundOpacity
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.FormLayout {
            Layout.fillWidth: true

            Controls.ComboBox {
                Kirigami.FormData.label: i18n("Colour scheme:")
                model: page.paletteModel
                textRole: "label"
                valueRole: "value"
                Component.onCompleted: currentIndex = page.indexOf(page.paletteModel, page.cfg_palette, "value")
                onActivated: page.cfg_palette = String(currentValue)
            }
            Controls.ComboBox {
                Kirigami.FormData.label: i18n("Text font:")
                model: page.families
                Component.onCompleted: currentIndex = page.cfg_textFont === "" ? 0 : page.indexOf(page.families, page.cfg_textFont)
                onActivated: page.cfg_textFont = currentIndex === 0 ? "" : String(currentText)
            }
            Controls.ComboBox {
                Kirigami.FormData.label: i18n("Code font:")
                model: page.families
                Component.onCompleted: currentIndex = page.cfg_monoFont === "" ? 0 : page.indexOf(page.families, page.cfg_monoFont)
                onActivated: page.cfg_monoFont = currentIndex === 0 ? "" : String(currentText)
            }
            Controls.SpinBox {
                id: sizeBox
                Kirigami.FormData.label: i18n("Text size:")
                from: 0; to: 28
                textFromValue: function (value) { return value === 0 ? i18n("Automatic") : i18n("%1 px", value) }
                valueFromText: function (text) { const n = parseInt(text, 10); return isNaN(n) ? 0 : n }
                onValueModified: if (value > 0 && value < 9) value = 9
            }
            Controls.SpinBox {
                id: lineBox
                Kirigami.FormData.label: i18n("Line spacing:")
                from: 100; to: 180; stepSize: 5
                textFromValue: function (value) { return i18n("%1 %", value) }
                valueFromText: function (text) { const n = parseInt(text, 10); return isNaN(n) ? 130 : n }
            }
            Controls.SpinBox {
                id: toolBox
                Kirigami.FormData.label: i18n("Lines of a tool's result:")
                from: 0; to: 3
            }

            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18n("Dashboard")
            }
            Controls.ComboBox {
                id: openBox
                Kirigami.FormData.label: i18n("Open the dashboard:")
                readonly property var choices: [
                    { value: "drawer", label: i18n("As a drawer on a screen edge") },
                    { value: "popup", label: i18n("As a popup under the panel") }
                ]
                model: choices
                textRole: "label"
                valueRole: "value"
                Component.onCompleted: currentIndex = page.indexOf(choices, page.cfg_openAs, "value")
                onActivated: page.cfg_openAs = String(currentValue)
            }
            Controls.ComboBox {
                id: sideBox
                Kirigami.FormData.label: i18n("Drawer side:")
                enabled: page.cfg_openAs !== "popup"
                readonly property var choices: [
                    { value: "left", label: i18n("Left") },
                    { value: "right", label: i18n("Right") }
                ]
                model: choices
                textRole: "label"
                valueRole: "value"
                Component.onCompleted: currentIndex = page.indexOf(choices, page.cfg_drawerSide, "value")
                onActivated: page.cfg_drawerSide = String(currentValue)
            }
            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                text: i18n("To open it by pushing the pointer against a screen edge, choose an edge for “Coucou Dashboard” in System Settings, Screen Edges. Drag the drawer's inner edge to set its width.")
                wrapMode: Text.Wrap
                opacity: 0.7
            }
            Controls.Button {
                text: i18n("Screen Edges…")
                onClicked: Qt.openUrlExternally("systemsettings://kcm_kwinscreenedges")
            }
            Controls.ComboBox {
                id: foldBox
                Kirigami.FormData.label: i18n("Spaces start:")
                readonly property var choices: [
                    { value: "open", label: i18n("Open") },
                    { value: "folded", label: i18n("Folded") },
                    { value: "active", label: i18n("Open only where something is happening") }
                ]
                model: choices
                textRole: "label"
                valueRole: "value"
                Component.onCompleted: currentIndex = page.indexOf(choices, page.cfg_spaceFold, "value")
                onActivated: page.cfg_spaceFold = String(currentValue)
            }

            Controls.CheckBox {
                id: stripBox
                Kirigami.FormData.label: i18n("Dropping files:")
                text: i18n("Wide drop strip across the middle of the panel")
            }
            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                text: i18n("Drag a file up to the top of the screen, around the middle: the strip lights and the Drop page opens.")
                wrapMode: Text.Wrap
                opacity: 0.7
            }
            Controls.CheckBox {
                id: autoBox
                enabled: page.cfg_openAs === "popup"
                Kirigami.FormData.label: i18n("Popup height:")
                text: i18n("As tall as the page needs")
            }

            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18n("Transparency and blur")
            }
            RowLayout {
                Kirigami.FormData.label: i18n("Popup background:")
                Controls.Slider { id: popupSlider; from: 0; to: 100; stepSize: 5; Layout.preferredWidth: Kirigami.Units.gridUnit * 12 }
                Controls.Label { text: i18n("%1 %", popupSlider.value) }
            }
            RowLayout {
                Kirigami.FormData.label: i18n("Conversation ground:")
                Controls.Slider { id: groundSlider; from: 0; to: 100; stepSize: 5; Layout.preferredWidth: Kirigami.Units.gridUnit * 12 }
                Controls.Label { text: i18n("%1 %", groundSlider.value) }
            }
            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                text: i18n("100 % is opaque. The drawer always has the Plasma style's own background; this slider is for the popup. What shows through the popup is blurred by the desktop's own Blur effect; its strength is set for all windows in Desktop Effects. The conversation ground applies to a colour scheme other than “Follow the desktop”.")
                wrapMode: Text.Wrap
                opacity: 0.7
            }
            Controls.Button {
                text: i18n("Desktop Effects…")
                icon.name: "preferences-desktop-effects"
                onClicked: Qt.openUrlExternally("systemsettings://kcm_kwin_effects")
            }
        }

        // The sample.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: sample.implicitHeight + Kirigami.Units.largeSpacing * 2
            radius: 6
            color: looks.look.framed ? Qt.alpha(looks.look.bg, looks.look.groundAlpha) : Kirigami.Theme.backgroundColor
            border.width: 1
            border.color: Qt.alpha(Kirigami.Theme.textColor, 0.15)

            ColumnLayout {
                id: sample
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing

                Text {
                    Layout.fillWidth: true
                    text: "❯  " + i18n("Plot the density profile and tell me what you see")
                    color: looks.look.text
                    font.family: looks.look.font
                    font.pixelSize: looks.look.size
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }
                Text {
                    Layout.fillWidth: true
                    textFormat: Text.StyledText
                    text: "<font color=\"" + looks.look.ok + "\">●</font> <b>Bash</b><font color=\"" + looks.look.dim + "\">(python plot_density.py --run 14)</font>"
                    color: looks.look.text
                    font.family: looks.look.mono
                    font.pixelSize: looks.look.monoSize
                }
                Text {
                    Layout.fillWidth: true
                    visible: page.cfg_toolLines > 0
                    text: "  ⎿  wrote fig_density.png"
                    color: looks.look.dim
                    font.family: looks.look.mono
                    font.pixelSize: looks.look.monoSize
                }
                Text {
                    Layout.fillWidth: true
                    textFormat: Text.RichText
                    wrapMode: Text.Wrap
                    color: looks.look.text
                    font.family: looks.look.font
                    font.pixelSize: looks.look.size
                    text: Md.render("The profile is **flat** in the atomistic region, within *1 %*.\n\n1. Main figure: `fig_density.png`\n   - the dip sits at the interface\n   - the reservoir is unchanged\n2. Next: a longer run\n\n```python\nfor run in runs:  # every finished run\n    rho = load(run, \"density\") * 1.05\n```", looks.look, null)
                }
            }
        }
    }
}
