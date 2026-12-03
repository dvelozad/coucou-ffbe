#!/usr/bin/python3
"""coucoud-mock: a stand-in for coucoud that serves the frozen D-Bus contract.

It exists so UI work (the Plasma widget, the Coucou window) can start before the
real daemon is complete. It serves org.coucou.Daemon1, Sessions1, Approvals1 and
Harnesses1 on `org.coucou.Daemon` (or --name), object /org/coucou/Daemon, with
the introspection XML read from kde/dbus/ on every start so it cannot drift from
the contract.

    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario busy
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval --request-after 2
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario burst --burst-sessions 200

Every call is logged to stderr as one JSON line: method, caller executable and
arguments with text bodies reduced to lengths. Never pane text, never
environment values.

Only Gio/GLib from gi.repository is used; no pip packages.
"""

import argparse
import copy
import hashlib
import json
import os
import random
import signal
import sys
import time
import traceback
import uuid
import warnings
import xml.etree.ElementTree as ET
from datetime import datetime, timedelta, timezone

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
DBUS_DIR = os.path.normpath(os.path.join(HERE, "..", "dbus"))
DEFAULT_FIXTURE = os.path.join(HERE, "fixtures", "default.json")

CONTRACT = "1.0"
DEFAULT_NAME = "org.coucou.Daemon"
OBJECT_PATH = "/org/coucou/Daemon"

# Contract 1.0, "Behaviour the contract promises".
SHOWN_TIMEOUT = 0.8
CLICK_GUARD = 0.6
# Approvals1.xml: a presenter keeps its token alive with a Heartbeat every 5 s.
PRESENTER_TIMEOUT = 5.0
MAX_STEPS = 20

SCENARIOS = ("none", "calm", "busy", "approval", "question", "burst", "restart")

CALLER_CHECKED = {
    ("org.coucou.Daemon1", "SetSettings"),
    ("org.coucou.Sessions1", "Reply"),
    ("org.coucou.Sessions1", "SendKeys"),
    ("org.coucou.Sessions1", "DropFiles"),
    ("org.coucou.Sessions1", "Launch"),
    ("org.coucou.Approvals1", "Decide"),
    ("org.coucou.Approvals1", "Answer"),
    ("org.coucou.Harnesses1", "ApplyInstall"),
    ("org.coucou.Harnesses1", "ApplyRemove"),
}

SEND_KEYS = {"up", "down", "left", "right", "enter", "esc", "tab", "y", "n",
             "1", "2", "3", "4", "5", "6", "7", "8", "9"}

BUSY_STEPS = [
    "Read src/registry.rs",
    "Edit src/widget.qml",
    "Bash: cargo test -p coucou-widget",
    "Grep \"Changed\" kde/",
    "Write src/card.qml",
    "Bash: pytest -q",
    "Read kde/dbus/CONTRACT.md",
    "Edit kde/daemon/src/dbus.rs",
]
CALM_STEPS = ["Read README.md", "Edit notes.md", "Bash: make check", "Grep TODO"]
BUSY_FILES = ["src/widget.qml", "src/card.qml", "src/registry.rs", "in.gcmc",
              "analysis/fit_tail.py"]

# Synthetic, deliberately implausible commands: a UI developer reads them, they
# must never look like something a real agent just ran on this machine.
PERMISSIONS = [
    ("Bash", "cargo test --workspace"),
    ("Edit", "src/widget.qml"),
    ("WebFetch", "https://example.invalid/spec"),
    ("Bash", "rm -rf build/tmp-cache"),
]

QUESTIONS = [
    {"question": "Which branch should I target?", "multiSelect": False,
     "options": [
         {"label": "kde", "description": "The KDE rewrite"},
         {"label": "main", "description": "The shipping app"},
         {"label": "a new worktree", "description": "Try both in parallel"}]},
    {"question": "Which checks should run first?", "multiSelect": True,
     "options": [
         {"label": "unit tests", "description": "Fast, covers the registry"},
         {"label": "QML smoke test", "description": "Starts plasmawindowed"},
         {"label": "nothing yet", "description": "Inspect by hand first"}]},
]


def now_iso():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def iso_in(seconds):
    when = datetime.now(timezone.utc) + timedelta(seconds=float(seconds))
    return when.strftime("%Y-%m-%dT%H:%M:%SZ")


def die(message):
    print("coucoud-mock: %s" % message, file=sys.stderr, flush=True)
    raise SystemExit(2)


class MockError(Exception):
    """A fault that becomes org.coucou.Error.<kind> on the bus."""

    def __init__(self, kind, message):
        super().__init__(message)
        self.kind = kind
        self.message = message


class Request:
    """One approval or question. Mirrors CONTRACT.md's Request plus timers."""

    def __init__(self, rid, session, kind, tool, command, questions,
                 can_hand_back, ttl):
        self.id = rid
        self.session = session
        self.kind = kind
        self.tool = tool
        self.command = command
        self.questions = questions
        self.can_hand_back = bool(can_hand_back)
        self.created_at = now_iso()
        self.expires_at = iso_in(ttl)
        self.expires_mono = None  # set by Approvals.create from its own clock
        self.shown_at = None
        self.shown_token = None
        self.shown_deadline = None
        self.resolved = False
        self.outcome = None
        self.by = None

    def as_json(self):
        return {
            "id": self.id,
            "session": self.session,
            "kind": self.kind,
            "tool": self.tool,
            "command": self.command,
            "questions": self.questions,
            "createdAt": self.created_at,
            "expiresAt": self.expires_at,
            "canHandBack": self.can_hand_back,
        }


class Approvals:
    """The approval queue as a clock-driven state machine.

    Kept free of GLib so the timing rules can be tested directly: everything
    takes `now` (monotonic seconds) from the injected clock. The bus layer polls
    `tick`; the callbacks do the signalling and the session bookkeeping.
    """

    def __init__(self, requested, resolved, clock=time.monotonic):
        self._requested = requested
        self._resolved = resolved
        self._clock = clock
        self.requests = {}
        self.order = []
        self.presenters = {}
        self.seq = 0

    # -- presenters ---------------------------------------------------------
    def register(self, surface):
        self.seq += 1
        token = "p-%d-%s" % (self.seq, uuid.uuid4().hex[:8])
        self.presenters[token] = {"surface": surface, "last": self._clock()}
        return token

    def heartbeat(self, token):
        presenter = self.presenters.get(token)
        if presenter is None:
            return False
        presenter["last"] = self._clock()
        return True

    def unregister(self, token):
        return self.presenters.pop(token, None) is not None

    def presenter_alive(self, token, now=None):
        presenter = self.presenters.get(token)
        if presenter is None:
            return False
        now = self._clock() if now is None else now
        return now - presenter["last"] <= PRESENTER_TIMEOUT

    def live_presenters(self, now=None):
        now = self._clock() if now is None else now
        return {token: p for token, p in self.presenters.items()
                if now - p["last"] <= PRESENTER_TIMEOUT}

    # -- queue --------------------------------------------------------------
    def create(self, session, kind, tool, command="", questions=None, ttl=60.0,
               can_hand_back=True):
        now = self._clock()
        self.seq += 1
        request = Request("r-%d" % self.seq, session, kind, tool, command,
                          questions or [], can_hand_back, ttl)
        # The injected clock owns every deadline; Request only formats them.
        request.expires_mono = now + float(ttl)
        self.requests[request.id] = request
        self.order.append(request.id)
        # Announce first: without a surface the request is resolved immediately
        # below, but a late subscriber still sees that it existed.
        self._requested(request)
        if self.live_presenters(now):
            request.shown_deadline = now + SHOWN_TIMEOUT
        else:
            # No surface can show a card: back to the agent's terminal at once.
            self._resolve(request, "terminal", "terminal")
        return request

    def pending(self):
        return [self.requests[rid] for rid in self.order
                if not self.requests[rid].resolved]

    def shown(self, token, rid):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if not self.presenter_alive(token):
            raise MockError("Stale", "presenter token is not alive")
        if request.resolved:
            raise MockError("Stale", "request %s is already resolved" % rid)
        if request.shown_at is None:
            request.shown_at = self._clock()
            request.shown_token = token
        return True

    def decide(self, token, rid, decision):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if decision not in ("allow", "deny"):
            raise MockError("Invalid", "decision must be allow or deny")
        if not self.presenter_alive(token):
            return False
        if request.resolved or request.shown_at is None:
            return False
        if self._clock() - request.shown_at < CLICK_GUARD:
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, decision, surface)
        return True

    def answer(self, token, rid, answers):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if not isinstance(answers, dict) or not all(
                isinstance(k, str) and isinstance(v, str)
                for k, v in answers.items()):
            raise MockError("Invalid", "answers must be an object of strings")
        if request.kind != "question":
            raise MockError("Invalid", "request %s is not a question" % rid)
        if not self.presenter_alive(token):
            return False
        if request.resolved or request.shown_at is None:
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, "answered", surface)
        return True

    def hand_back(self, token, rid):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if request.resolved or request.shown_at is None:
            return False
        if not self.presenter_alive(token):
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, "terminal", surface)
        return True

    def tick(self):
        now = self._clock()
        for rid in list(self.order):
            request = self.requests.get(rid)
            if request is None or request.resolved:
                continue
            if (request.shown_at is None and request.shown_deadline is not None
                    and now >= request.shown_deadline):
                self._resolve(request, "terminal", "terminal")
                continue
            if now >= request.expires_mono:
                self._resolve(request, "expired", "")

    def _resolve(self, request, outcome, by):
        # Exactly once: every later call sees the flag and returns false.
        request.resolved = True
        request.outcome = outcome
        request.by = by
        self._resolved(request, outcome, by)


def load_fixture(path):
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError) as exc:
        die("cannot read fixture %s: %s" % (path, exc))
    if not isinstance(data, dict):
        die("fixture %s is not a JSON object" % path)
    snapshot = data.get("snapshot")
    if not isinstance(snapshot, dict):
        die("fixture has no snapshot object")
    for key in ("machines", "projects", "sessions", "pending"):
        if not isinstance(snapshot.get(key), list):
            die("fixture snapshot.%s must be a list" % key)
    if snapshot["pending"]:
        die("fixture snapshot.pending must be empty: the mock derives pending "
            "requests from its own approval queue")
    if not snapshot["sessions"]:
        die("fixture has no sessions")
    for session in snapshot["sessions"]:
        if not isinstance(session, dict) or not isinstance(session.get("id"), str):
            die("every fixture session needs a string id")
        if not isinstance(session.get("state"), str):
            die("session %s has no state" % session.get("id"))
    for machine in snapshot["machines"]:
        if not isinstance(machine, dict) or not isinstance(machine.get("id"), str):
            die("every fixture machine needs a string id")
    for harness in data.get("harnesses") or []:
        if not isinstance(harness, dict) or not isinstance(harness.get("id"), str):
            die("every fixture harness needs a string id")
    return data


def load_introspection(directory):
    """Build one node from kde/dbus/*.xml.

    Reading the contract's own XML is the point: a mock with a hand-written
    interface would drift the day the XML changes.
    """
    try:
        names = sorted(n for n in os.listdir(directory) if n.endswith(".xml"))
    except OSError as exc:
        die("cannot read %s: %s" % (directory, exc))
    interfaces = []
    for name in names:
        try:
            tree = ET.parse(os.path.join(directory, name))
        except (OSError, ET.ParseError) as exc:
            die("cannot parse %s: %s" % (name, exc))
        for element in tree.getroot().findall("interface"):
            interfaces.append(ET.tostring(element, encoding="unicode"))
    if not interfaces:
        die("no D-Bus interfaces found in %s" % directory)
    try:
        node = Gio.DBusNodeInfo.new_for_xml("<node>%s</node>" % "".join(interfaces))
    except GLib.Error as exc:
        die("introspection XML rejected: %s" % exc.message)
    wanted = {"org.coucou.Daemon1", "org.coucou.Sessions1",
              "org.coucou.Approvals1", "org.coucou.Harnesses1"}
    missing = wanted - {iface.name for iface in node.interfaces}
    if missing:
        die("contract XML lacks %s" % ", ".join(sorted(missing)))
    return node


def parse_json_object(text, what):
    try:
        value = json.loads(text)
    except (TypeError, ValueError):
        raise MockError("Invalid", "%s is not JSON" % what)
    if not isinstance(value, dict):
        raise MockError("Invalid", "%s must be a JSON object" % what)
    return value


def _str_arg(value, what):
    if not isinstance(value, str):
        raise MockError("Invalid", "%s must be a string" % what)
    return value


class Mock:
    def __init__(self, fixture, args):
        self.name = args.name
        self.scenario = args.scenario
        self.allow = [os.path.realpath(p) for p in (args.allow or [])]
        self.rng = random.Random(args.seed)
        self.request_after = args.request_after
        self.request_every = args.request_every
        self.request_expiry = args.expires
        self.burst_sessions = args.burst_sessions

        snapshot = copy.deepcopy(fixture["snapshot"])
        self.sessions = snapshot["sessions"]
        self.by_id = {s["id"]: s for s in self.sessions}
        self.machines = snapshot["machines"]
        self.projects = snapshot["projects"]
        self.harnesses = copy.deepcopy(fixture.get("harnesses") or [])
        self.settings = copy.deepcopy(fixture.get("settings") or {})
        self.companion = copy.deepcopy(fixture.get("companion") or {})
        self.history = copy.deepcopy(fixture.get("history") or [])
        self.revision = int(snapshot.get("revision") or 0)

        if self.request_after is None:
            self.request_after = 2.0 if self.scenario == "question" else 20.0
        if self.request_every is None:
            self.request_every = 30.0 if self.scenario == "question" else 20.0

        self.conn = None
        self.owner_id = None
        self.loop = None
        self.exit_code = 0
        self.started_epoch = int(time.time())
        self._unowning = False
        self._scenario_started = False
        self._callers = {}
        self._diff_seq = 20
        self._approval_index = 0
        self._burst_emitted = 0
        self._previous_states = {}
        self._methods = {}
        self.approvals = Approvals(self.on_requested, self.on_resolved)

    # -- logging ------------------------------------------------------------
    def log(self, event, **fields):
        record = {"ev": event, "t": round(time.time(), 3)}
        record.update(fields)
        print("MOCK " + json.dumps(record, separators=(",", ":"), sort_keys=True),
              file=sys.stderr, flush=True)

    def after(self, seconds, function):
        def fire():
            function()
            return False
        GLib.timeout_add(max(1, int(float(seconds) * 1000)), fire)

    # -- bus setup ----------------------------------------------------------
    def start(self):
        try:
            self.conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        except GLib.Error as exc:
            self.log("fatal", error="no session bus: %s" % exc.message)
            return False
        node = load_introspection(DBUS_DIR)
        for interface in node.interfaces:
            for method in interface.methods:
                self._methods.setdefault(method.name, set()).add(interface.name)
            try:
                # register_object is deprecated but this PyGObject has no
                # register_object_with_closures; the warning would only noise
                # up the log a UI developer reads.
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", DeprecationWarning)
                    self.conn.register_object(OBJECT_PATH, interface,
                                              self.on_method_call,
                                              self.on_get_property, None)
            except GLib.Error as exc:
                self.log("fatal", error="register %s: %s"
                         % (interface.name, exc.message))
                return False
        self.owner_id = Gio.bus_own_name_on_connection(
            self.conn, self.name, Gio.BusNameOwnerFlags.NONE,
            self.on_name_acquired, self.on_name_lost)
        # Shown timeouts and expiry run on a poll: one timer for all requests,
        # precise to 50 ms against an 800 ms deadline.
        GLib.timeout_add(50, self.approval_tick)
        self.log("start", name=self.name, scenario=self.scenario,
                 fixture_sessions=len(self.sessions),
                 caller_check=bool(self.allow))
        return True

    def on_name_acquired(self, _connection, _name):
        first = not self._scenario_started
        self._unowning = False
        self.log("name_acquired", name=self.name, first=first)
        if first:
            self._scenario_started = True
            self.start_scenario()
        else:
            # A UI sees the name reappear and takes a new Snapshot; bump the
            # revision so a UI that only reads TopologyChanged also refreshes.
            self.revision += 1
            self.emit_topology()

    def approval_tick(self):
        self.approvals.tick()
        return True

    def on_name_lost(self, _connection, _name):
        if self._unowning:
            self.log("name_lost", planned=True)
            return
        self.log("name_lost", planned=False)
        self.exit_code = 1
        if self.loop is not None:
            self.loop.quit()

    def stop(self, *_args):
        self.log("stop", emitted=self._burst_emitted)
        if self.loop is not None:
            self.loop.quit()

    # -- callers ------------------------------------------------------------
    def caller_info(self, sender):
        cached = self._callers.get(sender)
        if cached is not None:
            pid, exe = cached
        else:
            pid, exe = -1, ""
            if sender:
                try:
                    reply = self.conn.call_sync(
                        "org.freedesktop.DBus", "/org/freedesktop/DBus",
                        "org.freedesktop.DBus", "GetConnectionUnixProcessID",
                        GLib.Variant("(s)", (sender,)), None,
                        Gio.DBusCallFlags.NONE, 1000, None)
                    pid = int(reply.unpack()[0])
                except (GLib.Error, ValueError, TypeError):
                    pid = -1
            if pid > 0:
                try:
                    exe = os.readlink("/proc/%d/exe" % pid)
                except OSError:
                    exe = ""
            self._callers[sender] = (pid, exe)
        return {"sender": sender or "", "pid": pid, "exe": exe}

    def caller_allowed(self, caller):
        if not self.allow:
            return True
        return bool(caller["exe"]) and os.path.realpath(caller["exe"]) in self.allow

    # -- signal helpers -----------------------------------------------------
    def emit(self, interface, member, signature, values):
        try:
            self.conn.emit_signal(None, OBJECT_PATH, interface, member,
                                  GLib.Variant(signature, values))
        except GLib.Error as exc:
            self.log("emit_error", member=member, error=exc.message)

    def emit_changed(self, session):
        self.emit("org.coucou.Sessions1", "Changed", "(ss)",
                  (session["id"], json.dumps(session, separators=(",", ":"))))

    def emit_removed(self, session_id):
        self.emit("org.coucou.Sessions1", "Removed", "(s)", (session_id,))

    def emit_topology(self):
        self.emit("org.coucou.Sessions1", "TopologyChanged", "(t)",
                  (self.revision,))

    def emit_reaction(self, mood):
        self.emit("org.coucou.Daemon1", "Reaction", "(s)", (mood,))

    # -- approval callbacks -------------------------------------------------
    def on_requested(self, request):
        self.emit("org.coucou.Approvals1", "Requested", "(s)",
                  (json.dumps(request.as_json(), separators=(",", ":")),))
        session = self.by_id.get(request.session)
        if session is not None:
            self._previous_states[request.id] = (session.get("state"),
                                                 session.get("blockedOn"))
            session["state"] = "blocked"
            session["blockedOn"] = ("question" if request.kind == "question"
                                    else "approval")
            self.touch(session)
        self.emit_reaction("alert")

    def on_resolved(self, request, outcome, by):
        self.emit("org.coucou.Approvals1", "Resolved", "(sss)",
                  (request.id, outcome, by))
        session = self.by_id.get(request.session)
        previous = self._previous_states.pop(request.id, None)
        if session is not None and session.get("state") == "blocked":
            state, blocked_on = previous or ("working", None)
            session["state"] = state or "working"
            session["blockedOn"] = blocked_on
            self.touch(session)
        mood = {"allow": "happy", "deny": "gulp", "answered": "love",
                "expired": "dizzy", "terminal": "annoyed"}.get(outcome)
        if mood:
            self.emit_reaction(mood)

    # -- sessions -----------------------------------------------------------
    def touch(self, session, **changes):
        session.update(changes)
        session["lastActivity"] = now_iso()
        self.emit_changed(session)

    def append_step(self, session, kind, text):
        steps = session.setdefault("steps", [])
        steps.append({"at": now_iso(), "kind": kind, "text": text})
        if len(steps) > MAX_STEPS:
            del steps[:-MAX_STEPS]

    def session_or_404(self, session_id):
        session = self.by_id.get(_str_arg(session_id, "session"))
        if session is None:
            raise MockError("NotFound", "no session %s" % session_id)
        return session

    def reachable_sessions(self):
        reachable = {m["id"] for m in self.machines if m.get("reachable")}
        return [s for s in self.sessions
                if s.get("machine") in reachable and s.get("state") != "gone"]

    def next_diff_id(self):
        self._diff_seq += 1
        return self._diff_seq

    # -- scenarios ----------------------------------------------------------
    def start_scenario(self):
        self.log("scenario", name=self.scenario)
        if self.scenario == "calm":
            self.after(self.rng.uniform(1.0, 3.0), self.calm_step)
        elif self.scenario == "busy":
            self.start_busy()
        elif self.scenario == "approval":
            self.after(self.request_after, self.approval_step)
        elif self.scenario == "question":
            self.after(self.request_after, self.question_step)
        elif self.scenario == "burst":
            self.start_burst()
        elif self.scenario == "restart":
            self.start_restart()

    def calm_step(self):
        pool = self.reachable_sessions()
        if pool:
            session = self.rng.choice(pool)
            state = session.get("state")
            if state == "working":
                if self.rng.random() < 0.25:
                    session["state"] = "done"
                    session["seen"] = False
                    session["blockedOn"] = None
                else:
                    self.append_step(session, "tool", self.rng.choice(CALM_STEPS))
            elif state == "done":
                if not session.get("seen") and self.rng.random() < 0.5:
                    session["seen"] = True
                else:
                    session["state"] = "idle"
            elif state == "error":
                session["state"] = "idle"
                session["blockedOn"] = None
            else:
                session["state"] = "working"
                session["blockedOn"] = None
                self.append_step(session, "note", "session resumed")
            self.touch(session)
        self.after(self.rng.uniform(4.0, 9.0), self.calm_step)

    def start_busy(self):
        pool = self.reachable_sessions()
        for session in pool[:5]:
            session["state"] = "working"
            self.append_step(session, "note", "started: %s" % session.get("title", ""))
            self.touch(session)
        self.after(0.3, self.busy_step)

    def busy_step(self):
        working = [s for s in self.reachable_sessions()
                   if s.get("state") == "working"]
        if not working:
            # Keep a long busy run busy: promote a finished or idle session.
            pool = [s for s in self.reachable_sessions()
                    if s.get("state") != "blocked"]
            if pool:
                session = self.rng.choice(pool)
                session["state"] = "working"
                self.append_step(session, "note", "started: %s"
                                 % session.get("title", ""))
                self.touch(session)
            self.after(self.rng.uniform(0.5, 1.5), self.busy_step)
            return
        session = self.rng.choice(working)
        self.append_step(session, "tool", self.rng.choice(BUSY_STEPS))
        usage = session.get("usage")
        if isinstance(usage, dict):
            context = usage.get("contextPct")
            if isinstance(context, (int, float)):
                usage["contextPct"] = min(99, int(context) + self.rng.randint(0, 2))
        if self.rng.random() < 0.15:
            diffs = session.setdefault("diffs", [])
            diffs.append({"id": self.next_diff_id(),
                          "file": self.rng.choice(BUSY_FILES),
                          "added": self.rng.randint(1, 20),
                          "removed": self.rng.randint(0, 6)})
            if len(diffs) > 5:
                del diffs[:-5]
        if self.rng.random() < 0.02:
            session["state"] = "done"
            session["seen"] = False
        self.touch(session)
        self.after(self.rng.uniform(0.25, 0.55), self.busy_step)

    def approval_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            tool, command = PERMISSIONS[self._approval_index % len(PERMISSIONS)]
            self._approval_index += 1
            self.approvals.create(session["id"], "permission", tool, command,
                                  ttl=self.request_expiry)
        self.after(self.request_every, self.approval_step)

    def question_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            self.approvals.create(session["id"], "question", "AskUserQuestion",
                                  "", questions=copy.deepcopy(QUESTIONS),
                                  ttl=self.request_expiry)
        self.after(self.request_every, self.question_step)

    def start_burst(self):
        harnesses = ["claude", "fcc-claude", "codex", "opencode", "agy"]
        labels = {"claude": "Claude Code", "fcc-claude": "Claude (fcc)",
                  "codex": "Codex", "opencode": "OpenCode", "agy": "Antigravity"}
        states = ["working", "working", "idle", "done"]
        units = ["u206003007", "u100008806", "u100046107", None]
        old_ids = [s["id"] for s in self.sessions]
        sessions = []
        for index in range(self.burst_sessions):
            harness = harnesses[index % len(harnesses)]
            workspace = "w%d" % (index % 8 + 1)
            sessions.append({
                "id": "local/%s/b%04d" % (harness, index),
                "machine": "local",
                "harness": harness,
                "harnessLabel": labels[harness],
                "kind": harness,
                "nativeId": "b%04d" % index,
                "pane": {"id": "%s:p%d" % (workspace, index % 4 + 1),
                         "workspace": workspace,
                         "tab": "%s:t1" % workspace},
                "project": "coucou" if index % 2 else "vecs",
                "title": "burst session %03d" % index,
                "cwd": "/home/dev/src/burst",
                "model": "mock-model",
                "state": states[index % len(states)],
                "blockedOn": None,
                "seen": index % 3 != 0,
                "startedAt": now_iso(),
                "lastActivity": now_iso(),
                "steps": [{"at": now_iso(), "kind": "tool",
                           "text": "step %d" % k} for k in range(3)],
                "diffs": [],
                "usage": {"contextPct": index % 100, "planPct": (index * 7) % 100,
                          "resetsAt": iso_in(3600)},
                "unit": units[index % len(units)],
                "sources": ["herdr"],
            })
        self.sessions = sessions
        self.by_id = {s["id"]: s for s in sessions}
        for session_id in old_ids:
            self.emit_removed(session_id)
        self.revision += 1
        self.emit_topology()
        for session in self.sessions:
            self.emit_changed(session)

        def tick():
            if not self.sessions:
                return False
            session = self.rng.choice(self.sessions)
            session["state"] = self.rng.choice(["working", "working", "idle", "done"])
            self.append_step(session, "tool", self.rng.choice(BUSY_STEPS))
            usage = session["usage"]
            usage["contextPct"] = min(99, usage["contextPct"] + 1)
            self.touch(session)
            self._burst_emitted += 1
            return True

        def report():
            self.log("rate", changes=self._burst_emitted, sessions=len(self.sessions))
            return True

        GLib.timeout_add(20, tick)  # 50 changes per second
        GLib.timeout_add(5000, report)

    def start_restart(self):
        def drop():
            self.log("scenario", action="drop_name")
            self._unowning = True
            if self.owner_id is not None:
                Gio.bus_unown_name(self.owner_id)
                self.owner_id = None

        def reclaim():
            self.log("scenario", action="reclaim_name")
            self.owner_id = Gio.bus_own_name_on_connection(
                self.conn, self.name, Gio.BusNameOwnerFlags.NONE,
                self.on_name_acquired, self.on_name_lost)

        self.after(6.0, drop)
        self.after(10.0, reclaim)

    # -- method dispatch ----------------------------------------------------
    def on_method_call(self, conn, sender, path, interface, member, params,
                       invocation):
        caller = self.caller_info(sender)
        self.log("call", iface=interface, method=member, caller=caller,
                 args=self.safe_args(member, params))
        handler = getattr(self, "h_" + member, None)
        if handler is None or interface not in self._methods.get(member, ()):
            self.fail(invocation, "Invalid", "unknown method %s.%s"
                      % (interface, member))
            return
        try:
            if (interface, member) in CALLER_CHECKED and not self.caller_allowed(caller):
                self.log("refused", method=member, exe=caller["exe"])
                raise MockError("Refused", "caller %s is not allowed"
                                % (caller["exe"] or "unknown"))
            handler(params, invocation, caller)
        except MockError as exc:
            self.fail(invocation, exc.kind, exc.message)
        except Exception:  # never let one bad call kill a long-running mock
            self.log("internal_error", method=member,
                     trace=traceback.format_exc().replace("\n", " | "))
            self.fail(invocation, "Unavailable", "mock internal error")

    def fail(self, invocation, kind, message):
        try:
            invocation.return_dbus_error("org.coucou.Error." + kind, message)
        except GLib.Error:
            pass

    def safe_args(self, member, params):
        """Arguments for the log, with text bodies reduced to lengths."""
        try:
            args = params.unpack()
        except Exception:
            return {}
        try:
            if member == "RegisterPresenter":
                return {"surface": args[0]}
            if member in ("Heartbeat", "Shown"):
                return {"token": args[0], "request": args[1] if len(args) > 1 else None}
            if member in ("Decide", "Answer"):
                evidence = args[3] if len(args) > 3 else ""
                try:
                    ev = json.loads(evidence)
                    ev = {k: ev.get(k) for k in ("surface", "pointer",
                                                 "msSinceShown")}
                except (TypeError, ValueError):
                    ev = {"bytes": len(str(evidence))}
                if member == "Answer":
                    try:
                        answers = sorted(json.loads(args[2]).keys())
                    except (TypeError, ValueError):
                        answers = []
                    return {"token": args[0], "request": args[1],
                            "questions": answers, "evidence": ev}
                return {"token": args[0], "request": args[1],
                        "decision": args[2], "evidence": ev}
            if member in ("Get", "Focus", "MarkSeen"):
                return {"session": args[0]}
            if member == "ReadScreen":
                return {"session": args[0], "lines": args[1]}
            if member == "Reply":
                return {"session": args[0], "textChars": len(str(args[1])),
                        "submit": args[2]}
            if member == "SendKeys":
                return {"session": args[0], "keys": list(args[1])}
            if member == "DropFiles":
                return {"session": args[0], "files": len(args[1])}
            if member == "Launch":
                try:
                    request = json.loads(args[0])
                except (TypeError, ValueError):
                    return {"bytes": len(str(args[0]))}
                return {"harness": request.get("harness"),
                        "machine": request.get("machine"),
                        "project": request.get("project"),
                        "workspace": request.get("workspace"),
                        "promptChars": len(str(request.get("prompt") or ""))}
            if member == "Resume":
                return {"history": args[0]}
            if member == "History":
                return {"queryChars": len(str(args[0])), "limit": args[1]}
            if member == "SetSettings":
                try:
                    keys = sorted(json.loads(args[0]).keys())
                except (TypeError, ValueError):
                    keys = []
                return {"keys": keys}
            if member in ("PreviewInstall", "ApplyInstall",
                          "PreviewRemove", "ApplyRemove"):
                return {"harness": args[0],
                        "fingerprint": args[1] if len(args) > 1 else None}
            return {}
        except (IndexError, TypeError):
            return {}

    def on_get_property(self, conn, sender, path, interface, prop):
        if interface == "org.coucou.Daemon1" and prop == "ContractVersion":
            return GLib.Variant("s", CONTRACT)
        return None

    def return_json(self, invocation, value):
        invocation.return_value(GLib.Variant(
            "(s)", (json.dumps(value, separators=(",", ":")),)))

    # -- Daemon1 ------------------------------------------------------------
    def h_Status(self, params, invocation, caller):
        self.return_json(invocation, {
            "version": "0.1.0-mock",
            "contract": CONTRACT,
            "started": self.started_epoch,
            "herdr": {"connected": True, "protocol": 1,
                      "machines": [{"id": m["id"], "label": m["label"],
                                    "reachable": m.get("reachable", False)}
                                   for m in self.machines]},
            "relay": {"listening": True},
            "presenters": len(self.approvals.live_presenters()),
            "hex": {"running": False},
        })

    def h_GetSettings(self, params, invocation, caller):
        self.return_json(invocation, self.settings)

    def h_SetSettings(self, params, invocation, caller):
        changes = parse_json_object(params.unpack()[0], "changes")
        unknown = sorted(key for key in changes if key not in self.settings)
        if unknown:
            raise MockError("Invalid", "key not settable: %s" % unknown[0])
        self.settings.update(changes)
        self.emit("org.coucou.Daemon1", "SettingsChanged", "(s)",
                  (json.dumps(self.settings, separators=(",", ":")),))
        self.return_json(invocation, self.settings)

    def h_Companion(self, params, invocation, caller):
        pending = bool(self.approvals.pending())
        working = any(s.get("state") == "working" for s in self.sessions)
        state = "blocked" if pending else ("working" if working else "idle")
        mood = ("alert" if pending else ("happy" if working else "sleep"))
        self.return_json(invocation, {
            "state": state,
            "mood": mood,
            "companion": self.companion.get("companion") or {},
            "units": {s["id"]: s["unit"] for s in self.sessions if s.get("unit")},
        })

    # -- Sessions1 ----------------------------------------------------------
    def h_Snapshot(self, params, invocation, caller):
        self.return_json(invocation, {
            "contract": CONTRACT,
            "revision": self.revision,
            "machines": self.machines,
            "projects": self.projects,
            "sessions": self.sessions,
            "pending": [r.as_json() for r in self.approvals.pending()],
        })

    def h_Get(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        self.return_json(invocation, session)

    def h_ReadScreen(self, params, invocation, caller):
        session_id, lines = params.unpack()
        session = self.session_or_404(session_id)
        count = max(0, min(int(lines), 200))
        # Synthetic terminal text: the steps the fixture already holds. The
        # daemon never logs this; the mock does not either.
        text = ["$ %s" % session.get("title", "session")]
        for step in session.get("steps", [])[-count:]:
            text.append("%s: %s" % (step.get("kind", "?"), step.get("text", "")))
        text.append("")
        text.append("(mock terminal for %s)" % session_id)
        invocation.return_value(GLib.Variant("(s)", ("\n".join(text),)))

    def h_Focus(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        self.log("focus", session=session["id"], pane=(session.get("pane") or {}).get("id"))
        invocation.return_value(None)

    def h_Reply(self, params, invocation, caller):
        session_id, text, submit = params.unpack()
        session = self.session_or_404(session_id)
        text = _str_arg(text, "text")
        session["state"] = "working"
        session["blockedOn"] = None
        self.append_step(session, "prompt", text[:80])
        self.touch(session)
        invocation.return_value(None)

    def h_SendKeys(self, params, invocation, caller):
        session_id, keys = params.unpack()
        session = self.session_or_404(session_id)
        bad = [k for k in keys if k not in SEND_KEYS]
        if bad:
            raise MockError("Invalid", "unsupported key %s" % bad[0])
        self.append_step(session, "keys", " ".join(keys))
        self.touch(session)
        invocation.return_value(None)

    def h_DropFiles(self, params, invocation, caller):
        session_id, paths = params.unpack()
        session = self.session_or_404(session_id)
        if not isinstance(paths, list):
            raise MockError("Invalid", "paths must be a list")
        self.append_step(session, "files", "%d file(s) dropped" % len(paths))
        self.touch(session)
        invocation.return_value(None)

    def h_Launch(self, params, invocation, caller):
        request = parse_json_object(params.unpack()[0], "request")
        harness_id = _str_arg(request.get("harness"), "harness")
        harness = next((h for h in self.harnesses if h["id"] == harness_id), None)
        if harness is None:
            raise MockError("NotFound", "no harness %s" % harness_id)
        machine = request.get("machine") or "local"
        workspace = request.get("workspace") or "w1"
        project = request.get("project")
        cwd = request.get("cwd")
        for field, value in (("machine", machine), ("workspace", workspace)):
            if not isinstance(value, str):
                raise MockError("Invalid", "%s must be a string" % field)
        if not any(m["id"] == machine for m in self.machines):
            raise MockError("NotFound", "no machine %s" % machine)
        if project is not None and not isinstance(project, str):
            raise MockError("Invalid", "project must be a string or null")
        if cwd is not None and not isinstance(cwd, str):
            raise MockError("Invalid", "cwd must be a string or null")
        native = "mock-" + uuid.uuid4().hex[:8]
        session_id = "%s/%s/%s" % (machine, harness_id, native)
        session = {
            "id": session_id,
            "machine": machine,
            "harness": harness_id,
            "harnessLabel": harness.get("label", harness_id),
            "kind": harness.get("kind", harness_id),
            "nativeId": native,
            "pane": {"id": "%s:p%d" % (workspace, len(self.sessions) + 1),
                     "workspace": workspace, "tab": "%s:t1" % workspace},
            "project": project,
            "title": str(request.get("prompt") or "New session")[:80],
            "cwd": cwd,
            "model": None,
            "state": "working",
            "blockedOn": None,
            "seen": True,
            "startedAt": now_iso(),
            "lastActivity": now_iso(),
            "steps": [{"at": now_iso(), "kind": "note", "text": "launched"}],
            "diffs": [],
            "usage": None,
            "unit": None,
            "sources": ["hook"],
        }
        self.sessions.append(session)
        self.by_id[session_id] = session
        self.emit_changed(session)
        invocation.return_value(GLib.Variant("(s)", (session_id,)))

    def h_Resume(self, params, invocation, caller):
        history_id = _str_arg(params.unpack()[0], "history_id")
        item = next((h for h in self.history if h.get("id") == history_id), None)
        if item is None:
            raise MockError("NotFound", "no history item %s" % history_id)
        if not item.get("resumable"):
            raise MockError("Invalid", "history item %s is not resumable" % history_id)
        request = {"harness": item.get("harness"), "machine": "local",
                   "project": item.get("project"), "cwd": item.get("cwd"),
                   "workspace": "w1", "prompt": item.get("title")}
        fake_params = GLib.Variant("(s)", (json.dumps(request),))
        self.h_Launch(fake_params, invocation, caller)
        return

    def h_History(self, params, invocation, caller):
        query, limit = params.unpack()
        needle = str(query).lower()
        limit = max(0, min(int(limit) or 20, 100))
        items = [item for item in self.history
                 if not needle or needle in (item.get("title") or "").lower()
                 or needle in (item.get("cwd") or "").lower()]
        self.return_json(invocation, {"items": items[:limit],
                                      "more": len(items) > limit})

    def h_MarkSeen(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        if not session.get("seen"):
            session["seen"] = True
            self.touch(session)
        invocation.return_value(None)

    # -- Approvals1 ---------------------------------------------------------
    def h_Pending(self, params, invocation, caller):
        self.return_json(invocation,
                         [r.as_json() for r in self.approvals.pending()])

    def h_RegisterPresenter(self, params, invocation, caller):
        surface = _str_arg(params.unpack()[0], "surface")[:64]
        token = self.approvals.register(surface)
        invocation.return_value(GLib.Variant("(s)", (token,)))

    def h_Heartbeat(self, params, invocation, caller):
        token = params.unpack()[0]
        if not self.approvals.heartbeat(token):
            raise MockError("Stale", "unknown presenter token")
        invocation.return_value(None)

    def h_UnregisterPresenter(self, params, invocation, caller):
        self.approvals.unregister(params.unpack()[0])
        invocation.return_value(None)

    def h_Shown(self, params, invocation, caller):
        token, request_id = params.unpack()
        self.approvals.shown(token, request_id)
        invocation.return_value(None)

    def h_Decide(self, params, invocation, caller):
        token, request_id, decision, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        accepted = self.approvals.decide(token, request_id, decision)
        self.log("decide", request=request_id, decision=decision,
                 accepted=accepted, exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (accepted,)))

    def h_Answer(self, params, invocation, caller):
        token, request_id, answers, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        accepted = self.approvals.answer(token, request_id,
                                         parse_json_object(answers, "answers"))
        self.log("answer", request=request_id, accepted=accepted,
                 exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (accepted,)))

    def h_HandBack(self, params, invocation, caller):
        token, request_id = params.unpack()
        accepted = self.approvals.hand_back(token, request_id)
        self.log("hand_back", request=request_id, accepted=accepted)
        invocation.return_value(None)

    # -- Harnesses1 ---------------------------------------------------------
    def h_List(self, params, invocation, caller):
        self.return_json(invocation, self.harnesses)

    def harness_or_404(self, harness_id):
        harness = next((h for h in self.harnesses
                        if h["id"] == _str_arg(harness_id, "harness")), None)
        if harness is None:
            raise MockError("NotFound", "no harness %s" % harness_id)
        return harness

    def plan(self, harness, install):
        target = "installed" if install else "missing"
        config = harness.get("configDir") or "~/.config"
        path = config + "/hooks.json"
        fingerprint = "sha256:" + hashlib.sha256(
            ("%s|%s|%s" % (harness["id"], harness.get("hooks"), target))
            .encode("utf-8")).hexdigest()
        if install:
            diff = ("--- a/%s\n+++ b/%s\n@@ -1,4 +1,8 @@\n {\n"
                    "   \"hooks\": {\n+    \"PermissionRequest\": [\n"
                    "+      {\"command\": \"/usr/libexec/coucou/coucou-hook\"}\n"
                    "+    ],\n     %s\n   }\n }\n"
                    % (path, path, "…other entries kept…"))
        else:
            diff = ("--- a/%s\n+++ b/%s\n@@ -1,8 +1,4 @@\n {\n"
                    "   \"hooks\": {\n-    \"PermissionRequest\": [\n"
                    "-      {\"command\": \"/usr/libexec/coucou/coucou-hook\"}\n"
                    "-    ],\n     %s\n   }\n }\n"
                    % (path, path, "…other entries kept…"))
        return {
            "harness": harness["id"],
            "fingerprint": fingerprint,
            "files": [{"path": path, "exists": True,
                       "backup": path + ".coucou-" + now_iso().replace(":", "-"),
                       "diff": diff}],
            "keeps": list(harness.get("otherHooks") or []),
        }

    def h_PreviewInstall(self, params, invocation, caller):
        harness = self.harness_or_404(params.unpack()[0])
        self.return_json(invocation, self.plan(harness, install=True))

    def h_ApplyInstall(self, params, invocation, caller):
        harness_id, fingerprint = params.unpack()
        harness = self.harness_or_404(harness_id)
        plan = self.plan(harness, install=True)
        if fingerprint != plan["fingerprint"]:
            raise MockError("Stale", "fingerprint does not match the plan")
        harness["hooks"] = "installed"
        self.emit("org.coucou.Harnesses1", "Changed", "()", ())
        self.return_json(invocation, harness)

    def h_PreviewRemove(self, params, invocation, caller):
        harness = self.harness_or_404(params.unpack()[0])
        if harness.get("hooks") != "installed":
            raise MockError("Invalid", "hooks are not installed")
        self.return_json(invocation, self.plan(harness, install=False))

    def h_ApplyRemove(self, params, invocation, caller):
        harness_id, fingerprint = params.unpack()
        harness = self.harness_or_404(harness_id)
        if harness.get("hooks") != "installed":
            raise MockError("Invalid", "hooks are not installed")
        plan = self.plan(harness, install=False)
        if fingerprint != plan["fingerprint"]:
            raise MockError("Stale", "fingerprint does not match the plan")
        harness["hooks"] = "missing"
        self.emit("org.coucou.Harnesses1", "Changed", "()", ())
        self.return_json(invocation, harness)


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="A mock coucoud serving the frozen D-Bus contract.")
    parser.add_argument("--name", default=DEFAULT_NAME,
                        help="bus name (default %s)" % DEFAULT_NAME)
    parser.add_argument("--fixture", default=DEFAULT_FIXTURE,
                        help="fixture JSON (default fixtures/default.json)")
    parser.add_argument("--scenario", choices=SCENARIOS, default="none",
                        help="timed behaviour to run (default none: static)")
    parser.add_argument("--request-after", type=float, default=None,
                        help="seconds before the first approval/question")
    parser.add_argument("--request-every", type=float, default=None,
                        help="seconds between approval/question requests")
    parser.add_argument("--expires", type=float, default=60.0,
                        help="seconds before a request expires (default 60)")
    parser.add_argument("--burst-sessions", type=int, default=200,
                        help="sessions in --scenario burst (default 200)")
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--allow", action="append", default=[],
                        metavar="EXE",
                        help="caller-checked methods accept only this executable "
                             "(repeatable; default: accept every caller and log it)")
    args = parser.parse_args(argv)
    if args.request_every is not None and args.request_every <= 0:
        parser.error("--request-every must be positive")
    if args.request_after is not None and args.request_after < 0:
        parser.error("--request-after must not be negative")
    if args.expires <= 0:
        parser.error("--expires must be positive")
    if args.burst_sessions < 0:
        parser.error("--burst-sessions must not be negative")

    fixture = load_fixture(args.fixture)
    mock = Mock(fixture, args)
    loop = GLib.MainLoop()
    mock.loop = loop

    signal.signal(signal.SIGINT, mock.stop)
    signal.signal(signal.SIGTERM, mock.stop)

    if not mock.start():
        return 1
    loop.run()
    return mock.exit_code


if __name__ == "__main__":
    sys.exit(main())
