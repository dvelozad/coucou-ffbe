// Hooks: whether Coucou's hook is installed for each agent, and the one place
// where they are installed or removed after reading the exact change. Nothing
// is written until "Write these changes" is clicked on a previewed plan; the
// plan's fingerprint goes with that click, so a file somebody else edited in
// the meantime is refused rather than overwritten.
// i18n is injected by Plasma, so it is not declared in this file.
// qmllint disable unqualified
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui
import "../../code/hooks.js" as Hooks

KCM.SimpleKCM {
    id: page

    property var harnesses: bus.harnesses
    property string noticeText: ""
    property string noticeKind: "info"

    // True while a preview or a write is in flight; every action waits for it.
    property bool working: false
    property var plan: null
    property string planHarness: ""
    property string planTitle: ""
    property bool planInstall: true
    property string planError: ""

    readonly property var planFiles: plan && Array.isArray(plan.files) ? plan.files : []
    readonly property var planKeeps: plan && Array.isArray(plan.keeps) ? plan.keeps : []
    readonly property var planRelay: plan && plan.relay ? plan.relay : null

    function toneColor(tone) {
        if (tone === "ok")
            return Kirigami.Theme.positiveTextColor;
        if (tone === "warning")
            return Kirigami.Theme.neutralTextColor;
        if (tone === "error")
            return Kirigami.Theme.negativeTextColor;
        return Qt.alpha(Kirigami.Theme.textColor, 0.7);
    }

    function diffColors() {
        return {
            add: String(Kirigami.Theme.positiveTextColor),
            remove: String(Kirigami.Theme.negativeTextColor),
            hunk: String(Kirigami.Theme.neutralTextColor),
            context: String(Kirigami.Theme.textColor),
            header: String(Kirigami.Theme.disabledTextColor)
        };
    }

    function harnessFor(id) {
        for (let i = 0; i < page.harnesses.length; ++i) {
            if (String(page.harnesses[i].id) === String(id))
                return page.harnesses[i];
        }
        return null;
    }

    function planTitleFor(id, install) {
        const harness = page.harnessFor(id);
        const label = harness && harness.label ? String(harness.label) : String(id);
        if (!install)
            return i18n("Remove Coucou's hooks from %1", label);
        const state = harness ? String(harness.hooks || "") : "";
        if (state === "installed" || state === "outdated")
            return i18n("Reinstall Coucou's hooks in %1", label);
        return i18n("Install Coucou's hooks in %1", label);
    }

    /** Read the plan for one action; nothing is written until writePlan(). */
    function startPreview(id, install) {
        if (page.working || String(id) === "")
            return;
        page.noticeText = "";
        page.planError = "";
        page.working = true;
        bus.preview(id, install, function (got) {
            page.working = false;
            page.plan = got;
            page.planHarness = String(id);
            page.planInstall = install === true;
            page.planTitle = page.planTitleFor(id, install === true);
            planDialog.open();
        }, function (name, message) {
            page.working = false;
            page.showNotice(Hooks.errorText(name, message), "error");
        });
    }

    /** The only path to ApplyInstall/ApplyRemove: the plan's own fingerprint. */
    function writePlan() {
        if (!page.plan || page.working)
            return;
        const id = page.planHarness;
        const install = page.planInstall;
        const fingerprint = String(page.plan.fingerprint || "");
        page.planError = "";
        page.working = true;
        bus.apply(id, install, fingerprint, function () {
            page.working = false;
            planDialog.close();
            page.plan = null;
            const harness = page.harnessFor(id);
            const label = harness && harness.label ? String(harness.label) : id;
            page.showNotice(install
                ? i18n("Coucou's hooks are installed in %1.", label)
                : i18n("Coucou's hooks are removed from %1.", label), "info");
            bus.reload();
        }, function (name, message) {
            page.working = false;
            if (String(name) === "org.coucou.Error.Stale") {
                // Somebody wrote to the file between the preview and the click.
                // Read the plan again, in place, and say why the diff moved.
                page.planError = Hooks.errorText(name, "");
                bus.preview(id, install, function (got) {
                    page.plan = got;
                    page.planTitle = page.planTitleFor(id, install);
                }, function (again, said) {
                    // The new plan could not be read: no stale fingerprint may
                    // stay on screen for another click.
                    page.plan = null;
                    page.planError = Hooks.errorText(again, said);
                    if (!planDialog.visible)
                        page.showNotice(page.planError, "error");
                });
            } else {
                page.planError = Hooks.errorText(name, message);
            }
            // A sheet closed under a write still leaves the failure readable.
            if (page.planError !== "" && !planDialog.visible)
                page.showNotice(page.planError, "error");
        });
    }

    function showNotice(text, kind) {
        page.noticeText = String(text === undefined || text === null ? "" : text);
        page.noticeKind = String(kind || "info");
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
            text: i18n("Coucou reads each agent's progress from a hook in its own settings. Installing adds only Coucou's entries, after a dated backup, and leaves every other tool's entries as they are. A preview is shown first; nothing is written without clicking “Write these changes”.")
        }

        Ui.Notice {
            Layout.fillWidth: true
            visible: !bus.available
            kind: "warning"
            text: i18n("Coucou is not running, so the agents cannot be read. Start Coucou and open this page again.")
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: bus.available && bus.loading
            opacity: 0.7
            text: i18n("Reading the agents…")
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: bus.available && !bus.loading && page.harnesses.length === 0
            opacity: 0.7
            wrapMode: Text.Wrap
            text: i18n("The agent registry is empty.")
        }

        Repeater {
            model: page.harnesses

            delegate: Kirigami.FormLayout {
                id: row
                required property var modelData

                Layout.fillWidth: true

                Kirigami.Separator {
                    Kirigami.FormData.isSection: true
                    Kirigami.FormData.label: String(row.modelData.label || row.modelData.id || "")
                }

                Controls.Label {
                    Kirigami.FormData.label: i18n("Command:")
                    text: Hooks.commandLabel(row.modelData.installed)
                    opacity: row.modelData.installed === true ? 0.9 : 0.6
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Hooks:")
                    text: Hooks.stateLabel(row.modelData.hooks)
                    color: page.toneColor(Hooks.stateTone(row.modelData.hooks))
                    font.bold: true
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Approvals:")
                    text: Hooks.approvalsLabel(row.modelData.approvals)
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Also in these slots:")
                    visible: Hooks.otherText(row.modelData.otherHooks) !== ""
                    text: Hooks.otherText(row.modelData.otherHooks)
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 30
                }
                Controls.Label {
                    Kirigami.FormData.label: i18n("Config:")
                    text: String(row.modelData.configDir || "")
                    font.family: "monospace"
                    opacity: 0.7
                }
                Controls.Label {
                    visible: String(row.modelData.error || "") !== ""
                    text: String(row.modelData.error || "")
                    color: Kirigami.Theme.negativeTextColor
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 34
                }
                RowLayout {
                    Kirigami.FormData.label: i18n("Actions:")
                    spacing: Kirigami.Units.smallSpacing

                    Controls.Button {
                        visible: Hooks.actions(row.modelData.hooks).install
                        enabled: !page.working
                        text: i18n("Install…")
                        icon.name: "document-import"
                        onClicked: page.startPreview(String(row.modelData.id), true)
                    }
                    Controls.Button {
                        visible: Hooks.actions(row.modelData.hooks).reinstall
                        enabled: !page.working
                        text: i18n("Reinstall…")
                        icon.name: "view-refresh"
                        onClicked: page.startPreview(String(row.modelData.id), true)
                    }
                    Controls.Button {
                        visible: Hooks.actions(row.modelData.hooks).remove
                        enabled: !page.working
                        text: i18n("Remove…")
                        icon.name: "edit-delete"
                        onClicked: page.startPreview(String(row.modelData.id), false)
                    }
                }
            }
        }
    }

    HooksBus {
        id: bus
    }

    Connections {
        target: bus
        function onFailed(where, name, message) {
            if (where === "list")
                page.showNotice(Hooks.errorText(name, message), "error");
        }
    }

    // The preview: the files, their backups, the exact unified diff, and what
    // is kept. The only button that writes is the last one.
    Controls.Dialog {
        id: planDialog
        parent: Controls.Overlay.overlay
        anchors.centerIn: parent
        modal: true
        focus: true
        // Esc cannot drop a sheet while a write is in flight: its error must
        // still have somewhere to be read.
        closePolicy: page.working ? Controls.Popup.NoAutoClose : Controls.Popup.CloseOnEscape
        title: page.planTitle
        width: Math.max(Kirigami.Units.gridUnit * 34,
                        Math.min(Kirigami.Units.gridUnit * 58, parent ? parent.width - Kirigami.Units.gridUnit * 3 : Kirigami.Units.gridUnit * 58))
        standardButtons: Controls.Dialog.NoButton

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.largeSpacing

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: page.planInstall
                    ? i18n("Coucou will add or update its own hook entries. A file that already exists is copied to a dated backup first; other tools' entries are kept exactly as they are.")
                    : i18n("Coucou will remove its own hook entries and nothing else. A file that already exists is copied to a dated backup first.")
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: page.planRelay !== null && String(page.planRelay.path || "") !== ""
                wrapMode: Text.Wrap
                font.family: "monospace"
                opacity: 0.75
                text: i18n("The hooks call: %1", page.planRelay ? String(page.planRelay.path || "") : "")
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: page.planRelay !== null && page.planRelay.exists === false
                wrapMode: Text.Wrap
                color: Kirigami.Theme.negativeTextColor
                text: i18n("That program is not there yet. The hooks will fail until Coucou's relay is installed.")
            }

            Ui.Notice {
                Layout.fillWidth: true
                visible: page.planError !== ""
                kind: "error"
                text: page.planError
            }

            Repeater {
                model: page.planFiles

                delegate: ColumnLayout {
                    id: fileBlock
                    required property var modelData

                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    readonly property var lines: Hooks.splitDiff(fileBlock.modelData.diff)

                    Controls.Label {
                        Layout.fillWidth: true
                        text: i18n("File: %1", String(fileBlock.modelData.path || ""))
                        font.family: "monospace"
                        wrapMode: Text.Wrap
                    }
                    Controls.Label {
                        Layout.fillWidth: true
                        text: fileBlock.modelData.exists === true
                            ? i18n("Backup: %1", String(fileBlock.modelData.backup || ""))
                            : i18n("A new file; there is nothing to back up.")
                        font.family: "monospace"
                        opacity: 0.7
                        wrapMode: Text.Wrap
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.min(
                            Math.max(Kirigami.Units.gridUnit * 8, diffArea.implicitHeight + Kirigami.Units.smallSpacing * 2),
                            Kirigami.Units.gridUnit * 22)
                        radius: Kirigami.Units.smallSpacing
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.06)
                        border.width: 1
                        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.18)
                        clip: true

                        Controls.ScrollView {
                            anchors.fill: parent
                            anchors.margins: 1
                            clip: true

                            Controls.TextArea {
                                id: diffArea
                                readOnly: true
                                selectByMouse: true
                                wrapMode: TextEdit.NoWrap
                                textFormat: TextEdit.RichText
                                text: Hooks.diffHtml(fileBlock.lines, page.diffColors())
                                color: Kirigami.Theme.textColor
                                background: null
                                padding: Kirigami.Units.smallSpacing
                                font.family: "monospace"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                                selectionColor: Kirigami.Theme.highlightColor
                                selectedTextColor: Kirigami.Theme.highlightedTextColor
                            }
                        }
                    }

                    Controls.Label {
                        Layout.fillWidth: true
                        visible: fileBlock.lines.length === 0
                        opacity: 0.7
                        text: i18n("No change in this file.")
                    }
                }
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: page.planKeeps.length > 0
                wrapMode: Text.Wrap
                text: i18n("Kept as they are: %1", page.planKeeps.join(", "))
            }
        }

        footer: Controls.DialogButtonBox {
            Controls.Button {
                text: i18n("Cancel")
                enabled: !page.working
                onClicked: planDialog.close()
            }
            Controls.Button {
                text: i18n("Write these changes")
                enabled: !page.working && page.plan !== null
                onClicked: page.writePlan()
            }
        }

        onClosed: {
            page.plan = null;
            page.planError = "";
        }
    }
}
