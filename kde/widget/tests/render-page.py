#!/usr/bin/python3
"""Draw a piece of the widget off screen, with made-up data, into a PNG.

Nothing is shown on the screen and no daemon is involved: a harness (a small
QML file, see render/home.qml) builds the page with a stand-in for the data
layer, and the picture is what the page would look like in the desktop's own
colours and fonts. It is the way to look at a layout before installing it.

    /usr/bin/python3 kde/widget/tests/render-page.py kde/widget/tests/render/home.qml /tmp/home.png
    /usr/bin/python3 kde/widget/tests/render-page.py <harness.qml> <out.png> [wait-ms] [--wide]

The harness is copied next to a copy of the widget's ui/ and code/ folders, so
it imports the pages with `import "." as Ui`. Its root must be a Window; i18n
and i18np are functions it defines itself (Plasma injects them in real life).

--wide prints every visible item that is wider than the window: the usual sign
of a row that cannot shrink and pushes the page past its edge.

It needs PySide6 (here /usr/bin/python3 has it).
"""

import os
import shutil
import sys
import tempfile

os.environ["QT_QPA_PLATFORM"] = "offscreen"
os.environ.setdefault("QT_QUICK_BACKEND", "software")
# The desktop's colour scheme and fonts, as the real widget gets them.
os.environ.setdefault("QT_QPA_PLATFORMTHEME", "kde")
os.environ.setdefault("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop")

try:
    from PySide6.QtCore import QUrl
    from PySide6.QtQml import QQmlComponent, QQmlEngine
    from PySide6.QtQuick import QQuickWindow  # noqa: F401
    from PySide6.QtTest import QTest
    from PySide6.QtWidgets import QApplication
except ImportError:
    print("render-page: PySide6 is not available", file=sys.stderr)
    raise SystemExit(2)

HERE = os.path.dirname(os.path.abspath(__file__))
PACKAGE = os.path.normpath(os.path.join(HERE, "..", "org.coucou.panel"))


def too_wide(item, limit, depth=0):
    if depth < 9 and item.isVisible() and item.width() > limit + 1:
        print("%s%s %s x=%d width=%d implicit=%d" % (
            "  " * depth, item.metaObject().className(), item.objectName(),
            round(item.x()), round(item.width()), round(item.implicitWidth())))
    for child in item.childItems():
        too_wide(child, limit, depth + 1)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    flags = [a for a in sys.argv[1:] if a.startswith("--")]
    if len(args) < 2:
        print(__doc__)
        return 2
    harness, out = os.path.abspath(args[0]), os.path.abspath(args[1])
    wait = int(args[2]) if len(args) > 2 else 1500

    app = QApplication([])  # noqa: F841
    engine = QQmlEngine()
    engine.addImportPath("/usr/lib64/qt6/qml")
    root = tempfile.mkdtemp(prefix="coucou-render-")
    try:
        shutil.copytree(os.path.join(PACKAGE, "contents", "ui"), os.path.join(root, "ui"))
        shutil.copytree(os.path.join(PACKAGE, "contents", "code"), os.path.join(root, "code"))
        path = os.path.join(root, "ui", "harness.qml")
        shutil.copyfile(harness, path)
        component = QQmlComponent(engine, QUrl.fromLocalFile(path))
        window = component.create()
        if window is None:
            for error in component.errors():
                print(error.toString().replace(root, "<copy>"), file=sys.stderr)
            return 1
        QTest.qWait(wait)
        if "--wide" in flags:
            too_wide(window.contentItem(), window.width())
        image = window.grabWindow()
        image.save(out)
        print("saved %s (%d x %d)" % (out, image.width(), image.height()))
        return 0
    finally:
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
