#!/usr/bin/python3
"""A measured run of the widget's animations against the mock.

Run it inside a private bus (as kde/widget/tests/scenarios.sh does):

    XDG_RUNTIME_DIR=... WAYLAND_DISPLAY=... \
      dbus-run-session -- /usr/bin/python3 kde/widget/tests/companion-run.py \
        --desktop --animation full --seconds 20

It installs the package into a throwaway HOME, writes the widget config there,
starts the mock (scenario `none`: nothing happens, so the figure is the idle
cost), starts plasmawindowed, lets it settle, then samples the process's CPU
from /proc/<pid>/stat. It never touches the user's panel, never restarts
plasmashell and never claims org.coucou.Daemon outside the private bus.

Prints one JSON object; `ok` is false when a QML error was logged or the
desktop window never appeared.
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
    r"Property value set multiple times|Cannot assign|"
    r"qrc:/[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error|Warning)|"
    r"file:///[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error))")


def which_wayland():
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    display = os.environ.get("WAYLAND_DISPLAY")
    runtime = runtime or "/run/user/%d" % os.getuid()
    if display and os.path.exists(os.path.join(runtime, display)):
        return runtime, display
    try:
        names = sorted(n for n in os.listdir(runtime) if n.startswith("wayland-")
                       and not n.endswith(".lock"))
    except OSError:
        names = []
    if names:
        return runtime, names[0]
    raise SystemExit("no Wayland display: set WAYLAND_DISPLAY and XDG_RUNTIME_DIR")


def read_notes(path):
    notes = []
    try:
        with open(path, encoding="utf-8", errors="replace") as handle:
            for line in handle:
                line = line.strip()
                if not line.startswith("qml: COUCOU "):
                    continue
                try:
                    notes.append(json.loads(line[len("qml: COUCOU "):]))
                except ValueError:
                    continue
    except OSError:
        pass
    return notes


def write_config(home, companion, animation, desktop, geometry="500,500"):
    """plasmawindowed keeps its applet configuration here (no user paths)."""
    config = os.path.join(home, "config")
    os.makedirs(config, exist_ok=True)
    path = os.path.join(config, "plasmawindowedrc")
    x, y, w, h = [int(v) for v in geometry.split(",")]
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("[Applets][4]\nimmutability=1\nplugin=org.coucou.panel\n\n")
        handle.write("[Applets][4][Configuration]\n")
        handle.write("geometry=%d,%d,%d,%d\n\n" % (x, y, w, h))
        handle.write("[Applets][4][Configuration][General]\n")
        handle.write("companion=%s\n" % companion)
        handle.write("animation=%s\n" % animation)
        handle.write("desktopCompanion=%s\n" % ("true" if desktop else "false"))
        handle.write("muted=true\npinned=false\n")


def cpu_seconds(pid):
    """utime + stime of one process, in seconds."""
    try:
        with open("/proc/%d/stat" % pid, encoding="utf-8") as handle:
            fields = handle.read().split()
    except OSError:
        return None
    ticks = int(fields[13]) + int(fields[14])
    return ticks / float(os.sysconf("SC_CLK_TCK"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--companion", default="mog")
    parser.add_argument("--animation", default="full", choices=["full", "calm", "off"])
    parser.add_argument("--desktop", action="store_true")
    parser.add_argument("--seconds", type=int, default=20, help="CPU sampling window")
    parser.add_argument("--settle", type=int, default=6)
    parser.add_argument("--package", default=PACKAGE,
                        help="the applet package to install (a scratch copy for A/B runs)")
    parser.add_argument("--fixture", default=None, help="a mock fixture path")
    parser.add_argument("--idle", action="store_true",
                        help="derive an all-idle fixture from the default one, so "
                             "\"nothing is happening\" is true")
    parser.add_argument("--scenario", default="none", help="mock scenario")
    parser.add_argument("--request-after", type=int, default=None)
    parser.add_argument("--expires", type=int, default=40,
                        help="request lifetime with --request-after")
    parser.add_argument("--screensaver-lock", type=int, default=None,
                        help="start the fake ScreenSaver and lock after N s")
    parser.add_argument("--trace", action="store_true", help="per-interval CPU in the output")
    parser.add_argument("--geometry", default="500,500",
                        help="the plasmawindowed window: x,y,w,h; a panel-sized "
                             "figure is closer to the real cost")
    parser.add_argument("--out", default="/tmp/opencode/coucou-companion-run")
    args = parser.parse_args()

    os.makedirs(args.out, exist_ok=True)
    home = tempfile.mkdtemp(prefix="coucou-companion-", dir=args.out)
    runtime, display = which_wayland()
    env = dict(os.environ)
    env.update({
        "HOME": home,
        "XDG_CONFIG_HOME": os.path.join(home, "config"),
        "XDG_DATA_HOME": os.path.join(home, "share"),
        "XDG_CACHE_HOME": os.path.join(home, "cache"),
        "XDG_STATE_HOME": os.path.join(home, "state"),
        "XDG_RUNTIME_DIR": runtime,
        "WAYLAND_DISPLAY": display,
        "QT_QPA_PLATFORM": "wayland",
        "QT_FORCE_STDERR_LOGGING": "1",
    })
    for key in ("config", "share", "cache", "state"):
        os.makedirs(os.path.join(home, key), exist_ok=True)
    if not env.get("DBUS_SESSION_BUS_ADDRESS"):
        raise SystemExit("no DBUS_SESSION_BUS_ADDRESS: run under dbus-run-session")

    tag = "%s-%s%s" % (args.companion, args.animation, "-desktop" if args.desktop else "")
    mock_log = os.path.join(args.out, tag + "-mock.log")
    viewer_log = os.path.join(args.out, tag + "-viewer.log")
    facts = {"companion": args.companion, "animation": args.animation,
             "desktop": args.desktop, "seconds": args.seconds,
             "geometry": args.geometry}
    problems = []
    mock = viewer = saver = None
    try:
        fixture = args.fixture
        if args.idle:
            import copy
            with open(os.path.join(ROOT, "kde", "mock", "fixtures", "default.json"),
                      encoding="utf-8") as handle:
                data = json.load(handle)
            for session in data.get("snapshot", {}).get("sessions", []):
                if session.get("state") in ("working", "blocked", "error", "done"):
                    session["state"] = "idle"
                    session["seen"] = True
            data.setdefault("snapshot", {})["pending"] = []
            fixture = os.path.join(args.out, "fixture-idle-%s.json" % tag)
            with open(fixture, "w", encoding="utf-8") as handle:
                json.dump(data, handle)
        write_config(home, args.companion, args.animation, args.desktop, args.geometry)
        installed = subprocess.run(
            ["kpackagetool6", "--type", "Plasma/Applet", "--install", args.package],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        if installed.returncode != 0:
            raise SystemExit("kpackagetool6 install failed: %s" % installed.stdout.strip())

        with open(mock_log, "w", encoding="utf-8") as handle:
            mock_args = [PYTHON, MOCK, "--scenario", args.scenario]
            if fixture:
                mock_args += ["--fixture", fixture]
            if args.request_after is not None:
                mock_args += ["--request-after", str(args.request_after),
                              "--request-every", "60", "--expires", str(args.expires)]
            mock = subprocess.Popen(mock_args, env=env, stdout=subprocess.DEVNULL,
                                    stderr=handle, text=True)
        time.sleep(0.6)

        saver = None
        if args.screensaver_lock is not None:
            saver = subprocess.Popen(
                [PYTHON, os.path.join(HERE, "fake-screensaver.py"),
                 "--lock-after", str(args.screensaver_lock)],
                env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
            time.sleep(0.3)

        with open(viewer_log, "w", encoding="utf-8") as handle:
            viewer = subprocess.Popen(["plasmawindowed", "org.coucou.panel"], env=env,
                                      stdout=subprocess.DEVNULL, stderr=handle, text=True)

        # Wait for the widget to be up (and the desktop window, when asked for).
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            notes = read_notes(viewer_log)
            started = any(n.get("ev") == "widget_start" for n in notes)
            desktop = any(n.get("ev") == "desktop" for n in notes)
            if started and (desktop or not args.desktop):
                break
            if viewer.poll() is not None:
                break
            time.sleep(0.2)
        time.sleep(args.settle)

        samples = []
        start = time.monotonic()
        first = None
        while True:
            now = time.monotonic()
            if now - start >= args.seconds:
                break
            seconds = cpu_seconds(viewer.pid)
            if seconds is None:
                break
            if first is None:
                first = seconds
            samples.append((int(time.time() * 1000), seconds))
            time.sleep(0.2)

        last = samples[-1][1] if samples else None
        notes = read_notes(viewer_log)
        facts["notes"] = {name: sum(1 for n in notes if n.get("ev") == name)
                          for name in sorted({n.get("ev") for n in notes if n.get("ev")})}
        facts["qmlErrors"] = sorted({line.strip() for line in
                                     open(viewer_log, encoding="utf-8", errors="replace")
                                     if QML_ERROR.search(line)})[:5]
        if facts["qmlErrors"]:
            problems.append("QML errors")
        facts["desktopWindow"] = any(n.get("ev") == "desktop" for n in notes)
        if args.desktop and not facts["desktopWindow"]:
            problems.append("the desktop companion never appeared")

        if first is not None and last is not None and samples:
            wall = (samples[-1][0] - samples[0][0])
            cpu = last - first
            facts["cpuMs"] = round(cpu * 1000)
            facts["wallSeconds"] = round(wall / 1000, 2)
            facts["cpuPercent"] = round(cpu / (wall / 1000.0) * 100, 3) if wall else None

            # Split by the desktop companion's own mode notes, when it has any.
            per = {"walking": [], "idle": []}
            for i in range(1, len(samples)):
                t0, c0 = samples[i - 1]
                t1, c1 = samples[i]
                last_mode = None
                last_ms = -1
                for note in notes:
                    if note.get("ev") != "desktop":
                        continue
                    ms = int(note.get("ms") or 0)
                    if ms <= t0 and ms >= last_ms:
                        last_ms = ms
                        last_mode = note.get("mode")
                if last_mode in ("walk", "flee", "celebrate"):
                    per["walking"].append(c1 - c0)
                elif last_mode == "idle":
                    per["idle"].append(c1 - c0)
            for name, values in per.items():
                if values:
                    seconds = sum(values)
                    facts["cpuPercent_" + name] = round(
                        seconds / (0.2 * len(values)) * 100, 3)
            if args.trace:
                series = []
                for i in range(1, len(samples)):
                    series.append(round((samples[i][1] - samples[i - 1][1]) / 0.2 * 100, 2))
                facts["cpuSeries"] = series
            facts["modes"] = {}
            for note in notes:
                if note.get("ev") == "desktop":
                    mode = str(note.get("mode"))
                    facts["modes"][mode] = facts["modes"].get(mode, 0) + 1
        else:
            problems.append("no CPU sample")

        return {"ok": not problems, "problems": problems, "facts": facts,
                "logs": {"mock": mock_log, "viewer": viewer_log}}
    finally:
        for process in (viewer, mock, saver):
            if process is None or process.poll() is not None:
                continue
            try:
                process.send_signal(signal.SIGTERM)
                process.wait(timeout=5)
            except (subprocess.TimeoutExpired, OSError):
                try:
                    process.kill()
                except OSError:
                    pass
        shutil.rmtree(home, ignore_errors=True)


if __name__ == "__main__":
    result = main()
    print(json.dumps(result, indent=1))
    sys.exit(0 if result["ok"] else 1)
