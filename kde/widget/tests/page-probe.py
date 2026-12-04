#!/usr/bin/python3
"""A scratch-copy probe for the widget's pages and actions.

plasmawindowed always opens on Home and the test harness may not inject clicks
into the user's session, so the delivered widget has no way to open Chat, Drop
or Voice by itself. This script copies the package to a temporary directory,
changes the startup page there, optionally runs one JavaScript snippet in a
Timer, installs the copy into a throwaway HOME and runs it against a mock
scenario on the private bus. The repository package is never modified.

    dbus-run-session -- /usr/bin/python3 page-probe.py --page chat --scenario chat
    dbus-run-session -- /usr/bin/python3 page-probe.py --page drop --scenario storage \
        --js 'root.addDroppedFiles(["/tmp/a.png"]); root.page = "drop"'

It prints the QML warnings it saw and the COUCOU notes, and exits 1 if a QML
error was logged.
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
MOCK = os.path.join(ROOT, "kde", "mock", "coucoud-mock.py")
PACKAGE = os.path.join(ROOT, "kde", "widget", "org.coucou.panel")
PYTHON = "/usr/bin/python3"

QML_ERROR = re.compile(
    r"(TypeError|ReferenceError|SyntaxError|RangeError|is not defined|"
    r"Cannot assign to non-existent property|Unable to assign|"
    r"Could not find property|Cannot read property|"
    r"qrc:/[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error|Warning)|"
    r"file:///[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error))")
BINDING_LOOP = re.compile(r"Binding loop")


def which_wayland():
    runtime = os.environ.get("XDG_RUNTIME_DIR") or "/run/user/%d" % os.getuid()
    display = os.environ.get("WAYLAND_DISPLAY")
    if display and os.path.exists(os.path.join(runtime, display)):
        return runtime, display
    names = sorted(n for n in os.listdir(runtime) if n.startswith("wayland-")
                   and not n.endswith(".lock"))
    if names:
        return runtime, names[0]
    raise SystemExit("no Wayland display")


def patch_package(package, page, probes):
    main = os.path.join(package, "contents", "ui", "main.qml")
    with open(main, encoding="utf-8") as handle:
        text = handle.read()
    if page:
        text = text.replace('property string page: "home"',
                            'property string page: %s' % json.dumps(page), 1)
    for at, js in probes:
        insertion = ("\n    // scratch probe (page-probe.py): never in the repository package\n"
                     "    Timer {\n        interval: %d\n        running: true\n"
                     "        onTriggered: { %s }\n    }\n" % (int(at * 1000), js))
        at_end = text.rstrip().rfind("}")
        text = text[:at_end] + insertion + text[at_end:]
    with open(main, "w", encoding="utf-8") as handle:
        handle.write(text)


def degraded_mock(out):
    """Copy the mock into a temp tree that serves contract 1.0 only.

    The three 1.1 XML files are left out of the introspection node, so GDBus
    answers UnknownInterface for Chat1, Storage1 and Voice1 exactly as the
    contract says a daemon that does not have them yet does. The mock finds its
    fixture and the contract XML relative to itself, so the copy keeps the same
    layout (kde/mock beside kde/dbus) and the three files are omitted.
    """
    import re as _re
    mock_dir = os.path.join(out, "kde", "mock")
    dbus_dir = os.path.join(out, "kde", "dbus")
    os.makedirs(os.path.join(mock_dir, "fixtures"), exist_ok=True)
    os.makedirs(dbus_dir, exist_ok=True)
    with open(MOCK, encoding="utf-8") as handle:
        source = handle.read()
    source = _re.sub(r"wanted = \{[^}]*\}",
                     'wanted = {"org.coucou.Daemon1", "org.coucou.Sessions1",\n'
                     '              "org.coucou.Approvals1", "org.coucou.Harnesses1"}',
                     source, count=1)
    source = source.replace(
        'names = sorted(n for n in os.listdir(directory) if n.endswith(".xml"))',
        'names = sorted(n for n in os.listdir(directory) if n.endswith(".xml") '
        'and n not in ("org.coucou.Chat1.xml", "org.coucou.Storage1.xml", '
        '"org.coucou.Voice1.xml"))')
    path = os.path.join(mock_dir, "coucoud-mock.py")
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(source)
    shutil.copyfile(os.path.join(os.path.dirname(MOCK), "fixtures", "default.json"),
                    os.path.join(mock_dir, "fixtures", "default.json"))
    for name in os.listdir(os.path.join(ROOT, "kde", "dbus")):
        if name.endswith(".xml"):
            shutil.copyfile(os.path.join(ROOT, "kde", "dbus", name),
                            os.path.join(dbus_dir, name))
    return path


class Probe:
    def __init__(self, args):
        self.args = args
        self.out = os.path.abspath(args.out)
        os.makedirs(self.out, exist_ok=True)
        self.home = tempfile.mkdtemp(prefix="coucou-probe-", dir=self.out)
        runtime, display = which_wayland()
        self.env = dict(os.environ)
        self.env.update({
            "HOME": self.home,
            "XDG_CONFIG_HOME": os.path.join(self.home, "config"),
            "XDG_DATA_HOME": os.path.join(self.home, "share"),
            "XDG_CACHE_HOME": os.path.join(self.home, "cache"),
            "XDG_STATE_HOME": os.path.join(self.home, "state"),
            "XDG_RUNTIME_DIR": runtime,
            "WAYLAND_DISPLAY": display,
            "QT_QPA_PLATFORM": "wayland",
            "QT_FORCE_STDERR_LOGGING": "1",
        })
        for key in ("config", "share", "cache", "state"):
            os.makedirs(os.path.join(self.home, key), exist_ok=True)
        if not self.env.get("DBUS_SESSION_BUS_ADDRESS"):
            raise SystemExit("no DBUS_SESSION_BUS_ADDRESS: run under dbus-run-session")
        self.package = os.path.join(self.out, "pkg")
        shutil.rmtree(self.package, ignore_errors=True)
        shutil.copytree(PACKAGE, self.package)
        probes = []
        if args.js:
            probes.append((args.at, args.js))
        if args.js2:
            probes.append((args.at2, args.js2))
        if args.js3:
            probes.append((args.at3, args.js3))
        patch_package(self.package, args.page, probes)
        self.mock_path = MOCK
        if args.degrade:
            self.mock_path = degraded_mock(self.out)
        self.mock_log = os.path.join(self.out, "mock.log")
        self.viewer_log = os.path.join(self.out, "viewer.log")
        self.processes = []

    def run(self):
        handle = open(self.mock_log, "w", encoding="utf-8")
        extra = ["--fixture", self.args.fixture] if self.args.fixture else []
        mock = subprocess.Popen([PYTHON, self.mock_path, "--scenario", self.args.scenario,
                                 "--request-after", "6"] + extra,
                                env=self.env, stdout=subprocess.DEVNULL,
                                stderr=handle, text=True)
        self.processes.append(mock)
        time.sleep(0.6)
        install = subprocess.run(
            ["kpackagetool6", "--type", "Plasma/Applet", "--install", self.package],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        if install.returncode != 0:
            raise SystemExit("install failed: %s" % install.stdout.strip())
        viewer_out = open(self.viewer_log, "w", encoding="utf-8")
        viewer = subprocess.Popen(["plasmawindowed", "org.coucou.panel"], env=self.env,
                                  stdout=subprocess.DEVNULL, stderr=viewer_out, text=True)
        self.processes.append(viewer)
        try:
            viewer.wait(timeout=self.args.seconds)
        except subprocess.TimeoutExpired:
            viewer.send_signal(signal.SIGTERM)
            try:
                viewer.wait(timeout=5)
            except subprocess.TimeoutExpired:
                viewer.kill()
        time.sleep(0.5)
        subprocess.run(["kpackagetool6", "--type", "Plasma/Applet", "--remove",
                        "org.coucou.panel"], env=self.env,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return self.report()

    def report(self):
        notes = []
        errors = []
        try:
            with open(self.viewer_log, encoding="utf-8", errors="replace") as handle:
                for line in handle:
                    line = line.rstrip("\n")
                    if line.startswith("qml: COUCOU "):
                        try:
                            notes.append(json.loads(line[len("qml: COUCOU "):]))
                        except ValueError:
                            pass
                    elif QML_ERROR.search(line) or BINDING_LOOP.search(line):
                        errors.append(line.strip()[:220])
        except OSError:
            pass
        calls = []
        try:
            with open(self.mock_log, encoding="utf-8", errors="replace") as handle:
                for line in handle:
                    if line.startswith("MOCK "):
                        try:
                            event = json.loads(line[5:])
                        except ValueError:
                            continue
                        if event.get("ev") == "call":
                            calls.append("%s.%s" % (event.get("iface"), event.get("method")))
        except OSError:
            pass
        return {
            "ok": not errors,
            "qmlErrors": errors,
            "notes": notes,
            "calls": calls,
            "logs": {"viewer": self.viewer_log, "mock": self.mock_log},
        }

    def stop(self):
        for process in reversed(self.processes):
            if process.poll() is None:
                try:
                    process.send_signal(signal.SIGTERM)
                    process.wait(timeout=3)
                except (subprocess.TimeoutExpired, OSError):
                    process.kill()
        shutil.rmtree(self.home, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--page", default="", help="startup page (home, chat, drop, voice)")
    parser.add_argument("--scenario", default="none")
    parser.add_argument("--seconds", type=float, default=12)
    parser.add_argument("--at", type=float, default=3.0,
                        help="delay before --js runs")
    parser.add_argument("--js", default="", help="JavaScript run once in a scratch copy")
    parser.add_argument("--js2", default="", help="a second JavaScript snippet")
    parser.add_argument("--at2", type=float, default=6.0, help="delay before --js2")
    parser.add_argument("--js3", default="", help="a third JavaScript snippet")
    parser.add_argument("--at3", type=float, default=9.0, help="delay before --js3")
    parser.add_argument("--fixture", default="", help="mock fixture (default: the repository one)")
    parser.add_argument("--degrade", action="store_true",
                        help="serve contract 1.0 only (the 1.1 interfaces answer UnknownInterface)")
    parser.add_argument("--out", default=os.path.join("/tmp", "opencode", "coucou-page-probe"))
    args = parser.parse_args()
    probe = Probe(args)
    try:
        result = probe.run()
    finally:
        probe.stop()
    print(json.dumps(result, indent=1, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
