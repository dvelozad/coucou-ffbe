#!/usr/bin/python3
"""Tests for coucoud-mock.

    dbus-run-session -- /usr/bin/python3 kde/mock/test_mock.py

The bus tests spawn the mock as a child on the private session bus, which is why
the whole file must run under dbus-run-session. The Approvals tests are pure
clock-driven unit tests and can run anywhere; unittest will still print them.
"""

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
import warnings

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

# Python 3.14's asyncio deprecations inside PyGObject are unrelated noise here.
warnings.filterwarnings("ignore", category=DeprecationWarning,
                        message=r".*asyncio.*")

HERE = os.path.dirname(os.path.abspath(__file__))
MOCK = os.path.join(HERE, "coucoud-mock.py")
BUS_NAME = "org.coucou.DaemonMockTest"
OBJECT_PATH = "/org/coucou/Daemon"

REQUIRED_SESSION_KEYS = {
    "id", "machine", "harness", "harnessLabel", "kind", "nativeId", "pane",
    "project", "title", "cwd", "model", "state", "blockedOn", "seen",
    "startedAt", "lastActivity", "steps", "diffs", "usage", "unit", "sources",
}
REQUIRED_MACHINE_KEYS = {
    "id", "label", "reachable", "lastSeen", "remote", "workspaces",
}
REQUIRED_HARNESS_KEYS = {
    "id", "kind", "label", "installed", "hooks", "approvals", "configDir",
    "otherHooks",
}
ALL_STATES = {"idle", "working", "blocked", "done", "error", "gone"}
ALL_HARNESSES = {"claude", "fcc-claude", "codex", "opencode", "agy"}


def load_mock_module():
    spec = importlib.util.spec_from_file_location("coucoud_mock", MOCK)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def pump(seconds):
    """Run the default main context for a while, so signals are dispatched."""
    context = GLib.MainContext.default()
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        while context.pending():
            context.iteration(False)
        time.sleep(0.005)


def wait_until(predicate, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if predicate():
            return True
        pump(0.02)
    return bool(predicate())


def dbus_error_name(exc):
    for word in str(exc).replace(":", " ").split():
        if word.startswith("org.coucou.Error."):
            return word
    return ""


class SignalLog:
    def __init__(self, conn, interface, member):
        self.items = []
        self.times = []
        self._conn = conn
        self._id = conn.signal_subscribe(
            None, interface, member, OBJECT_PATH, None,
            Gio.DBusSignalFlags.NONE, self._on_signal)

    def _on_signal(self, _conn, _sender, _path, _iface, _member, params):
        self.items.append(params.unpack())
        self.times.append(time.monotonic())

    def close(self):
        self._conn.signal_unsubscribe(self._id)


class MockProc:
    """The mock as a child process, plus a synchronous client on the same bus."""

    def __init__(self, *extra):
        if not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
            raise RuntimeError("these tests need dbus-run-session")
        self.logfile = tempfile.NamedTemporaryFile(
            prefix="coucou-mock-", suffix=".log", delete=False)
        self.proc = subprocess.Popen(
            [sys.executable, MOCK, "--name", BUS_NAME] + list(extra),
            stdout=subprocess.DEVNULL, stderr=self.logfile)
        self.conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.wait_name(True, 8.0)

    def tail(self, limit=4000):
        self.logfile.flush()
        try:
            with open(self.logfile.name, encoding="utf-8", errors="replace") as fh:
                return fh.read()[-limit:]
        except OSError:
            return ""

    def name_owner(self):
        try:
            reply = self.conn.call_sync(
                "org.freedesktop.DBus", "/org/freedesktop/DBus",
                "org.freedesktop.DBus", "NameHasOwner",
                GLib.Variant("(s)", (BUS_NAME,)), None,
                Gio.DBusCallFlags.NONE, 1000, None)
            return bool(reply.unpack()[0])
        except GLib.Error:
            return False

    def wait_name(self, present, timeout=8.0):
        if not wait_until(lambda: self.name_owner() == present, timeout):
            raise AssertionError(
                "bus name %s owner=%s, wanted %s\n%s"
                % (BUS_NAME, not present, present, self.tail()))
        return self

    def call(self, interface, member, signature, values):
        reply = self.conn.call_sync(
            BUS_NAME, OBJECT_PATH, interface, member,
            GLib.Variant(signature, values), None,
            Gio.DBusCallFlags.NONE, 5000, None)
        return reply.unpack()

    def json_call(self, interface, member, signature="()", values=()):
        (raw,) = self.call(interface, member, signature, values)
        return json.loads(raw)

    def property(self, interface, name):
        (value,) = self.call("org.freedesktop.DBus.Properties", "Get",
                             "(ss)", (interface, name))
        if isinstance(value, GLib.Variant):
            value = value.unpack()
        return value

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(3)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(3)
        self.logfile.close()


class BusTestCase(unittest.TestCase):
    def setUp(self):
        self.mocks = []
        self.signals = []

    def tearDown(self):
        for signal in self.signals:
            signal.close()
        for mock in self.mocks:
            mock.stop()

    def spawn(self, *args):
        mock = MockProc(*args)
        self.mocks.append(mock)
        return mock

    def subscribe(self, mock, interface, member):
        signal = SignalLog(mock.conn, interface, member)
        self.signals.append(signal)
        return signal

    def assertDbusError(self, name, function, *args):
        with self.assertRaises(GLib.Error) as caught:
            function(*args)
        self.assertEqual(dbus_error_name(caught.exception), name,
                         "wrong error for %s: %s" % (name, caught.exception))


class ContractShapeTest(BusTestCase):
    def test_version_status_and_snapshot(self):
        mock = self.spawn()
        self.assertEqual(mock.property("org.coucou.Daemon1", "ContractVersion"),
                         "1.0")

        status = mock.json_call("org.coucou.Daemon1", "Status")
        self.assertEqual(status["contract"], "1.0")
        self.assertEqual(len(status["herdr"]["machines"]), 3)
        self.assertEqual(status["presenters"], 0)

        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        self.assertEqual(snapshot["contract"], "1.0")
        self.assertIsInstance(snapshot["revision"], int)
        for key in ("machines", "projects", "sessions", "pending"):
            self.assertIsInstance(snapshot[key], list)
        self.assertEqual(snapshot["pending"], [])

        self.assertEqual(len(snapshot["machines"]), 3)
        for machine in snapshot["machines"]:
            self.assertLessEqual(REQUIRED_MACHINE_KEYS, set(machine))
        unreachable = [m for m in snapshot["machines"]
                       if not m["reachable"]]
        self.assertEqual(len(unreachable), 1)
        self.assertTrue(any(m["id"] == "local" and not m["remote"]
                            for m in snapshot["machines"]))
        self.assertTrue(all(m["workspaces"] for m in snapshot["machines"]
                            if m["reachable"]))

        sessions = snapshot["sessions"]
        self.assertGreaterEqual(len(sessions), 8)
        self.assertLessEqual(len(sessions), 12)
        for session in sessions:
            self.assertLessEqual(REQUIRED_SESSION_KEYS, set(session),
                                 "session %s lacks keys" % session.get("id"))
            self.assertTrue(session["id"].startswith(
                "%s/%s/" % (session["machine"], session["harness"])))
        self.assertEqual({s["state"] for s in sessions}, ALL_STATES)
        self.assertTrue(ALL_HARNESSES <= {s["harness"] for s in sessions})
        self.assertTrue(any(s["unit"] == "u206003007" for s in sessions))
        self.assertTrue(any(s["unit"] == "u100008806" for s in sessions))
        self.assertTrue(any(s["steps"] for s in sessions))
        self.assertTrue(any(s["diffs"] for s in sessions))
        self.assertTrue(any(s["usage"] for s in sessions))
        self.assertTrue(any(s["pane"] is None for s in sessions))
        self.assertTrue(any("/pane:" in s["id"] for s in sessions))

    def test_get_read_screen_and_unknown_session(self):
        mock = self.spawn()
        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        first = snapshot["sessions"][0]["id"]
        session = mock.json_call("org.coucou.Sessions1", "Get", "(s)", (first,))
        self.assertEqual(session["id"], first)
        (text,) = mock.call("org.coucou.Sessions1", "ReadScreen", "(su)",
                            (first, 5))
        self.assertIn("mock terminal", text)

        self.assertDbusError("org.coucou.Error.NotFound",
                             mock.json_call, "org.coucou.Sessions1", "Get",
                             "(s)", ("nope/none/0",))

    def test_history_and_mark_seen(self):
        mock = self.spawn()
        page = mock.json_call("org.coucou.Sessions1", "History", "(su)",
                              ("coucou", 10))
        self.assertTrue(page["items"])
        self.assertFalse(page["more"])
        for item in page["items"]:
            self.assertIn("updatedAt", item)
            self.assertIn("resumable", item)

        session_id = mock.json_call(
            "org.coucou.Sessions1", "Snapshot")["sessions"][4]["id"]
        mock.call("org.coucou.Sessions1", "MarkSeen", "(s)", (session_id,))
        session = mock.json_call("org.coucou.Sessions1", "Get", "(s)",
                                 (session_id,))
        self.assertTrue(session["seen"])

    def test_harness_list_and_install_round_trip(self):
        mock = self.spawn()
        harnesses = mock.json_call("org.coucou.Harnesses1", "List")
        self.assertTrue(ALL_HARNESSES <= {h["id"] for h in harnesses})
        for harness in harnesses:
            self.assertLessEqual(REQUIRED_HARNESS_KEYS, set(harness))

        plan = mock.json_call("org.coucou.Harnesses1", "PreviewInstall",
                              "(s)", ("codex",))
        self.assertEqual(plan["harness"], "codex")
        self.assertTrue(plan["fingerprint"].startswith("sha256:"))
        self.assertTrue(plan["files"][0]["diff"].startswith("--- a/"))
        self.assertIn("Orca", " ".join(plan["keeps"]))

        self.assertDbusError(
            "org.coucou.Error.Stale", mock.json_call,
            "org.coucou.Harnesses1", "ApplyInstall", "(ss)",
            ("codex", "sha256:not-the-plan"))
        applied = mock.json_call("org.coucou.Harnesses1", "ApplyInstall",
                                 "(ss)", ("codex", plan["fingerprint"]))
        self.assertEqual(applied["hooks"], "installed")

        harnesses = mock.json_call("org.coucou.Harnesses1", "List")
        self.assertEqual(next(h for h in harnesses if h["id"] == "codex")["hooks"],
                         "installed")

        remove_plan = mock.json_call("org.coucou.Harnesses1", "PreviewRemove",
                                     "(s)", ("codex",))
        removed = mock.json_call("org.coucou.Harnesses1", "ApplyRemove",
                                 "(ss)", ("codex", remove_plan["fingerprint"]))
        self.assertEqual(removed["hooks"], "missing")

    def test_burst_serves_two_hundred_sessions(self):
        mock = self.spawn("--scenario", "burst", "--burst-sessions", "200")
        changed = self.subscribe(mock, "org.coucou.Sessions1", "Changed")
        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        self.assertEqual(len(snapshot["sessions"]), 200)
        self.assertTrue(ALL_STATES & {s["state"] for s in snapshot["sessions"]})
        pump(1.5)
        self.assertGreaterEqual(len(changed.items), 20,
                                "burst should emit about 50 changes/s\n"
                                + mock.tail())
        ids = {s["id"] for s in snapshot["sessions"]}
        for session_id, raw in changed.items:
            payload = json.loads(raw)
            self.assertEqual(payload["id"], session_id)
            self.assertIn(session_id, ids)

    def test_settings_round_trip_and_refusal(self):
        mock = self.spawn()
        settings = mock.json_call("org.coucou.Daemon1", "GetSettings")
        self.assertTrue(settings)
        changed = mock.json_call("org.coucou.Daemon1", "SetSettings", "(s)",
                                 (json.dumps({"sound": True}),))
        self.assertTrue(changed["sound"])
        self.assertDbusError(
            "org.coucou.Error.Invalid", mock.json_call,
            "org.coucou.Daemon1", "SetSettings", "(s)",
            (json.dumps({"notASetting": 1}),))


class ApprovalBusTest(BusTestCase):
    def test_no_presenter_resolves_terminal_within_a_second(self):
        mock = self.spawn("--scenario", "approval", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")

        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        self.assertTrue(wait_until(lambda: resolved.items, 1.0),
                        "no Resolved within 1 s\n" + mock.tail())
        delay = resolved.times[0] - requested.times[0]
        self.assertLess(delay, 1.0)
        self.assertEqual(resolved.items[0][1], "terminal")
        self.assertEqual(resolved.items[0][2], "terminal")
        pending = mock.json_call("org.coucou.Approvals1", "Pending")
        self.assertEqual(pending, [])

    def test_presenter_without_shown_goes_terminal(self):
        mock = self.spawn("--scenario", "approval", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(token)
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        self.assertTrue(wait_until(lambda: resolved.items, 2.0),
                        "no Resolved after a missing Shown\n" + mock.tail())
        self.assertEqual(resolved.items[0][1], "terminal")

    def test_shown_then_decide_guard_and_one_answer(self):
        mock = self.spawn("--scenario", "approval", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        request = json.loads(requested.items[0][0])
        self.assertEqual(request["kind"], "permission")

        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        time.sleep(0.2)
        evidence = json.dumps({"surface": "test-widget", "pointer": "mouse",
                               "msSinceShown": 200, "x": 10, "y": 20})
        (accepted,) = mock.call("org.coucou.Approvals1", "Decide", "(ssss)",
                                (token, request["id"], "allow", evidence))
        self.assertFalse(accepted, "a 200 ms click must be refused")
        pump(0.1)
        self.assertEqual(resolved.items, [], "the guard must not resolve")

        time.sleep(0.45)
        evidence = json.dumps({"surface": "test-widget", "pointer": "mouse",
                               "msSinceShown": 700, "x": 10, "y": 20})
        (accepted,) = mock.call("org.coucou.Approvals1", "Decide", "(ssss)",
                                (token, request["id"], "allow", evidence))
        self.assertTrue(accepted, "a 700 ms click must be accepted")
        self.assertTrue(wait_until(lambda: resolved.items, 1.0),
                        "no Resolved\n" + mock.tail())
        self.assertEqual(resolved.items[0], (request["id"], "allow",
                                             "test-widget"))

        (accepted,) = mock.call("org.coucou.Approvals1", "Decide", "(ssss)",
                                (token, request["id"], "deny", evidence))
        self.assertFalse(accepted, "a second Decide must lose")
        pump(0.2)
        self.assertEqual(len(resolved.items), 1, "Resolved must be emitted once")

    def test_answer_a_question(self):
        mock = self.spawn("--scenario", "question", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        request = json.loads(requested.items[0][0])
        self.assertEqual(request["kind"], "question")
        self.assertTrue(request["questions"][0]["options"])
        self.assertFalse(request["questions"][0]["multiSelect"])

        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        time.sleep(0.7)
        answers = json.dumps({request["questions"][0]["question"]: "kde"})
        evidence = json.dumps({"surface": "test-widget", "pointer": "touch",
                               "msSinceShown": 700})
        (accepted,) = mock.call("org.coucou.Approvals1", "Answer", "(ssss)",
                                (token, request["id"], answers, evidence))
        self.assertTrue(accepted)
        self.assertTrue(wait_until(lambda: resolved.items, 1.0))
        self.assertEqual(resolved.items[0][1], "answered")

    def test_request_expires(self):
        mock = self.spawn("--scenario", "approval", "--request-after", "0.2",
                          "--request-every", "30", "--expires", "1")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0))
        request = json.loads(requested.items[0][0])
        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        self.assertTrue(wait_until(lambda: resolved.items, 2.0),
                        "no expired Resolved\n" + mock.tail())
        self.assertEqual(resolved.items[0][1], "expired")
        self.assertEqual(resolved.items[0][2], "")

    def test_restart_drops_and_reclaims_the_name(self):
        mock = self.spawn("--scenario", "restart")
        self.assertTrue(mock.wait_name(False, 10.0) is mock)
        self.assertTrue(mock.wait_name(True, 10.0) is mock)
        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        self.assertGreaterEqual(snapshot["revision"], 8)
        self.assertGreaterEqual(len(snapshot["sessions"]), 8)


class FakeClock:
    def __init__(self):
        self.now = 1000.0

    def __call__(self):
        return self.now

    def advance(self, seconds):
        self.now += seconds


class ApprovalsLogicTest(unittest.TestCase):
    def make(self):
        requested, resolved = [], []
        clock = FakeClock()
        approvals = load_mock_module().Approvals(
            requested.append,
            lambda request, outcome, by: resolved.append(
                (request.id, outcome, by)),
            clock=clock)
        return approvals, clock, requested, resolved

    def test_no_presenter_is_terminal_at_once(self):
        approvals, _clock, requested, resolved = self.make()
        request = approvals.create("s1", "permission", "Bash", "cmd")
        self.assertEqual(len(requested), 1)
        self.assertEqual(resolved, [(request.id, "terminal", "terminal")])
        self.assertEqual(approvals.pending(), [])
        approvals.tick()
        self.assertEqual(len(resolved), 1)

    def test_shown_timeout_is_eight_hundred_ms(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        request = approvals.create("s1", "permission", "Bash", "cmd")
        self.assertEqual(resolved, [])
        clock.advance(0.79)
        approvals.tick()
        self.assertEqual(resolved, [])
        clock.advance(0.02)
        approvals.tick()
        self.assertEqual(resolved, [(request.id, "terminal", "terminal")])
        self.assertTrue(approvals.presenter_alive(token))

    def test_click_guard_and_one_answer_wins(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        request = approvals.create("s1", "permission", "Bash", "cmd")
        approvals.shown(token, request.id)

        clock.advance(0.5)
        self.assertFalse(approvals.decide(token, request.id, "allow"))
        self.assertEqual(resolved, [])

        clock.advance(0.11)
        self.assertTrue(approvals.decide(token, request.id, "allow"))
        self.assertEqual(resolved, [(request.id, "allow", "widget")])
        self.assertFalse(approvals.decide(token, request.id, "deny"))
        self.assertFalse(approvals.hand_back(token, request.id))
        self.assertEqual(len(resolved), 1)

    def test_decide_before_shown_is_refused(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        request = approvals.create("s1", "permission", "Bash", "cmd")
        clock.advance(5)
        self.assertFalse(approvals.decide(token, request.id, "allow"))
        self.assertEqual(resolved, [])

    def test_expiry_resolves_once(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        request = approvals.create("s1", "permission", "Bash", "cmd", ttl=2)
        approvals.shown(token, request.id)
        clock.advance(2.1)
        approvals.tick()
        approvals.tick()
        self.assertEqual(resolved, [(request.id, "expired", "")])

    def test_stale_presenter_is_not_alive(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        clock.advance(4)
        self.assertTrue(approvals.presenter_alive(token))
        self.assertTrue(approvals.heartbeat(token))
        clock.advance(4)
        self.assertTrue(approvals.presenter_alive(token))
        clock.advance(2)
        self.assertFalse(approvals.presenter_alive(token))
        request = approvals.create("s1", "permission", "Bash", "cmd")
        self.assertEqual(resolved, [(request.id, "terminal", "terminal")])

    def test_answer_validation_and_outcome(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        request = approvals.create("s1", "question", "AskUserQuestion",
                                   questions=[{"question": "q", "options": []}])
        approvals.shown(token, request.id)
        clock.advance(1)
        with self.assertRaises(Exception):
            approvals.answer(token, request.id, {"q": 7})
        self.assertTrue(approvals.answer(token, request.id, {"q": "yes"}))
        self.assertEqual(resolved, [(request.id, "answered", "widget")])
        self.assertFalse(approvals.answer(token, request.id, {"q": "no"}))

    def test_request_json_matches_the_contract(self):
        approvals, _clock, requested, _resolved = self.make()
        approvals.register("widget")
        approvals.create("s1", "permission", "Bash", "cmd")
        payload = requested[0].as_json()
        self.assertLessEqual(
            {"id", "session", "kind", "tool", "command", "createdAt",
             "expiresAt", "canHandBack"}, set(payload))


if __name__ == "__main__":
    if not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        print("run me with: dbus-run-session -- /usr/bin/python3 "
              + os.path.abspath(__file__), file=sys.stderr)
        sys.exit(2)
    unittest.main(verbosity=2)
