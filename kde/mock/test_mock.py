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
                         "1.10")

        status = mock.json_call("org.coucou.Daemon1", "Status")
        self.assertEqual(status["contract"], "1.10")
        self.assertEqual(len(status["herdr"]["machines"]), 3)
        self.assertEqual(status["presenters"], 0)

        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        self.assertEqual(snapshot["contract"], "1.10")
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

    def test_decide_always_records_a_rule_and_rules_can_be_removed(self):
        mock = self.spawn("--scenario", "approval", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        request = json.loads(requested.items[0][0])
        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        time.sleep(0.7)
        evidence = json.dumps({"surface": "test-widget", "pointer": "mouse",
                               "msSinceShown": 700})
        reply = mock.json_call("org.coucou.Approvals1", "DecideAlways",
                               "(sss)", (token, request["id"], evidence))
        self.assertTrue(reply["allowed"], reply)
        self.assertIsNotNone(reply["rule"], reply)
        self.assertEqual(reply["rule"]["match"], "cargo test")
        self.assertTrue(reply["rule"]["harness"], reply)
        self.assertTrue(wait_until(lambda: resolved.items, 1.0),
                        "no Resolved\n" + mock.tail())
        self.assertEqual(resolved.items[0][:2], (request["id"], "allow"))

        rules = mock.json_call("org.coucou.Approvals1", "Rules")
        self.assertEqual([rule["id"] for rule in rules],
                         [reply["rule"]["id"]])
        for key in ("id", "harness", "tool", "match", "cwd", "createdAt"):
            self.assertIn(key, rules[0])
        (removed,) = mock.call("org.coucou.Approvals1", "RemoveRule", "(s)",
                               (reply["rule"]["id"],))
        self.assertTrue(removed)
        self.assertEqual(mock.json_call("org.coucou.Approvals1", "Rules"), [])
        (again,) = mock.call("org.coucou.Approvals1", "RemoveRule", "(s)",
                             (reply["rule"]["id"],))
        self.assertFalse(again, "removing twice is not a success")

    def test_answer_text_answers_a_single_question(self):
        mock = self.spawn("--scenario", "ask", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        request = json.loads(requested.items[0][0])
        self.assertEqual(len(request["questions"]), 1)
        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        time.sleep(0.7)
        evidence = json.dumps({"surface": "test-widget", "pointer": "keyboard",
                               "msSinceShown": 700})
        (accepted,) = mock.call("org.coucou.Approvals1", "AnswerText",
                                "(ssss)", (token, request["id"],
                                           "a name nobody offered", evidence))
        self.assertTrue(accepted)
        self.assertTrue(wait_until(lambda: resolved.items, 1.0))
        self.assertEqual(resolved.items[0][1], "answered")
        # The text itself is never in the mock's log.
        self.assertNotIn("nobody offered", mock.tail())

    def test_a_plan_request_carries_the_plan_and_is_decided(self):
        mock = self.spawn("--scenario", "plan", "--request-after", "0.2",
                          "--request-every", "30")
        requested = self.subscribe(mock, "org.coucou.Approvals1", "Requested")
        resolved = self.subscribe(mock, "org.coucou.Approvals1", "Resolved")
        (token,) = mock.call("org.coucou.Approvals1", "RegisterPresenter",
                             "(s)", ("test-widget",))
        self.assertTrue(wait_until(lambda: requested.items, 2.0),
                        "no Requested\n" + mock.tail())
        request = json.loads(requested.items[0][0])
        self.assertEqual(request["kind"], "plan")
        self.assertEqual(request["tool"], "ExitPlanMode")
        self.assertTrue(request["plan"].startswith("## Plan"))
        self.assertLessEqual(len(request["plan"]), 12000)

        mock.call("org.coucou.Approvals1", "Shown", "(ss)",
                  (token, request["id"]))
        time.sleep(0.7)
        evidence = json.dumps({"surface": "test-widget", "pointer": "mouse",
                               "msSinceShown": 700})
        (accepted,) = mock.call("org.coucou.Approvals1", "Decide", "(ssss)",
                                (token, request["id"], "allow", evidence))
        self.assertTrue(accepted)
        self.assertTrue(wait_until(lambda: resolved.items, 1.0))
        self.assertEqual(resolved.items[0][1], "allow")

    def test_restart_drops_and_reclaims_the_name(self):
        mock = self.spawn("--scenario", "restart")
        self.assertTrue(mock.wait_name(False, 10.0) is mock)
        self.assertTrue(mock.wait_name(True, 10.0) is mock)
        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        self.assertGreaterEqual(snapshot["revision"], 8)
        self.assertGreaterEqual(len(snapshot["sessions"]), 8)


class ChatBusTest(BusTestCase):
    """Chat1: models, streaming, stop, failure and the model choice."""

    def test_models_and_seeded_history(self):
        mock = self.spawn()
        models = mock.json_call("org.coucou.Chat1", "Models")
        self.assertEqual(len(models), 3)
        for model in models:
            self.assertLessEqual(
                {"id", "provider", "label", "kind", "available", "why",
                 "current"}, set(model))
        current = [m for m in models if m["current"]]
        self.assertEqual(len(current), 1)
        unavailable = [m for m in models if not m["available"]]
        self.assertEqual(len(unavailable), 1)
        self.assertTrue(unavailable[0]["why"])

        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        self.assertEqual(history["conversation"], "")
        self.assertEqual(history["model"], current[0]["id"])
        self.assertGreaterEqual(len(history["turns"]), 2)
        roles = [turn["role"] for turn in history["turns"]]
        self.assertIn("user", roles)
        self.assertIn("assistant", roles)
        for turn in history["turns"]:
            self.assertIn("id", turn)
            self.assertIn("text", turn)
            if turn["role"] == "user":
                self.assertIsInstance(turn["attachments"], list)
            else:
                self.assertIn("done", turn)
                self.assertIn("model", turn)

    def test_send_streams_deltas_then_done(self):
        mock = self.spawn()
        deltas = self.subscribe(mock, "org.coucou.Chat1", "Delta")
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        started = time.monotonic()
        (turn,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                            ("", "Please answer.", [], ""))
        self.assertTrue(turn)
        self.assertTrue(wait_until(lambda: done.items, 6.0),
                        "no Done\n" + mock.tail())
        elapsed = done.times[0] - started
        self.assertGreaterEqual(elapsed, 1.0, "the mock should stream over ~2 s")
        self.assertLess(elapsed, 5.0)
        self.assertEqual(done.items[0][0], turn)
        payload = json.loads(done.items[0][1])
        self.assertEqual(payload["turn"], turn)
        self.assertTrue(payload["text"])
        self.assertFalse(payload.get("stopped", False))

        mine = [item for item in deltas.items if item[0] == turn]
        self.assertGreaterEqual(len(mine), 5, "word by word means several Deltas")
        self.assertEqual("".join(chunk for _turn, chunk in mine), payload["text"])

        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        turns = {item["id"]: item for item in history["turns"]}
        self.assertIn(turn, turns)
        self.assertTrue(turns[turn]["done"])
        self.assertEqual(turns[turn]["text"], payload["text"])
        self.assertEqual(turns[turn]["role"], "assistant")
        self.assertIn("model", turns[turn])

    def test_stop_ends_the_stream_early(self):
        mock = self.spawn()
        deltas = self.subscribe(mock, "org.coucou.Chat1", "Delta")
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        (turn,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                            ("", "A longer question.", [], ""))
        self.assertTrue(wait_until(lambda: deltas.items, 2.0))
        mock.call("org.coucou.Chat1", "Stop", "(s)", (turn,))
        self.assertTrue(wait_until(lambda: done.items, 2.0),
                        "Stop must finish the turn\n" + mock.tail())
        payload = json.loads(done.items[0][1])
        self.assertTrue(payload["stopped"])
        self.assertTrue(payload["text"])
        seen = len(deltas.items)
        pump(0.4)
        self.assertEqual(len(deltas.items), seen, "no Delta after Stop")

        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        entry = next(item for item in history["turns"] if item["id"] == turn)
        self.assertTrue(entry["done"])
        self.assertEqual(entry["text"], payload["text"])

    def test_stop_of_a_finished_turn_is_harmless(self):
        mock = self.spawn()
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        (turn,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                            ("", "Short.", [], ""))
        self.assertTrue(wait_until(lambda: done.items, 6.0))
        mock.call("org.coucou.Chat1", "Stop", "(s)", (turn,))
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Chat1", "Stop", "(s)", ("nope",))

    def test_chat_fail_makes_every_turn_fail(self):
        mock = self.spawn("--chat-fail")
        failed = self.subscribe(mock, "org.coucou.Chat1", "Failed")
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        (turn,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                            ("", "This will fail.", [], ""))
        self.assertTrue(wait_until(lambda: failed.items, 2.0),
                        "no Failed\n" + mock.tail())
        self.assertEqual(failed.items[0][0], turn)
        self.assertTrue(failed.items[0][1])
        pump(0.2)
        self.assertEqual(done.items, [])
        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        self.assertFalse(any(item["id"] == turn for item in history["turns"]))

    def test_set_model_and_reset(self):
        mock = self.spawn()
        self.assertDbusError(
            "org.coucou.Error.Invalid", mock.call, "org.coucou.Chat1",
            "SetModel", "(s)", ("no:such",))
        self.assertDbusError(
            "org.coucou.Error.Unavailable", mock.call, "org.coucou.Chat1",
            "SetModel", "(s)", ("local:ollama",))
        mock.call("org.coucou.Chat1", "SetModel", "(s)", ("anthropic:haiku",))
        models = mock.json_call("org.coucou.Chat1", "Models")
        self.assertEqual([m["id"] for m in models if m["current"]],
                         ["anthropic:haiku"])
        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        self.assertEqual(history["model"], "anthropic:haiku")

        mock.call("org.coucou.Chat1", "Reset", "(s)", ("",))
        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        self.assertEqual(history["turns"], [])
        self.assertEqual(history["model"], "anthropic:haiku")

    def test_one_turn_at_a_time(self):
        mock = self.spawn()
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        mock.call("org.coucou.Chat1", "Send", "(ssass)",
                  ("", "First question.", [], ""))
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Chat1", "Send",
            "(ssass)", ("", "Second question.", [], ""))
        self.assertTrue(wait_until(lambda: done.items, 6.0))
        # A different conversation is not blocked by the first one.
        (other,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                             ("side", "Elsewhere.", [], ""))
        self.assertTrue(other)

    def test_models_of_lists_the_models_inside_a_provider(self):
        mock = self.spawn()
        rows = mock.json_call("org.coucou.Chat1", "ModelsOf", "(s)",
                              ("claude-code",))
        self.assertEqual([row["id"] for row in rows],
                         ["claude-code:default", "claude-code:opus",
                          "claude-code:sonnet", "claude-code:haiku"])
        for row in rows:
            self.assertEqual(set(row), {"id", "label", "current"})
        self.assertEqual([row["id"] for row in rows if row["current"]],
                         ["claude-code:default"])
        anthropic = mock.json_call("org.coucou.Chat1", "ModelsOf", "(s)",
                                   ("anthropic",))
        self.assertIn("anthropic:haiku", [row["id"] for row in anthropic])
        self.assertEqual([row["id"] for row in anthropic if row["current"]], [])
        self.assertDbusError("org.coucou.Error.NotFound", mock.json_call,
                             "org.coucou.Chat1", "ModelsOf", "(s)",
                             ("not-a-provider",))

    def test_regenerate_answers_the_last_question_again(self):
        mock = self.spawn()
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        (first,) = mock.call("org.coucou.Chat1", "Send", "(ssass)",
                             ("", "Ask me something.", [], ""))
        self.assertTrue(wait_until(lambda: len(done.items) >= 1, 6.0),
                        "no Done\n" + mock.tail())
        before = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        question = [t for t in before["turns"] if t["role"] == "user"][-1]
        answer = [t for t in before["turns"] if t["role"] == "assistant"][-1]

        (again,) = mock.call("org.coucou.Chat1", "Regenerate", "(s)", ("",))
        self.assertNotEqual(again, first)
        self.assertTrue(wait_until(lambda: len(done.items) >= 2, 6.0),
                        "Regenerate did not stream\n" + mock.tail())
        self.assertEqual(done.items[-1][0], again)

        after = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        ids = [t["id"] for t in after["turns"]]
        self.assertIn(question["id"], ids, "the question stays where it was")
        self.assertNotIn(answer["id"], ids, "the old answer is gone")
        self.assertIn(again, ids)
        self.assertEqual(len(after["turns"]), len(before["turns"]),
                         "one answer replaces the other")

    def test_regenerate_refuses_a_streaming_turn_and_an_empty_one(self):
        mock = self.spawn()
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                             "org.coucou.Chat1", "Regenerate", "(s)",
                             ("nothing-here",))
        mock.call("org.coucou.Chat1", "Send", "(ssass)", ("", "Busy.", [], ""))
        self.assertDbusError("org.coucou.Error.Refused", mock.call,
                             "org.coucou.Chat1", "Regenerate", "(s)", ("",))
        self.assertTrue(wait_until(lambda: len(done.items) >= 1, 6.0))
        # Once the answer is in, it is allowed.
        mock.call("org.coucou.Chat1", "Regenerate", "(s)", ("",))
        self.assertTrue(wait_until(lambda: len(done.items) >= 2, 6.0))

    def test_persona_is_read_set_bounded_and_never_logged(self):
        mock = self.spawn()
        (empty,) = mock.call("org.coucou.Chat1", "Persona", "()", ())
        self.assertEqual(empty, "")
        mock.call("org.coucou.Chat1", "SetPersona", "(s)", ("  Answer briefly.  ",))
        (text,) = mock.call("org.coucou.Chat1", "Persona", "()", ())
        self.assertEqual(text, "Answer briefly.")
        self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                             "org.coucou.Chat1", "SetPersona", "(s)",
                             ("x" * 2001,))
        (still,) = mock.call("org.coucou.Chat1", "Persona", "()", ())
        self.assertEqual(still, "Answer briefly.")
        self.assertIn("personaChars", mock.tail())
        self.assertNotIn("Answer briefly", mock.tail(),
                         "the log must carry the length, never the text")

    def test_persona_and_regenerate_are_caller_checked(self):
        mock = self.spawn("--allow", "/nonexistent/plasmashell")
        self.assertDbusError("org.coucou.Error.Refused", mock.call,
                             "org.coucou.Chat1", "SetPersona", "(s)", ("x",))
        self.assertDbusError("org.coucou.Error.Refused", mock.call,
                             "org.coucou.Chat1", "Regenerate", "(s)", ("",))
        # Reading is not caller-checked.
        (text,) = mock.call("org.coucou.Chat1", "Persona", "()", ())
        self.assertEqual(text, "")

    def test_send_is_caller_checked(self):
        mock = self.spawn("--allow", "/nonexistent/plasmashell")
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Chat1", "Send",
            "(ssass)", ("", "hello", [], ""))
        # Reading is not caller-checked.
        self.assertTrue(mock.json_call("org.coucou.Chat1", "Models"))


class StorageBusTest(BusTestCase):
    """Storage1: providers, projects, recents, jobs and every refusal."""

    def test_status_projects_and_recent(self):
        mock = self.spawn()
        status = mock.json_call("org.coucou.Storage1", "Status")
        providers = {p["id"]: p for p in status["providers"]}
        self.assertEqual(set(providers), {"dropbox", "gdrive"})
        self.assertEqual(providers["dropbox"]["state"], "uptodate")
        self.assertEqual(providers["dropbox"]["kind"], "dropbox")
        self.assertTrue(providers["dropbox"]["root"])
        self.assertEqual(providers["gdrive"]["state"], "unmounted")
        self.assertEqual(providers["gdrive"]["kind"], "rclone")
        self.assertTrue(providers["gdrive"]["remote"].endswith(":"))

        projects = mock.json_call("org.coucou.Storage1", "Projects")
        self.assertEqual(len(projects), 3)
        with_cloud = [p for p in projects if p["cloud"]]
        self.assertEqual(len(with_cloud), 2)
        for project in projects:
            self.assertLessEqual({"id", "label", "folders", "workspaceLabels",
                                  "cloud"}, set(project))

        recent = mock.json_call("org.coucou.Storage1", "Recent", "(su)",
                                ("", 10))
        self.assertEqual(len(recent), 10)
        for item in recent:
            self.assertLessEqual({"path", "provider", "project", "modified",
                                  "size", "synced"}, set(item))
        modified = [item["modified"] for item in recent]
        self.assertEqual(modified, sorted(modified, reverse=True))
        self.assertEqual(len({item["provider"] for item in recent}), 2)

        mine = mock.json_call("org.coucou.Storage1", "Recent", "(su)",
                              ("thesis", 3))
        self.assertEqual(len(mine), 3)
        self.assertTrue(all(item["project"] == "thesis" for item in mine))

    def test_file_to_runs_a_job_with_progress(self):
        mock = self.spawn()
        progress = self.subscribe(mock, "org.coucou.Storage1", "JobProgress")
        finished = self.subscribe(mock, "org.coucou.Storage1", "JobDone")
        (job,) = mock.call("org.coucou.Storage1", "FileTo", "(assss)",
                           (["/home/dev/fig.png"], "coucou", "figures", "{}"))
        self.assertTrue(job.startswith("j-"))
        self.assertTrue(wait_until(lambda: finished.items, 5.0),
                        "no JobDone\n" + mock.tail())
        self.assertTrue(progress.items)
        first = json.loads(progress.items[0][1])
        self.assertLessEqual({"job", "done", "total", "bytes", "totalBytes",
                              "file"}, set(first))
        self.assertEqual(first["job"], job)
        self.assertEqual(first["total"], 1)
        self.assertLessEqual(first["bytes"], first["totalBytes"])
        self.assertEqual(first["file"], "fig.png")

        payload = json.loads(finished.items[0][1])
        self.assertEqual(payload["job"], job)
        self.assertTrue(payload["ok"])
        self.assertEqual(len(payload["files"]), 1)
        copied = payload["files"][0]
        self.assertEqual(copied["from"], "/home/dev/fig.png")
        self.assertTrue(copied["to"].endswith(
            "Research/12_Tools/coucou/figures/fig.png"), copied["to"])

    def test_case_only_collision_is_refused(self):
        mock = self.spawn()
        # Fig_RDF.png already exists in the coucou folder.
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Storage1",
            "FileTo", "(assss)",
            (["/home/dev/fig_rdf.png"], "coucou", "", "{}"))
        # Even overwrite and both confirmations do not make it acceptable.
        options = json.dumps({"confirmLarge": True, "confirmRaw": True,
                              "overwrite": True})
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Storage1",
            "FileTo", "(assss)",
            (["/home/dev/FIG_RDF.PNG"], "coucou", "", options))

    def test_large_and_raw_files_need_confirmation(self):
        mock = self.spawn()
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Storage1",
            "FileTo", "(assss)",
            (["/home/dev/big-run.npy"], "coucou", "", "{}"))
        (job,) = mock.call(
            "org.coucou.Storage1", "FileTo", "(assss)",
            (["/home/dev/big-run.npy"], "coucou", "runs",
             json.dumps({"confirmLarge": True})))
        self.assertTrue(job)

        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Storage1",
            "FileTo", "(assss)",
            (["/home/dev/traj.xtc"], "coucou", "runs", "{}"))
        (job,) = mock.call(
            "org.coucou.Storage1", "FileTo", "(assss)",
            (["/home/dev/traj.xtc"], "coucou", "runs",
             json.dumps({"confirmRaw": True})))
        self.assertTrue(job)

        # log.lammps is only raw above 50 MB; the fixture gives it 60 MB.
        self.assertDbusError(
            "org.coucou.Error.Refused", mock.call, "org.coucou.Storage1",
            "FileTo", "(assss)",
            (["/home/dev/log.lammps"], "coucou", "runs", "{}"))

    def test_numbered_copies_and_overwrite(self):
        mock = self.spawn()
        finished = self.subscribe(mock, "org.coucou.Storage1", "JobDone")
        mock.call("org.coucou.Storage1", "FileTo", "(assss)",
                  (["/home/dev/notes.md"], "coucou", "", "{}"))
        self.assertTrue(wait_until(lambda: finished.items, 5.0))
        first = json.loads(finished.items[0][1])["files"][0]["to"]
        self.assertTrue(first.endswith("/notes (2).md"), first)

        mock.call("org.coucou.Storage1", "FileTo", "(assss)",
                  (["/home/dev/notes.md"], "coucou", "", ""))
        self.assertTrue(wait_until(lambda: len(finished.items) == 2, 5.0))
        second = json.loads(finished.items[1][1])["files"][0]["to"]
        self.assertTrue(second.endswith("/notes (3).md"), second)

        mock.call("org.coucou.Storage1", "FileTo", "(assss)",
                  (["/home/dev/notes.md"], "coucou", "",
                   json.dumps({"overwrite": True})))
        self.assertTrue(wait_until(lambda: len(finished.items) == 3, 5.0))
        third = json.loads(finished.items[2][1])["files"][0]["to"]
        self.assertTrue(third.endswith("/notes.md"), third)
        self.assertFalse(third.endswith("(2).md"))

    def test_upload_share_link_and_reveal(self):
        mock = self.spawn()
        finished = self.subscribe(mock, "org.coucou.Storage1", "JobDone")
        (job,) = mock.call("org.coucou.Storage1", "Upload", "(asss)",
                           (["/home/dev/result.png"], "gdrive:Shared/results",
                            "{}"))
        self.assertTrue(wait_until(lambda: finished.items, 5.0))
        payload = json.loads(finished.items[0][1])
        self.assertEqual(payload["job"], job)
        self.assertEqual(payload["files"][0]["to"],
                         "gdrive:Shared/results/result.png")

        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Storage1", "Upload", "(asss)",
                             (["/home/dev/a.png"], "nope:Shared", "{}"))
        self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                             "org.coucou.Storage1", "Upload", "(asss)",
                             (["/home/dev/a.png"], "Shared/results", "{}"))

        (url,) = mock.call("org.coucou.Storage1", "ShareLink", "(s)",
                           ("/home/dev/Dropbox/Research/x.png",))
        self.assertTrue(url.startswith("https://example.invalid/"))
        self.assertNotIn(" ", url)
        mock.call("org.coucou.Storage1", "Reveal", "(s)", ("/home/dev/x.png",))

    def test_set_project_validation(self):
        mock = self.spawn()
        changed = self.subscribe(mock, "org.coucou.Storage1", "Changed")
        good = {"id": "kde-notes", "label": "KDE notes",
                "folders": ["/home/dev/notes/kde"],
                "workspaceLabels": ["KDE"],
                "cloud": [{"provider": "dropbox", "path": "Research/kde"}]}
        saved = mock.json_call("org.coucou.Storage1", "SetProject", "(s)",
                               (json.dumps(good),))
        self.assertEqual(saved["id"], "kde-notes")
        self.assertTrue(wait_until(lambda: changed.items, 1.0))
        projects = mock.json_call("org.coucou.Storage1", "Projects")
        self.assertIn("kde-notes", {p["id"] for p in projects})

        for bad in (
                dict(good, id="Not Valid"),
                dict(good, folders=["relative/path"]),
                dict(good, cloud=[{"provider": "nope", "path": "x"}]),
                dict(good, cloud=[{"provider": "dropbox", "path": "/abs"}])):
            self.assertDbusError("org.coucou.Error.Invalid", mock.json_call,
                                 "org.coucou.Storage1", "SetProject", "(s)",
                                 (json.dumps(bad),))
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Storage1", "FileTo", "(assss)",
                             (["/home/dev/x.png"], "nope", "", "{}"))


class VoiceBusTest(BusTestCase):
    """Voice1: dictation in every target, meetings and the export."""

    def transcript(self):
        fixture = os.path.join(HERE, "fixtures", "default.json")
        with open(fixture, encoding="utf-8") as handle:
            return json.load(handle)["voice"]["transcript"]

    def test_status_shape(self):
        mock = self.spawn()
        status = mock.json_call("org.coucou.Voice1", "Status")
        self.assertLessEqual({"hex", "state", "target", "model", "shortcut",
                              "meeting"}, set(status))
        self.assertEqual(status["hex"], "running")
        self.assertEqual(status["state"], "idle")
        self.assertEqual(status["target"], "")
        self.assertLessEqual({"state", "title", "elapsedSeconds"},
                             set(status["meeting"]))

    def test_dictation_pastes_when_no_target(self):
        mock = self.spawn()
        state = self.subscribe(mock, "org.coucou.Voice1", "StateChanged")
        mock.call("org.coucou.Voice1", "StartDictation", "(s)", ("",))
        status = mock.json_call("org.coucou.Voice1", "Status")
        self.assertEqual(status["state"], "recording")
        self.assertTrue(wait_until(lambda: state.items, 1.0))
        self.assertEqual(json.loads(state.items[0][0])["state"], "recording")

        started = time.monotonic()
        result = mock.json_call("org.coucou.Voice1", "StopDictation")
        elapsed = time.monotonic() - started
        self.assertGreaterEqual(elapsed, 0.9, "transcribing takes about 1 s")
        self.assertLess(elapsed, 3.0)
        self.assertTrue(result["ok"])
        self.assertEqual(result["delivered"], "pasted")
        self.assertEqual(result["chars"], len(self.transcript()))
        self.assertEqual(result["text"], self.transcript())
        self.assertIsNone(result["error"])
        self.assertEqual(mock.json_call("org.coucou.Voice1", "Status")["state"],
                         "idle")

    def test_dictation_into_a_session_is_not_submitted(self):
        mock = self.spawn()
        snapshot = mock.json_call("org.coucou.Sessions1", "Snapshot")
        session_id = snapshot["sessions"][0]["id"]
        changed = self.subscribe(mock, "org.coucou.Sessions1", "Changed")
        mock.call("org.coucou.Voice1", "StartDictation", "(s)",
                  ("session:" + session_id,))
        result = mock.json_call("org.coucou.Voice1", "StopDictation")
        self.assertTrue(result["ok"])
        self.assertEqual(result["delivered"], "session")
        self.assertEqual(result["target"], "session:" + session_id)
        self.assertNotIn("text", result, "a session target keeps the text away")

        self.assertTrue(wait_until(lambda: changed.items, 1.0))
        payload = json.loads(changed.items[-1][1])
        self.assertEqual(payload["id"], session_id)
        self.assertTrue(any(step["kind"] == "dictation"
                            for step in payload["steps"]))
        self.assertNotIn(self.transcript()[:20],
                         json.dumps(payload), "no transcript in a signal")

    def test_dictation_to_chat_starts_a_turn(self):
        mock = self.spawn()
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        mock.call("org.coucou.Voice1", "StartDictation", "(s)", ("chat",))
        result = mock.json_call("org.coucou.Voice1", "StopDictation")
        self.assertTrue(result["ok"])
        self.assertEqual(result["delivered"], "chat")
        self.assertEqual(result["text"], self.transcript())
        self.assertTrue(wait_until(lambda: done.items, 6.0),
                        "the chat turn should stream\n" + mock.tail())
        history = mock.json_call("org.coucou.Chat1", "History", "(s)", ("",))
        self.assertEqual(history["turns"][-2]["role"], "user")
        self.assertEqual(history["turns"][-2]["text"], self.transcript())

    def test_cancel_and_errors(self):
        mock = self.spawn()
        idle = mock.json_call("org.coucou.Voice1", "StopDictation")
        self.assertFalse(idle["ok"])
        self.assertEqual(idle["error"], "not-recording")

        self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                             "org.coucou.Voice1", "StartDictation", "(s)",
                             ("elsewhere",))
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Voice1", "StartDictation", "(s)",
                             ("session:local/claude/nope",))
        mock.call("org.coucou.Voice1", "StartDictation", "(s)", ("",))
        self.assertDbusError("org.coucou.Error.Refused", mock.call,
                             "org.coucou.Voice1", "StartDictation", "(s)",
                             ("chat",))
        states = self.subscribe(mock, "org.coucou.Voice1", "StateChanged")
        mock.call("org.coucou.Voice1", "CancelDictation", "()", ())
        self.assertEqual(mock.json_call("org.coucou.Voice1", "Status")["state"],
                         "idle")
        pump(0.3)
        seen = [json.loads(item[0])["state"] for item in states.items]
        self.assertNotIn("transcribing", seen)
        self.assertEqual(seen[-1], "idle")

    def test_history_and_meetings(self):
        mock = self.spawn()
        plain = mock.json_call("org.coucou.Voice1", "History", "(sub)",
                               ("", 10, False))
        self.assertEqual(len(plain), 4)
        self.assertNotIn("text", plain[0])
        self.assertLessEqual({"at", "app", "chars", "words"}, set(plain[0]))
        with_text = mock.json_call("org.coucou.Voice1", "History", "(sub)",
                                   ("", 10, True))
        self.assertTrue(all(item["text"] for item in with_text))
        filtered = mock.json_call("org.coucou.Voice1", "History", "(sub)",
                                  ("editor", 10, False))
        self.assertEqual(len(filtered), 2)
        self.assertTrue(mock.json_call("org.coucou.Voice1", "History", "(sub)",
                                       ("nothing-matches", 10, True)) == [])

        meetings = mock.json_call("org.coucou.Voice1", "Meetings", "(su)",
                                  ("", 10))
        self.assertEqual(len(meetings), 3)
        self.assertLessEqual({"id", "title", "startedAt", "minutes"},
                             set(meetings[0]))
        search = mock.json_call("org.coucou.Voice1", "Meetings", "(su)",
                                ("storage", 10))
        self.assertEqual(len(search), 1)

    def test_meeting_record_and_export_to_a_project(self):
        mock = self.spawn()
        state = self.subscribe(mock, "org.coucou.Voice1", "StateChanged")
        finished = self.subscribe(mock, "org.coucou.Storage1", "JobDone")
        mock.call("org.coucou.Voice1", "RecordMeeting", "()", ())
        meeting = mock.json_call("org.coucou.Voice1", "Status")["meeting"]
        self.assertEqual(meeting["state"], "recording")
        self.assertTrue(meeting["title"])
        self.assertTrue(wait_until(lambda: state.items, 1.0))
        pump(1.2)
        meeting = mock.json_call("org.coucou.Voice1", "Status")["meeting"]
        self.assertGreaterEqual(meeting["elapsedSeconds"], 1)
        mock.call("org.coucou.Voice1", "StopMeeting", "()", ())
        self.assertEqual(mock.json_call("org.coucou.Voice1", "Status")
                         ["meeting"]["state"], "idle")
        meetings = mock.json_call("org.coucou.Voice1", "Meetings", "(su)",
                                  ("", 10))
        self.assertEqual(len(meetings), 4)
        self.assertGreaterEqual(meetings[0]["minutes"], 1)

        (job,) = mock.call("org.coucou.Voice1", "MeetingToProject", "(ss)",
                           ("m-1", "thesis"))
        self.assertTrue(job)
        self.assertTrue(wait_until(lambda: finished.items, 5.0),
                        "no JobDone\n" + mock.tail())
        payload = json.loads(finished.items[0][1])
        self.assertEqual(payload["job"], job)
        self.assertTrue(payload["files"][0]["to"].endswith(
            "Research/09_Manuscripts/storage-card-review.md"),
            payload["files"][0]["to"])

        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Voice1", "MeetingToProject", "(ss)",
                             ("m-99", "thesis"))
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Voice1", "MeetingToProject", "(ss)",
                             ("m-1", "nope"))

    def test_vocabulary_models_shortcut_and_paste(self):
        mock = self.spawn()
        words = mock.json_call("org.coucou.Voice1", "Vocabulary")
        terms = [word["term"] for word in words]
        self.assertIn("Coucou", terms)
        self.assertTrue(all("soundsLike" in word for word in words))

        (added,) = mock.call("org.coucou.Voice1", "AddWord", "(s)",
                             ("Zephyr",))
        self.assertTrue(added)
        words = mock.json_call("org.coucou.Voice1", "Vocabulary")
        self.assertIn("Zephyr", [word["term"] for word in words])
        (removed,) = mock.call("org.coucou.Voice1", "RemoveWord", "(s)",
                               ("Zephyr",))
        self.assertTrue(removed)
        self.assertNotIn("Zephyr", [word["term"] for word in
                                   mock.json_call("org.coucou.Voice1",
                                                  "Vocabulary")])
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Voice1", "RemoveWord", "(s)",
                             ("Zephyr",))
        for bad in ("", "  ", "-x"):
            self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                                 "org.coucou.Voice1", "AddWord", "(s)",
                                 (bad,))

        models = mock.json_call("org.coucou.Voice1", "Models")
        selected = [model["id"] for model in models if model["selected"]]
        self.assertEqual(selected, ["parakeet_unified_en"])
        self.assertTrue(next(m for m in models
                             if m["id"] == "parakeet_unified_en")["installed"])
        (set_,) = mock.call("org.coucou.Voice1", "SetModel", "(s)",
                            ("parakeet_v2",))
        self.assertTrue(set_)
        models = mock.json_call("org.coucou.Voice1", "Models")
        self.assertEqual([m["id"] for m in models if m["selected"]],
                         ["parakeet_v2"])
        self.assertDbusError("org.coucou.Error.Unavailable", mock.call,
                             "org.coucou.Voice1", "SetModel", "(s)",
                             ("parakeet_v3",))
        self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                             "org.coucou.Voice1", "SetModel", "(s)",
                             ("nope",))

        (shortcut,) = mock.call("org.coucou.Voice1", "Shortcut", "()", ())
        self.assertEqual(shortcut, "Ctrl+Alt+Space")
        (pasted,) = mock.call("org.coucou.Voice1", "PasteLast", "()", ())
        self.assertTrue(pasted)
        # The log carries lengths, never a word.
        self.assertNotIn("Zephyr", mock.tail())
        self.assertIn("termChars", mock.tail())

    def test_transcribe_is_a_job_and_the_text_arrives_in_a_signal(self):
        mock = self.spawn()
        handle = tempfile.NamedTemporaryFile(suffix=".WAV", delete=False)
        handle.write(b"RIFF-mock")
        handle.close()
        try:
            signals = self.subscribe(mock, "org.coucou.Voice1", "Transcribed")
            (job,) = mock.call("org.coucou.Voice1", "Transcribe", "(s)",
                               (handle.name,))
            self.assertTrue(job.startswith("tr-"))
            self.assertTrue(wait_until(lambda: signals.items, 3.0),
                            "no Transcribed\n" + mock.tail())
            signal_job, raw = signals.items[0]
            self.assertEqual(signal_job, job)
            payload = json.loads(raw)
            self.assertTrue(payload["ok"])
            self.assertEqual(payload["text"], self.transcript())
            self.assertEqual(payload["chars"], len(self.transcript()))
            self.assertIsNone(payload["error"])
            # Path lengths only: a path is the user's business.
            self.assertNotIn(handle.name, mock.tail())

            text = tempfile.NamedTemporaryFile(suffix=".txt", delete=False)
            text.close()
            try:
                self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                                     "org.coucou.Voice1", "Transcribe", "(s)",
                                     (text.name,))
            finally:
                os.unlink(text.name)
            self.assertDbusError("org.coucou.Error.NotFound", mock.call,
                                 "org.coucou.Voice1", "Transcribe", "(s)",
                                 (handle.name + ".missing.wav",))
            self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                                 "org.coucou.Voice1", "Transcribe", "(s)",
                                 ("relative.wav",))
        finally:
            os.unlink(handle.name)

    def test_search_meetings_and_its_empty_query(self):
        mock = self.spawn()
        items = mock.json_call("org.coucou.Voice1", "SearchMeetings", "(s)",
                               ("storage",))
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0]["title"], "Storage card review")
        self.assertTrue(mock.json_call("org.coucou.Voice1", "SearchMeetings",
                                       "(s)", ("zzz",)) == [])
        self.assertDbusError("org.coucou.Error.Invalid", mock.call,
                             "org.coucou.Voice1", "SearchMeetings", "(s)",
                             ("  ",))

    def test_the_writes_are_caller_checked_and_the_reads_are_not(self):
        mock = self.spawn("--allow", "/nonexistent/plasmashell")
        for member, signature, values in (
                ("AddWord", "(s)", ("Kokkos",)),
                ("RemoveWord", "(s)", ("Kokkos",)),
                ("SetModel", "(s)", ("parakeet_v2",)),
                ("PasteLast", "()", ()),
                ("Transcribe", "(s)", ("/tmp/x.wav",))):
            self.assertDbusError("org.coucou.Error.Refused", mock.call,
                                 "org.coucou.Voice1", member, signature, values)
        self.assertTrue(mock.json_call("org.coucou.Voice1", "Vocabulary"))
        self.assertTrue(mock.json_call("org.coucou.Voice1", "Models"))
        (shortcut,) = mock.call("org.coucou.Voice1", "Shortcut", "()", ())
        self.assertTrue(shortcut)
        self.assertTrue(mock.json_call("org.coucou.Voice1", "SearchMeetings",
                                       "(s)", ("storage",)))


class ScenarioElevenTest(BusTestCase):
    """The three new scenarios produce their interface's traffic on their own."""

    def test_chat_scenario_streams(self):
        mock = self.spawn("--scenario", "chat")
        deltas = self.subscribe(mock, "org.coucou.Chat1", "Delta")
        self.assertTrue(wait_until(lambda: len(deltas.items) >= 3, 8.0),
                        "chat scenario produced no stream\n" + mock.tail())

    def test_storage_scenario_runs_a_job(self):
        mock = self.spawn("--scenario", "storage")
        finished = self.subscribe(mock, "org.coucou.Storage1", "JobDone")
        self.assertTrue(wait_until(lambda: finished.items, 8.0),
                        "storage scenario produced no job\n" + mock.tail())
        payload = json.loads(finished.items[0][1])
        self.assertTrue(payload["ok"])
        self.assertTrue(payload["files"])

    def test_voice_scenario_dictates_into_the_chat(self):
        mock = self.spawn("--scenario", "voice")
        done = self.subscribe(mock, "org.coucou.Chat1", "Done")
        self.assertTrue(wait_until(lambda: done.items, 12.0),
                        "voice scenario produced no chat turn\n" + mock.tail())


class StorageLogicTest(unittest.TestCase):
    """plan_transfer and the option parser, without a bus."""

    def module(self):
        return load_mock_module()

    def files(self, *items):
        return [{"from": "/tmp/" + name, "name": name, "size": size}
                for name, size in items]

    def options(self, **changes):
        values = {"confirmLarge": False, "confirmRaw": False,
                  "overwrite": False}
        values.update(changes)
        return values

    def test_case_only_collision_refuses_before_anything_else(self):
        module = self.module()
        with self.assertRaises(module.MockError) as caught:
            module.plan_transfer(self.files(("fig.PNG", 10)), ["Fig.png"],
                                 self.options(overwrite=True))
        self.assertEqual(caught.exception.kind, "Refused")
        self.assertIn("case", caught.exception.message)

    def test_large_and_raw_thresholds(self):
        module = self.module()
        big = 600 * 1024 * 1024
        with self.assertRaises(module.MockError) as caught:
            module.plan_transfer(self.files(("run.npy", big)), [],
                                 self.options())
        self.assertIn("confirmLarge", caught.exception.message)
        planned = module.plan_transfer(self.files(("run.npy", big)), [],
                                       self.options(confirmLarge=True))
        self.assertEqual(planned[0]["name"], "run.npy")

        with self.assertRaises(module.MockError):
            module.plan_transfer(self.files(("traj.xtc", 10)), [],
                                 self.options())
        planned = module.plan_transfer(self.files(("traj.xtc", 10)), [],
                                       self.options(confirmRaw=True))
        self.assertEqual(planned[0]["name"], "traj.xtc")

        # A small log.lammps is not raw; the big one is.
        self.assertEqual(
            module.plan_transfer(self.files(("log.lammps", 10)), [],
                                 self.options())[0]["name"], "log.lammps")
        with self.assertRaises(module.MockError):
            module.plan_transfer(self.files(("log.lammps", 60 * 1024 * 1024)),
                                 [], self.options())

    def test_numbered_copies_keep_the_extension(self):
        module = self.module()
        planned = module.plan_transfer(
            self.files(("notes.md", 10), ("notes.md", 10)), ["notes.md"],
            self.options())
        self.assertEqual([item["name"] for item in planned],
                         ["notes (2).md", "notes (3).md"])
        here = module.plan_transfer(self.files(("notes.md", 10)),
                                    ["notes.md"], self.options(overwrite=True))
        self.assertEqual(here[0]["name"], "notes.md")

    def test_options_parser(self):
        module = self.module()
        self.assertEqual(module.parse_transfer_options(""),
                         {"confirmLarge": False, "confirmRaw": False,
                          "overwrite": False})
        parsed = module.parse_transfer_options(
            json.dumps({"confirmRaw": True, "unknown": 1}))
        self.assertTrue(parsed["confirmRaw"])
        self.assertFalse(parsed["confirmLarge"])
        with self.assertRaises(module.MockError) as caught:
            module.parse_transfer_options(json.dumps({"confirmLarge": "yes"}))
        self.assertEqual(caught.exception.kind, "Invalid")
        with self.assertRaises(module.MockError):
            module.parse_transfer_options("not json")

    def test_delta_chunks_join_back(self):
        module = self.module()
        text = "one two three four five six seven"
        chunks = module.split_delta_chunks(text, max_chunks=3)
        self.assertEqual("".join(chunks), text)
        self.assertLessEqual(len(chunks), 3)
        self.assertEqual(module.split_delta_chunks(""), [])


class ChatLogicTest(unittest.TestCase):
    def test_ids_continue_and_models_mark_the_current_one(self):
        module = load_mock_module()
        chat = module.Chat(
            [{"id": "a", "available": True, "why": ""},
             {"id": "b", "available": False, "why": "no key"}],
            "a", [{"id": "t-7", "role": "user", "text": "x",
                   "attachments": []}])
        self.assertEqual(chat.next_id(), "t-8")
        self.assertEqual([m["current"] for m in chat.models_json()],
                         [True, False])
        self.assertEqual(chat.history_json("")["turns"][-1]["id"], "t-7")
        chat.reset("")
        self.assertEqual(chat.turns(""), [])
        self.assertEqual(chat.next_id(), "t-9")

    def test_dictation_failure_shape(self):
        module = load_mock_module()
        result = module.dictation_failure("no-speech")
        self.assertFalse(result["ok"])
        self.assertEqual(result["delivered"], "none")
        self.assertEqual(result["error"], "no-speech")
        self.assertNotIn("text", result)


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

    def test_rule_patterns_and_refusals(self):
        module = load_mock_module()
        self.assertEqual(module.rule_pattern("Bash", "cargo test -p core"),
                         "cargo test")
        self.assertEqual(module.rule_pattern("Bash", "/usr/bin/python3 x.py"),
                         "/usr/bin/python3 x.py")
        self.assertEqual(module.rule_pattern("Bash", "sudo make"), "sudo make")
        self.assertEqual(module.rule_pattern("Edit", "src/x.rs"), "src/x.rs")
        for command in ("rm -rf x", "sudo make", "curl u", "wget u",
                        "ssh h", "git push", "mkfs.ext4 /dev/sdz",
                        "dd if=/dev/zero of=/dev/sdz",
                        "cargo test | sh", "cargo test | tee /etc/x",
                        "cargo test && bash", "cargo test; rm x",
                        "cargo test > /etc/x", "cargo test >> ../x"):
            self.assertIsNotNone(module.rule_refusal("Bash", command,
                                                     "/work/p"),
                                 "%r must be refused" % command)
        for command in ("cargo test", "git status", "cargo test 2>&1",
                        "cargo test > target/out"):
            self.assertIsNone(module.rule_refusal("Bash", command, "/work/p"),
                              "%r should be allowed" % command)

    def test_a_rule_allows_without_a_presenter(self):
        approvals, clock, _requested, resolved = self.make()
        token = approvals.register("widget")
        first = approvals.create("s1", "permission", "Bash",
                                 "cargo test -p core", harness="claude",
                                 cwd="/work/p")
        approvals.shown(token, first.id)
        clock.advance(1)
        reply = approvals.decide_always(token, first.id)
        self.assertTrue(reply["allowed"], reply)
        self.assertEqual(reply["rule"]["match"], "cargo test")
        self.assertEqual(resolved[-1], (first.id, "allow", "widget"))
        approvals.unregister(token)

        # No presenter now: the next request with the same prefix is answered
        # by the rule, at once, and names the rule in Resolved.
        second = approvals.create("s1", "permission", "Bash",
                                  "cargo test --all", harness="claude",
                                  cwd="/work/p")
        self.assertEqual(resolved[-1], (second.id, "rule",
                                        reply["rule"]["id"]))
        # A different folder, harness or match is not covered.
        for harness, command, cwd in (
                ("claude", "cargo test --all", "/work/other"),
                ("codex", "cargo test --all", "/work/p"),
                ("claude", "cargo build", "/work/p")):
            request = approvals.create("s1", "permission", "Bash", command,
                                       harness=harness, cwd=cwd)
            self.assertEqual(resolved[-1], (request.id, "terminal",
                                            "terminal"))
        # And a refused command never uses the rule, whatever its prefix.
        refused = approvals.create("s1", "permission", "Bash",
                                   "cargo test; rm -rf x", harness="claude",
                                   cwd="/work/p")
        self.assertEqual(resolved[-1][1], "terminal")

        self.assertTrue(approvals.remove_rule(reply["rule"]["id"]))
        self.assertEqual(approvals.rules_json(), "[]")
        self.assertFalse(approvals.remove_rule(reply["rule"]["id"]))

    def test_typed_text_cleaning_and_bounds(self):
        module = load_mock_module()
        self.assertEqual(module.clean_answer_text("a\nb\tc"), "a b c")
        self.assertIsNone(module.clean_answer_text("\x07\x00"))
        self.assertIsNone(module.clean_answer_text("   "))
        self.assertEqual(len(module.clean_answer_text("x" * 3000)), 2000)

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
