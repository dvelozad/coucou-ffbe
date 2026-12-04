// Allow rules: what "Always allow…" on an approval card remembered, and the
// one place where a rule is forgotten. A rule allows exactly one agent, tool,
// command and folder without a card, even when the popup is closed, so the
// page says that plainly and removing one takes a second click.
// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui
import "../../code/approvals.js" as Approvals

KCM.SimpleKCM {
    id: page

    property var rules: bus.rules
    property string noticeText: ""
    property string noticeKind: "info"
    property bool working: false
    // The rule whose Remove button was clicked once: the second click removes.
    property string confirming: ""

    function showNotice(text, kind) {
        page.noticeText = String(text === undefined || text === null ? "" : text);
        page.noticeKind = String(kind || "info");
    }

    function whenText(iso) {
        return Approvals.ruleWhen(iso, Date.now());
    }

    function askRemove(id) {
        page.confirming = String(id === undefined || id === null ? "" : id);
    }

    function cancelRemove() {
        page.confirming = "";
    }

    function removeRule(id) {
        if (page.working || String(id) === "")
            return;
        page.working = true;
        page.noticeText = "";
        bus.remove(id, function (removed) {
            page.working = false;
            page.confirming = "";
            if (removed) {
                page.showNotice(i18n("The rule was removed. That command asks again."), "info");
            } else {
                page.showNotice(i18n("Coucou could not remove that rule. The rules file may be read-only."), "error");
            }
        }, function (name, message) {
            page.working = false;
            page.confirming = "";
            page.showNotice(Approvals.failureText(name, message), "error");
        });
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Ui.Notice {
            Layout.fillWidth: true
            visible: page.noticeText !== ""
            kind: page.noticeKind
            text: page.noticeText
        }

        Controls.Label {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 46
            wrapMode: Text.Wrap
            opacity: 0.75
            text: i18n("A rule was made by an “Always allow…” click. It lets exactly one agent run one tool with one command in one folder, without a card, even when the popup is closed. Removing it makes the next matching request ask again.")
        }

        Ui.Notice {
            Layout.fillWidth: true
            visible: !bus.available
            kind: "warning"
            text: i18n("Coucou is not running, so the allow rules cannot be read. Start Coucou and open this page again.")
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: bus.available && bus.loading
            opacity: 0.7
            text: i18n("Reading the allow rules…")
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: bus.available && !bus.loading && page.rules.length === 0
            wrapMode: Text.Wrap
            opacity: 0.7
            text: i18n("No allow rules yet. “Always allow…” on an approval card adds one, and it is listed here so it can be removed.")
        }

        Repeater {
            model: page.rules

            delegate: Kirigami.FormLayout {
                id: row
                required property var modelData

                Layout.fillWidth: true

                Kirigami.Separator {
                    Kirigami.FormData.isSection: true
                    Kirigami.FormData.label: String(row.modelData.harness || "") !== ""
                        ? String(row.modelData.harness) : i18n("An unknown agent")
                }

                Controls.Label {
                    Kirigami.FormData.label: i18n("Tool:")
                    text: String(row.modelData.tool || "")
                    font.family: "monospace"
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Allows:")
                    text: i18n("“%1”", String(row.modelData.match || ""))
                    font.family: "monospace"
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 34
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Folder:")
                    text: String(row.modelData.cwd || "")
                    font.family: "monospace"
                    opacity: 0.8
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 34
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Made:")
                    text: page.whenText(row.modelData.createdAt)
                }
                RowLayout {
                    Kirigami.FormData.label: i18n("Actions:")
                    spacing: Kirigami.Units.smallSpacing

                    Controls.Button {
                        visible: page.confirming !== String(row.modelData.id)
                        enabled: !page.working
                        text: i18n("Remove…")
                        icon.name: "edit-delete"
                        onClicked: page.askRemove(String(row.modelData.id))
                    }
                    Controls.Button {
                        visible: page.confirming === String(row.modelData.id)
                        enabled: !page.working
                        text: i18n("Remove")
                        icon.name: "edit-delete"
                        onClicked: page.removeRule(String(row.modelData.id))
                    }
                    Controls.Button {
                        visible: page.confirming === String(row.modelData.id)
                        enabled: !page.working
                        text: i18n("Cancel")
                        onClicked: page.cancelRemove()
                    }
                }
            }
        }
    }

    RulesBus {
        id: bus
    }

    Connections {
        target: bus
        function onFailed(where, name, message) {
            if (where === "rules")
                page.showNotice(Approvals.failureText(name, message), "error");
        }
    }
}
