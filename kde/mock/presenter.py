#!/usr/bin/python3
"""A throwaway presenter for approval work against coucoud-mock.

Registers itself on org.coucou.Approvals1, heartbeats every 2 s, marks every
Requested card Shown at once and prints it. With --decide or --answer it clicks
after --after seconds (never under 0.65 s, the contract's click guard), so the
full round trip can be watched without writing QML first.

    /usr/bin/python3 kde/mock/presenter.py --decide allow
    /usr/bin/python3 kde/mock/presenter.py --answer kde
    /usr/bin/python3 kde/mock/presenter.py --name org.coucou.DaemonMockTest

Only Gio/GLib from gi.repository is used.
"""

import argparse
import json
import sys

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

OBJECT_PATH = "/org/coucou/Daemon"
APPROVALS = "org.coucou.Approvals1"


class Presenter:
    def __init__(self, name, surface, decide, answer, after):
        self.name = name
        self.surface = surface
        self.decide = decide
        self.answer = answer
        self.after = max(0.65, after)
        self.conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.token = None
        self.loop = GLib.MainLoop()
        self.requests = {}

    def call(self, member, signature, values):
        reply = self.conn.call_sync(
            self.name, OBJECT_PATH, APPROVALS, member,
            GLib.Variant(signature, values), None,
            Gio.DBusCallFlags.NONE, 3000, None)
        return reply.unpack()

    def register(self):
        (self.token,) = self.call("RegisterPresenter", "(s)", (self.surface,))
        print("presenter token %s (surface %s)" % (self.token, self.surface),
              flush=True)
        GLib.timeout_add(2000, self.heartbeat)
        for member in ("Requested", "Resolved"):
            self.conn.signal_subscribe(
                None, APPROVALS, member, OBJECT_PATH, None,
                Gio.DBusSignalFlags.NONE, self.on_signal)

    def heartbeat(self):
        try:
            self.call("Heartbeat", "(s)", (self.token,))
        except GLib.Error as exc:
            print("heartbeat failed: %s (re-registering)" % exc.message,
                  flush=True)
            try:
                self.register()
            except GLib.Error as again:
                print("re-register failed: %s" % again.message, flush=True)
        return True

    def on_signal(self, _conn, _sender, _path, _iface, member, params):
        if member == "Resolved":
            request_id, outcome, by = params.unpack()
            print("resolved %s: %s (by %s)" % (request_id, outcome, by),
                  flush=True)
            self.requests.pop(request_id, None)
            return
        (raw,) = params.unpack()
        request = json.loads(raw)
        self.requests[request["id"]] = request
        print("requested %s [%s] %s: %s"
              % (request["id"], request["kind"], request["tool"],
                 request["command"] or "(question)"), flush=True)
        for question in request.get("questions") or []:
            print("  question: %s" % question.get("question"), flush=True)
            for option in question.get("options") or []:
                print("    - %s: %s" % (option.get("label"),
                                        option.get("description", "")),
                      flush=True)
        try:
            self.call("Shown", "(ss)", (self.token, request["id"]))
        except GLib.Error as exc:
            print("Shown failed: %s" % exc.message, flush=True)
            return
        if self.decide or self.answer:
            GLib.timeout_add(int(self.after * 1000), self.click,
                             request["id"], request["kind"])

    def click(self, request_id, kind):
        evidence = json.dumps({"surface": self.surface, "pointer": "mouse",
                               "msSinceShown": int(self.after * 1000),
                               "x": 0, "y": 0})
        try:
            if kind == "question" and self.answer:
                answers = {q["question"]: self.answer
                           for q in (self.requests.get(request_id) or {})
                           .get("questions", [])}
                (accepted,) = self.call(
                    "Answer", "(ssss)",
                    (self.token, request_id, json.dumps(answers), evidence))
                print("answer %s: accepted=%s" % (request_id, accepted),
                      flush=True)
            elif self.decide:
                (accepted,) = self.call(
                    "Decide", "(ssss)",
                    (self.token, request_id, self.decide, evidence))
                print("decide %s %s: accepted=%s"
                      % (request_id, self.decide, accepted), flush=True)
        except GLib.Error as exc:
            print("click failed: %s" % exc.message, flush=True)
        return False

    def run(self):
        self.register()
        try:
            self.loop.run()
        except KeyboardInterrupt:
            pass
        try:
            self.call("UnregisterPresenter", "(s)", (self.token,))
        except GLib.Error:
            pass


def main():
    parser = argparse.ArgumentParser(description="A presenter for coucoud-mock.")
    parser.add_argument("--name", default="org.coucou.Daemon")
    parser.add_argument("--surface", default="dev-presenter")
    parser.add_argument("--decide", choices=("allow", "deny"))
    parser.add_argument("--answer", metavar="LABEL",
                        help="answer a question with this option label")
    parser.add_argument("--after", type=float, default=1.0,
                        help="seconds to wait before clicking (min 0.65)")
    args = parser.parse_args()
    try:
        Presenter(args.name, args.surface, args.decide, args.answer,
                  args.after).run()
    except GLib.Error as exc:
        print("presenter: %s" % exc.message, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
