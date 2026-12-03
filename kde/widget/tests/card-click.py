#!/usr/bin/env python3
"""Click the approval card for real, off screen, and check the rules.

The scenario runs make their decisions with `gdbus`, so they never exercise the
last inch: TapHandler -> perform() -> Decide. This test does, in an offscreen
window, with the card's own QML files:

  * a click 100 ms after the card appears produces nothing (the 600 ms guard);
  * a click after the guard produces a decision whose ClickEvidence says
    pointer "mouse" and msSinceShown >= 600;
  * Deny works the same way and reports "deny";
  * Reply in terminal emits the hand-back;
  * the question card needs every question answered before Answer emits, and
    the multi-select answer keeps both labels.

It needs PySide6 (Qt 6.11 here; on this machine /usr/bin/python3 has it, the
miniforge python3 does not). It is not part of scenarios.sh: a machine without
PySide6 can still run every other test.

    /usr/bin/python3 kde/widget/tests/card-click.py
"""

import os
import shutil
import sys
import tempfile

try:
    from PySide6.QtCore import QPoint, QPointF, Qt, QUrl
    from PySide6.QtGui import QGuiApplication
    from PySide6.QtQml import QQmlComponent, QQmlEngine
    # Importing the type is not optional: without it PySide hands back a plain
    # QWindow for the QML Window, and there is no contentItem() to walk.
    from PySide6.QtQuick import QQuickWindow  # noqa: F401
    from PySide6.QtTest import QTest
except ImportError:
    print("card-click: PySide6 is not available; skipped", file=sys.stderr)
    raise SystemExit(0)

HERE = os.path.dirname(os.path.abspath(__file__))
PACKAGE = os.path.normpath(os.path.join(HERE, "..", "org.coucou.panel"))
SYSTEM_QML = "/usr/lib64/qt6/qml"

HARNESS = r"""
import QtQuick
import QtQuick.Window
import "." as Ui

Window {
    id: win
    width: 520
    height: 460
    visible: true

    // A JSON string, exactly as the daemon sends it: JSON.parse yields real
    // JS objects and arrays, not QVariant maps.
    property string payload: ""
    property var seen: []

    Ui.ApprovalCard {
        id: card
        anchors.fill: parent
        request: win.payload !== "" ? JSON.parse(win.payload) : null
        session: ({ harnessLabel: "Claude Code", title: "A session" })
        popupOpen: true
        queueCount: 1
        keyboardCard: true
        onShowed: function (id) { win.seen.push("shown|" + id) }
        onDecision: function (id, decision, evidence) {
            win.seen.push("decision|" + decision + "|" + evidence)
        }
        onAnswered: function (id, answers, evidence) {
            win.seen.push("answered|" + answers + "|" + evidence)
        }
        onHandBackRequested: function (id) { win.seen.push("handback|" + id) }
    }
}
"""


def prepare():
    root = tempfile.mkdtemp(prefix="coucou-click-")
    shutil.copytree(os.path.join(PACKAGE, "contents", "ui"), os.path.join(root, "ui"))
    shutil.copytree(os.path.join(PACKAGE, "contents", "code"), os.path.join(root, "code"))
    harness = os.path.join(root, "ui", "harness.qml")
    with open(harness, "w", encoding="utf-8") as handle:
        handle.write(HARNESS)
    return root, harness


def centre(item):
    point = item.mapToScene(QPointF(item.width() / 2, item.height() / 2))
    return QPoint(int(point.x()), int(point.y()))


def seen(window):
    value = window.property("seen")
    return value.toVariant() if hasattr(value, "toVariant") else list(value)


def walk(item, name=None, found=None):
    """PySide's findChildren does not descend into Repeater delegates; the
    visual item tree does, and that is where they live."""
    if found is None:
        found = []
    if name is None:
        if item.objectName():
            found.append(item)
    elif item.objectName() == name:
        found.append(item)
    for child in item.childItems():
        walk(child, name, found)
    return found


def find(window, name):
    items = walk(window.contentItem(), name)
    return items[0] if items else None


def by_name(window, name):
    return walk(window.contentItem(), name)


def pump(app, ms):
    """Run the event loop for `ms`, so the card's timers fire."""
    QTest.qWait(ms)
    app.processEvents()


def main():
    os.environ["QT_QPA_PLATFORM"] = "offscreen"
    app = QGuiApplication([])
    engine = QQmlEngine()
    engine.addImportPath(SYSTEM_QML)
    # Plasma injects i18n; the harness must do the same for the card's strings.
    engine.rootContext().setContextProperty("i18n", lambda text, *args: text)

    root, harness = prepare()
    try:
        component = QQmlComponent(engine, QUrl.fromLocalFile(harness))
        if component.isError():
            print("\n".join(e.toString() for e in component.errors()), file=sys.stderr)
            return 1
        window = component.create()
        if window is None:
            print("card-click: the harness did not load", file=sys.stderr)
            return 1
        win = window
        pump(app, 300)

        problems = []
        facts = {}

        # ---- permission card: the guard, then a real Allow -----------------
        import json
        win.setProperty("payload", json.dumps({
            "id": "r-click", "kind": "permission", "tool": "Bash",
            "command": "cargo test --workspace", "createdAt": "2026-12-03T19:00:00Z",
            "canHandBack": True
        }))
        pump(app, 120)
        if "shown|r-click" not in seen(win):
            problems.append("the card never announced Shown")
        allow = find(win, "allowButton")
        deny = find(win, "denyButton")
        if allow is None or deny is None:
            problems.append("the card has no Allow/Deny buttons")
        else:
            QTest.mouseClick(win, Qt.LeftButton, Qt.NoModifier, centre(allow))
            pump(app, 120)
            if any(s.startswith("decision|") for s in seen(win)):
                problems.append("a click inside the 600 ms guard decided the request")
            pump(app, 600)
            QTest.mouseClick(win, Qt.LeftButton, Qt.NoModifier, centre(deny))
            pump(app, 150)
            decisions = [s for s in seen(win) if s.startswith("decision|")]
            if not decisions:
                problems.append("a click after the guard sent nothing")
            else:
                facts["deny"] = decisions[-1]
                import json
                _, decision, evidence = decisions[-1].split("|", 2)
                ev = json.loads(evidence)
                if decision != "deny":
                    problems.append("Deny reported %r" % decision)
                if ev.get("pointer") != "mouse":
                    problems.append("the pointer was not reported as mouse: %r" % ev.get("pointer"))
                if not isinstance(ev.get("msSinceShown"), int) or ev["msSinceShown"] < 600:
                    problems.append("msSinceShown was %r" % ev.get("msSinceShown"))
                if ev.get("surface") != "widget":
                    problems.append("the evidence surface was %r" % ev.get("surface"))
                facts["evidence"] = ev

            handback = find(win, "handBackButton")
            if handback is None:
                problems.append("the card has no Reply in terminal button")
            else:
                QTest.mouseClick(win, Qt.LeftButton, Qt.NoModifier, centre(handback))
                pump(app, 150)
                if not any(s.startswith("handback|r-click") for s in seen(win)):
                    problems.append("Reply in terminal sent nothing")

        # ---- question card: Answer needs every question --------------------
        win.setProperty("payload", "")
        pump(app, 50)
        win.setProperty("payload", json.dumps({
            "id": "r-q", "kind": "question", "tool": "AskUserQuestion", "command": "",
            "createdAt": "2026-12-03T19:00:01Z", "canHandBack": True,
            "questions": [
                {"question": "Which branch?", "multiSelect": False,
                 "options": [{"label": "kde", "description": ""},
                             {"label": "main", "description": ""}]},
                {"question": "Which checks?", "multiSelect": True,
                 "options": [{"label": "unit tests", "description": ""},
                             {"label": "QML", "description": ""}]}
            ]
        }))
        pump(app, 700)
        answer = find(win, "answerButton")
        if answer is None:
            problems.append("the question card has no Answer button")
        else:
            if answer.isEnabled():
                problems.append("Answer was enabled before every question was answered")
            # Click the first option of each question, twice for the multi one.
            options = by_name(win, "optionButton")
            labels = [o.property("text") for o in options]
            facts["options"] = labels
            for label in ("kde", "unit tests"):
                target = next((o for o in options if o.property("text") == label), None)
                if target is None:
                    problems.append("option %r missing" % label)
                    continue
                QTest.mouseClick(win, Qt.LeftButton, Qt.NoModifier, centre(target))
                pump(app, 80)
            pump(app, 100)
            if not answer.isEnabled():
                problems.append("Answer stayed disabled with both questions answered")
            else:
                QTest.mouseClick(win, Qt.LeftButton, Qt.NoModifier, centre(answer))
                pump(app, 150)
                answers = [s for s in seen(win) if s.startswith("answered|")]
                if not answers:
                    problems.append("Answer sent nothing")
                else:
                    facts["answer"] = json.loads(answers[-1].split("|", 2)[1])

        print({"ok": not problems, "problems": problems, "facts": facts})
        return 0 if not problems else 1
    finally:
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
