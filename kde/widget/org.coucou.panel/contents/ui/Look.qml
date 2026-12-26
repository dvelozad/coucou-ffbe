// How a conversation is drawn: the chosen colour scheme, fonts and sizes
// (code/palettes.js), with the desktop's own colours for "system". One object,
// `look`, shared by the session page and the settings' preview.
import QtQuick
import org.kde.kirigami as Kirigami
import "../code/palettes.js" as Palettes

QtObject {
    id: self
    property string palette: "system"
    property string textFont: ""
    property string monoFont: ""
    property int textSize: 0
    property int lineSpacing: 130
    // How opaque a colour scheme's ground is, in percent.
    property int groundOpacity: 100

    function mix(amount) {
        return String(Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.textColor, amount)));
    }
    readonly property var system: ({
        bg: String(Kirigami.Theme.backgroundColor),
        text: String(Kirigami.Theme.textColor),
        dim: self.mix(0.6),
        user: String(Kirigami.Theme.highlightColor),
        link: String(Kirigami.Theme.linkColor),
        heading: String(Kirigami.Theme.textColor),
        codeBg: self.mix(0.08),
        codeText: String(Kirigami.Theme.textColor),
        ok: String(Kirigami.Theme.positiveTextColor),
        bad: String(Kirigami.Theme.negativeTextColor),
        warn: String(Kirigami.Theme.neutralTextColor),
        kw: String(Kirigami.Theme.linkColor),
        str: String(Kirigami.Theme.positiveTextColor),
        com: self.mix(0.5),
        num: String(Kirigami.Theme.neutralTextColor)
    })
    readonly property var look: Object.assign(Palettes.look(self.system, {
        palette: self.palette, font: self.textFont, mono: self.monoFont,
        size: self.textSize, line: self.lineSpacing,
        fallbackFont: Kirigami.Theme.defaultFont.family, fallbackMono: "monospace",
        fallbackSize: Math.round(Kirigami.Units.gridUnit * 0.76)
    }), { groundAlpha: Math.max(0, Math.min(100, self.groundOpacity)) / 100 })
}
