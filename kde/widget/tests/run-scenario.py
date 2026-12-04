#!/usr/bin/python3
"""One scripted run of the widget against one mock scenario.

Run it inside a private bus (kde/widget/tests/scenarios.sh does that with
dbus-run-session): the mock claims org.coucou.Daemon there, never on the user's
session bus. The widget is installed into a throwaway HOME, so the user's
.config and .local are never written.

Decisions never come from the widget: after the widget has registered its
presenter and called Shown, this script calls Decide or Answer with gdbus, using
the presenter token the mock logged, and checks that the card closes on the
Resolved the mock emits. The widget has no test switch: the only path to a
decision is ApprovalCard's real click handler.

    dbus-run-session -- /usr/bin/python3 run-scenario.py --scenario approval

Prints a JSON result and exits 1 if an assertion fails. Logs stay in --out.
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
GDBUS = "/usr/bin/gdbus"
PYTHON = "/usr/bin/python3"

SERVICE = "org.coucou.Daemon"
OBJECT = "/org/coucou/Daemon"

# What a QML runtime says when something is wrong; our own COUCOU lines are
# JSON notes and are parsed separately.
QML_ERROR = re.compile(
    r"(TypeError|ReferenceError|SyntaxError|RangeError|is not defined|"
    r"Cannot assign to non-existent property|Unable to assign|"
    r"Could not find property|Cannot read property|"
    r"qrc:/[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error|Warning)|"
    r"file:///[^ ]*\.qml:[0-9]+:[0-9]+: (?:Error|error))")
BINDING_LOOP = re.compile(r"Binding loop")

SCENARIO_SECONDS = {"calm": 12, "busy": 12, "approval": 16, "question": 14,
                    "burst": 12, "restart": 15,
                    "chat": 16, "storage": 16, "voice": 16}


def which_wayland():
    display = os.environ.get("WAYLAND_DISPLAY")
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    if display and runtime and os.path.exists(os.path.join(runtime, display)):
        return runtime, display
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


def read_json_lines(path, prefix):
    out = []
    try:
        with open(path, encoding="utf-8", errors="replace") as handle:
            for line in handle:
                line = line.strip()
                if not line.startswith(prefix):
                    continue
                try:
                    out.append(json.loads(line[len(prefix):]))
                except ValueError:
                    continue
    except OSError:
        pass
    return out


class Runner:
    def __init__(self, scenario, seconds, out, queue=False):
        self.scenario = scenario
        self.seconds = seconds
        self.out = out
        self.queue = queue
        self.home = tempfile.mkdtemp(prefix="coucou-widget-", dir=out)
        tag = scenario + ("-queue" if queue else "")
        self.mock_log = os.path.join(out, "%s-mock.log" % tag)
        self.viewer_log = os.path.join(out, "%s-viewer.log" % tag)
        self.mock = None
        self.viewer = None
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
        # A private bus advertises its address here; there must be one.
        if not self.env.get("DBUS_SESSION_BUS_ADDRESS"):
            raise SystemExit("no DBUS_SESSION_BUS_ADDRESS: run under dbus-run-session")

    # -- lifecycle ---------------------------------------------------------
    def install(self):
        result = subprocess.run(
            ["kpackagetool6", "--type", "Plasma/Applet", "--install", PACKAGE],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        if result.returncode != 0:
            raise SystemExit("kpackagetool6 install failed: %s" % result.stdout.strip())

    def start_mock(self):
        args = [PYTHON, MOCK, "--scenario", self.scenario]
        if self.scenario in ("approval", "question"):
            # The widget needs ~2 s to start and register; a request before that
            # is handed back to the terminal by design.
            every = "9" if self.queue else "60"
            args += ["--request-after", "5", "--request-every", every, "--expires", "40"]
        handle = open(self.mock_log, "w", encoding="utf-8")
        self.mock = subprocess.Popen(args, env=self.env, stdout=subprocess.DEVNULL,
                                     stderr=handle, text=True)
        self.wait_for(lambda: read_json_lines(self.mock_log, "MOCK "), 10,
                      "the mock did not start")

    def start_viewer(self):
        handle = open(self.viewer_log, "w", encoding="utf-8")
        self.viewer = subprocess.Popen(
            ["plasmawindowed", "org.coucou.panel"], env=self.env,
            stdout=subprocess.DEVNULL, stderr=handle, text=True)

    def stop(self):
        for process in (self.viewer, self.mock):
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
        shutil.rmtree(self.home, ignore_errors=True)

    # -- logs --------------------------------------------------------------
    def mock_events(self):
        return read_json_lines(self.mock_log, "MOCK ")

    def notes(self):
        return read_json_lines(self.viewer_log, "qml: COUCOU ")

    def calls(self, method=None, iface=None):
        out = []
        for event in self.mock_events():
            if event.get("ev") != "call":
                continue
            if method is not None and event.get("method") != method:
                continue
            if iface is not None and event.get("iface") != iface:
                continue
            out.append(event)
        return out

    def wait_for(self, predicate, timeout, message):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            value = predicate()
            if value:
                return value
            time.sleep(0.05)
        raise SystemExit("timeout: %s" % message)

    def wait_note(self, name, timeout, message):
        return self.wait_for(
            lambda: next((n for n in self.notes() if n.get("ev") == name), None),
            timeout, message)

    # -- driving -----------------------------------------------------------
    def presenter_token(self):
        for event in reversed(self.calls("Heartbeat")):
            token = (event.get("args") or {}).get("token")
            if token:
                return token
        return None

    def decide(self, token, request_id, decision):
        evidence = json.dumps({"surface": "test", "pointer": "mouse",
                               "msSinceShown": 900, "x": 10, "y": 20})
        result = subprocess.run(
            [GDBUS, "call", "--session", "--dest", SERVICE, "--object-path", OBJECT,
             "--method", "org.coucou.Approvals1.Decide",
             token, request_id, decision, evidence],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        return result.returncode == 0, result.stdout.strip()

    def pending(self):
        """The queue, read through the contract (Gio parses the reply)."""
        try:
            from gi.repository import Gio
        except ImportError:
            return []
        try:
            bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
            reply = bus.call_sync(SERVICE, OBJECT, "org.coucou.Approvals1", "Pending",
                                  None, None, Gio.DBusCallFlags.NONE, 5000, None)
            text = reply.unpack()[0]
            value = json.loads(text)
        except Exception:
            return []
        return value if isinstance(value, list) else []

    def answer(self, token, request_id):
        requests = self.pending()
        if not requests:
            return False, "no pending request to answer"
        answers = {}
        for question in requests[0].get("questions") or []:
            options = question.get("options") or []
            if not question.get("question") or not options:
                return False, "question without options"
            answers[question["question"]] = options[0]["label"]
        evidence = json.dumps({"surface": "test", "pointer": "mouse",
                               "msSinceShown": 900, "x": 10, "y": 20})
        result = subprocess.run(
            [GDBUS, "call", "--session", "--dest", SERVICE, "--object-path", OBJECT,
             "--method", "org.coucou.Approvals1.Answer",
             token, request_id, json.dumps(answers), evidence],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        return result.returncode == 0, result.stdout.strip()

    # -- several pending requests -----------------------------------------
    def run_queue(self, problems, facts):
        """Two requests at once: both cards must say Shown, neither may fall
        back to the terminal, and answering one leaves the other on screen."""
        first = self.wait_note("requested", 10, "no first request")
        second = self.wait_for(
            lambda: next((n for n in self.notes() if n.get("ev") == "requested"
                          and n.get("id") != first["id"]), None),
            12, "no second request")
        facts["requests"] = [first["id"], second["id"]]

        shown = {}
        for wanted in (first["id"], second["id"]):
            event = self.wait_for(
                lambda: next((n for n in self.notes() if n.get("ev") == "shown"
                              and n.get("id") == wanted), None), 3,
                "no Shown for %s" % wanted)
            shown[wanted] = event.get("ms")
            if event.get("ms") is None or event["ms"] >= 800:
                problems.append("Shown for %s took %s ms" % (wanted, event.get("ms")))
        facts["shownMs"] = shown

        terminal = [n for n in self.notes() if n.get("ev") == "resolved"
                    and n.get("outcome") == "terminal"]
        if terminal:
            problems.append("a queued request fell back to the terminal: %s"
                            % [n.get("id") for n in terminal])

        self.wait_for(
            lambda: len({n.get("id") for n in self.notes()
                         if n.get("ev") == "card_armed"}) >= 2,
            3, "not every queued card was armed")

        token = self.presenter_token()
        ok, detail = self.decide(token, first["id"], "allow")
        facts["callResult"] = detail
        if not ok:
            problems.append("the outside call failed: %s" % detail)
        resolved = self.wait_note("resolved", 4, "the first request was not resolved")
        if resolved.get("id") != first["id"]:
            problems.append("Resolved for the wrong request")
        both = self.wait_for(
            lambda: next((n for n in self.notes() if n.get("ev") == "cards"
                          and first["id"] in (n.get("ids") or [])
                          and second["id"] in (n.get("ids") or [])), None),
            3, "the two cards were never shown together")
        if both is None:
            problems.append("both cards were never on screen at once")
        self.wait_for(
            lambda: next((n for n in self.notes() if n.get("ev") == "cards"
                          and first["id"] not in (n.get("ids") or [])
                          and second["id"] in (n.get("ids") or [])), None),
            3, "the first card did not close")
        later = [n for n in self.notes() if n.get("ev") == "resolved"
                 and n.get("id") == second["id"]]
        if later:
            problems.append("the second request resolved when the first was answered")
        facts["secondStillPending"] = not later

    # -- the run -----------------------------------------------------------
    def run(self):
        problems = []
        facts = {}
        self.install()
        self.start_mock()
        self.start_viewer()

        self.wait_note("presenter", 10, "the widget never registered a presenter")
        self.wait_note("snapshot", 10, "the widget never applied a snapshot")
        # The first heartbeat carries the token the mock logged.
        self.wait_for(self.presenter_token, 6, "the widget never sent a heartbeat")

        if self.queue and self.scenario == "approval":
            self.run_queue(problems, facts)
        elif self.scenario in ("approval", "question"):
            requested = self.wait_note("requested", 10, "no request arrived")
            request_id = requested["id"]
            shown = self.wait_note("shown", 3, "the card was never marked Shown")
            if shown.get("id") != request_id:
                problems.append("Shown for %s, request was %s" % (shown.get("id"), request_id))
            facts["shownMs"] = shown.get("ms")
            if not isinstance(shown.get("ms"), (int, float)) or shown["ms"] < 0:
                problems.append("no Shown latency was logged")
            elif shown["ms"] >= 800:
                problems.append("Shown took %s ms (contract: under 800)" % shown["ms"])

            self.wait_for(lambda: self.notes() and any(
                n.get("ev") == "card_armed" and n.get("id") == request_id
                for n in self.notes()), 3, "the card never passed its 600 ms guard")

            token = self.presenter_token()
            if not token:
                problems.append("no presenter token in the mock log")
            else:
                if self.scenario == "question":
                    ok, detail = self.answer(token, request_id)
                    facts["decision"] = "answered"
                else:
                    ok, detail = self.decide(token, request_id, "allow")
                    facts["decision"] = "allow"
                facts["callResult"] = detail
                if not ok:
                    problems.append("the outside call failed: %s" % detail)

            resolved = self.wait_note("resolved", 4, "the widget never saw Resolved")
            facts["outcome"] = resolved.get("outcome")
            facts["by"] = resolved.get("by")
            if resolved.get("id") != request_id:
                problems.append("Resolved for another request")
            expected = "answered" if self.scenario == "question" else "allow"
            if resolved.get("outcome") != expected:
                problems.append("Resolved outcome %r, expected %r"
                                % (resolved.get("outcome"), expected))
            if resolved.get("outcome") == "terminal":
                problems.append("the request fell back to the terminal")

            hidden = self.wait_for(
                lambda: next((n for n in self.notes() if n.get("ev") == "cards"
                              and request_id not in (n.get("ids") or [])), None),
                3, "the card did not close after Resolved")
            if hidden is None:
                problems.append("the card stayed in the popup after Resolved")
            facts["cardClosed"] = hidden is not None
        else:
            # Let the scenario run its course (calm/busy/burst/chat/storage/
            # voice/restart).
            time.sleep(max(2, self.seconds - 4))

        if self.scenario == "chat":
            models = [n for n in self.notes() if n.get("ev") == "chat_models"]
            histories = [n for n in self.notes() if n.get("ev") == "chat_history"]
            deltas = [n for n in self.notes() if n.get("ev") == "chat_delta"]
            dones = [n for n in self.notes() if n.get("ev") == "chat_done"]
            facts["chatModels"] = models[-1].get("count") if models else 0
            facts["chatTurns"] = histories[-1].get("turns") if histories else 0
            facts["chatDeltas"] = len(deltas)
            facts["chatDones"] = len(dones)
            if not models:
                problems.append("the widget never read Chat1.Models")
            if not histories:
                problems.append("the widget never read Chat1.History")
            if not deltas:
                problems.append("no chat Delta arrived")
            if not dones:
                problems.append("no chat Done arrived")
            if dones and not (dones[-1].get("chars") or 0) > 0:
                problems.append("the finished answer carried no text")

        if self.scenario == "storage":
            status = [n for n in self.notes() if n.get("ev") == "storage"]
            projects = [n for n in self.notes() if n.get("ev") == "storage_projects"]
            recent = [n for n in self.notes() if n.get("ev") == "storage_recent"]
            progress = [n for n in self.notes() if n.get("ev") == "job_progress"]
            jobs = [n for n in self.notes() if n.get("ev") == "job_done"]
            facts["storageProviders"] = status[-1].get("providers") if status else 0
            facts["storageProjects"] = projects[-1].get("count") if projects else 0
            facts["storageRecent"] = recent[-1].get("count") if recent else 0
            facts["jobProgress"] = len(progress)
            facts["jobDone"] = len(jobs)
            if not status:
                problems.append("the widget never read Storage1.Status")
            if not projects:
                problems.append("the widget never read Storage1.Projects")
            if not recent:
                problems.append("the widget never read Storage1.Recent")
            if not progress:
                problems.append("no Storage1.JobProgress arrived")
            if not jobs:
                problems.append("no Storage1.JobDone arrived")

        if self.scenario == "voice":
            status = [n for n in self.notes() if n.get("ev") == "voice"
                      and "hex" in n]
            history = [n for n in self.notes() if n.get("ev") == "voice_history"]
            meetings = [n for n in self.notes() if n.get("ev") == "voice_meetings"]
            states = [n for n in self.notes() if n.get("ev") == "voice_state"]
            facts["voiceHex"] = status[-1].get("hex") if status else None
            facts["dictations"] = history[-1].get("count") if history else 0
            facts["meetings"] = meetings[-1].get("count") if meetings else 0
            facts["voiceStates"] = sorted({str(n.get("state")) for n in states})
            if not status:
                problems.append("the widget never read Voice1.Status")
            if not history:
                problems.append("the widget never read Voice1.History")
            if not meetings:
                problems.append("the widget never read Voice1.Meetings")
            if "recording" not in facts["voiceStates"]:
                problems.append("no Voice1.StateChanged(recording) arrived")
            if "idle" not in facts["voiceStates"]:
                problems.append("no Voice1.StateChanged(idle) arrived")

        if self.scenario == "restart":
            downs = [n for n in self.notes() if n.get("ev") == "name_down"]
            ups = [n for n in self.notes() if n.get("ev") == "name_up"]
            presenters = [n for n in self.notes() if n.get("ev") == "presenter"]
            snapshots = [n for n in self.notes() if n.get("ev") == "snapshot"]
            facts["nameDown"] = len(downs)
            facts["nameUp"] = len(ups)
            facts["presenters"] = len(presenters)
            facts["snapshots"] = len(snapshots)
            if len(downs) < 1 or len(ups) < 2:
                problems.append("the widget did not see the name leave and return")
            if len(presenters) < 2:
                problems.append("the presenter was not registered again after the restart")
            if len(snapshots) < 2:
                problems.append("no new snapshot after the restart")
            if not any(n.get("ev") == "snapshot" and n.get("reason") == "name-up"
                       for n in snapshots[1:]):
                problems.append("the snapshot after the restart was not taken on name-up")

        # Presenter life: the widget's own heartbeats, and never a gap over 5 s
        # within one token. A gap across a token change is the daemon restarting,
        # not a live presenter going quiet: the old token died with the old daemon.
        heartbeats = [event for event in self.calls("Heartbeat")
                      if (event.get("caller") or {}).get("exe", "").endswith("plasmawindowed")]
        facts["heartbeats"] = len(heartbeats)
        if len(heartbeats) < 2:
            problems.append("fewer than two heartbeats")
        by_token = {}
        for event in heartbeats:
            token = (event.get("args") or {}).get("token")
            moment = event.get("t")
            if token and isinstance(moment, (int, float)):
                by_token.setdefault(token, []).append(moment)
        facts["presenterTokens"] = len(by_token)
        worst = 0.0
        for times in by_token.values():
            times.sort()
            for a, b in zip(times, times[1:]):
                worst = max(worst, b - a)
        facts["maxHeartbeatGap"] = round(worst, 3)
        if worst > 5.0:
            problems.append("heartbeat gap over 5 s within one presenter token")
        if self.scenario == "restart" and len(by_token) < 2:
            problems.append("the token did not change after the restart")

        # Nothing may decide by itself: every Decide/Answer on the bus in this
        # run was sent by this script (gdbus), never by the widget.
        deciders = set()
        for event in self.mock_events():
            if event.get("ev") in ("decide", "answer"):
                deciders.add((event.get("exe") or "?").rsplit("/", 1)[-1])
        facts["deciders"] = sorted(deciders)
        if deciders - {"gdbus"}:
            problems.append("a decision did not come from the outside: %s" % sorted(deciders))

        time.sleep(1.5)  # the last status line and the stop line

        # QML must stay quiet.
        errors = []
        try:
            with open(self.viewer_log, encoding="utf-8", errors="replace") as handle:
                for line in handle:
                    if line.startswith("qml: COUCOU "):
                        continue
                    if QML_ERROR.search(line) or BINDING_LOOP.search(line):
                        errors.append(line.strip()[:200])
        except OSError:
            pass
        facts["qmlErrors"] = len(errors)
        if errors:
            problems.append("QML errors: %s" % errors[:3])

        statuses = [n for n in self.notes() if n.get("ev") == "status"]
        facts["statusLines"] = len(statuses)
        if not statuses:
            problems.append("no status line: the model timer never ran")
        else:
            facts["sessions"] = statuses[-1].get("sessions")

        self.stop()
        return facts, problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", default="approval",
                        choices=["calm", "busy", "approval", "question", "burst", "restart",
                                   "chat", "storage", "voice"])
    parser.add_argument("--seconds", type=float, default=None)
    parser.add_argument("--out", default=os.path.join("/tmp", "opencode", "coucou-widget-tests"))
    parser.add_argument("--queue", action="store_true",
                        help="approval only: two requests at once, queue behaviour")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    seconds = args.seconds if args.seconds is not None else SCENARIO_SECONDS[args.scenario]

    runner = Runner(args.scenario, seconds, args.out, queue=args.queue)
    try:
        facts, problems = runner.run()
    finally:
        runner.stop()
    result = {"scenario": args.scenario + (" (queue)" if args.queue else ""),
              "ok": not problems, "facts": facts,
              "problems": problems, "logs": {"viewer": runner.viewer_log,
                                             "mock": runner.mock_log}}
    print(json.dumps(result, indent=1, sort_keys=True))
    return 0 if not problems else 1


if __name__ == "__main__":
    sys.exit(main())
