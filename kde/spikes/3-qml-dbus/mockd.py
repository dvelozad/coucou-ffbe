#!/usr/bin/python3
"""Spike 3 mock daemon.

Owns org.coucou.Spike3 on the session bus and serves /org/coucou/Sessions with
interface org.coucou.Sessions1.  Throwaway code: JSON on stdout, one job only.

  Snapshot() -> s              JSON: {"sessions": [...], "server_ts": ms}
  SnapshotTyped() -> aa{sv}    same data, typed
  Reply(s id, s text) -> b
  Decide(s request, s decision) -> b
                               logs the caller (unique name, pid, exe) and
                               accepts only executables in --allow
  signal Changed(s id, s json) and ChangedTyped(a{sv})
"""

import argparse
import json
import os
import random
import signal
import sys
import time

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib

BUS_NAME = "org.coucou.Spike3"
OBJ_PATH = "/org/coucou/Sessions"
IFACE = "org.coucou.Sessions1"

STATES = ["idle", "working", "waiting", "done", "error"]
HARNESSES = ["claude", "fcc-claude", "codex", "opencode", "agy"]

INTROSPECTION = """<node>
  <interface name="org.coucou.Sessions1">
    <method name="Snapshot"><arg type="s" direction="out"/></method>
    <method name="SnapshotTyped"><arg type="aa{sv}" direction="out"/></method>
    <method name="Reply">
      <arg type="s" direction="in"/><arg type="s" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="Decide">
      <arg type="s" direction="in"/><arg type="s" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="Stats"><arg type="a{sv}" direction="out"/></method>
    <method name="Log"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
    <method name="AddInt">
      <arg type="i" direction="in"/><arg type="i" direction="in"/>
      <arg type="i" direction="out"/>
    </method>
    <method name="EchoVariant">
      <arg type="v" direction="in"/><arg type="v" direction="out"/>
    </method>
    <method name="EchoDict">
      <arg type="a{sv}" direction="in"/><arg type="a{sv}" direction="out"/>
    </method>
    <signal name="Changed"><arg type="s"/><arg type="s"/></signal>
    <signal name="ChangedTyped"><arg type="a{sv}"/></signal>
  </interface>
</node>"""


def now_ms():
    return time.time() * 1000.0


def wrap(value):
    """Wrap a native Python value in a GLib.Variant for an a{sv}/v reply."""
    if isinstance(value, GLib.Variant):
        return value
    if isinstance(value, bool):
        return GLib.Variant("b", value)
    if isinstance(value, int):
        return GLib.Variant("i", value)
    if isinstance(value, float):
        return GLib.Variant("d", value)
    if isinstance(value, (list, tuple)):
        return GLib.Variant("as", [str(v) for v in value])
    return GLib.Variant("s", str(value))


class Session:
    __slots__ = ("id", "machine", "workspace", "label", "harness", "state", "steps", "rev")

    def __init__(self, i):
        self.id = f"s-{i:03d}"
        self.machine = f"m{i % 3}"
        self.workspace = f"ws-{i % 4}"
        self.label = f"session {i}"
        self.harness = HARNESSES[i % len(HARNESSES)]
        self.state = STATES[i % 4]
        self.steps = [f"step {i}.{k}" for k in range(3)]
        self.rev = 0

    def as_dict(self):
        return {
            "id": self.id,
            "machine": self.machine,
            "workspace": self.workspace,
            "label": self.label,
            "harness": self.harness,
            "state": self.state,
            "steps": list(self.steps),
            "rev": self.rev,
        }


class Daemon:
    def __init__(self, nsessions, rate, allow, log_path):
        self.sessions = [Session(i) for i in range(nsessions)]
        self.by_id = {s.id: s for s in self.sessions}
        self.rate = rate
        self.allow = [os.path.realpath(p) for p in allow]
        self.log_path = log_path
        self.conn = None
        self.seq = 0
        self.emitted = 0
        self.t0 = time.monotonic()
        self.last_report = self.t0
        self.node = Gio.DBusNodeInfo.new_for_xml(INTROSPECTION)
        self.reg_id = None

    # ── helpers ─────────────────────────────────────────────────────────────
    def log(self, **kw):
        kw.setdefault("t", round(time.time() * 1000.0, 3))
        line = json.dumps(kw, separators=(",", ":"), sort_keys=True)
        print(f"MOCK {line}", flush=True)
        if self.log_path:
            with open(self.log_path, "a", encoding="utf-8") as fh:
                fh.write(line + "\n")

    def emit(self, sig, sig_args):
        try:
            self.conn.emit_signal(None, OBJ_PATH, IFACE, sig, sig_args)
        except GLib.Error as exc:
            self.log(ev="emit_error", sig=sig, err=exc.message)

    # ── bus plumbing ────────────────────────────────────────────────────────
    def on_bus_acquired(self, conn, name):
        self.conn = conn
        self.reg_id = conn.register_object(
            OBJ_PATH, self.node.interfaces[0], self.on_call, None, None
        )
        self.log(ev="bus_acquired", nsessions=len(self.sessions), rate=self.rate,
                 allow=self.allow)
        GLib.timeout_add(int(1000.0 / self.rate), self.tick)

    def on_name_lost(self, conn, name):
        self.log(ev="name_lost")

    def caller_info(self, invocation):
        sender = invocation.get_sender() or ""
        pid = -1
        exe = "unknown"
        try:
            res = self.conn.call_sync(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetConnectionUnixProcessID",
                GLib.Variant("(s)", (sender,)),
                None,
                Gio.DBusCallFlags.NONE,
                2000,
                None,
            )
            pid = res.unpack()[0]
        except GLib.Error as exc:
            pid = -1
            exe = f"pid-err:{exc.message}"
        if pid > 0:
            try:
                exe = os.readlink(f"/proc/{pid}/exe")
            except OSError as exc:
                exe = f"exe-err:{exc.strerror}"
        return sender, pid, exe

    def on_call(self, conn, sender, path, iface, member, params, invocation):
        if member == "Snapshot":
            payload = {"sessions": [s.as_dict() for s in self.sessions],
                       "server_ts": now_ms()}
            invocation.return_value(GLib.Variant("(s)", (json.dumps(payload),)))
        elif member == "SnapshotTyped":
            invocation.return_value(GLib.Variant("(aa{sv})", ([self.typed(s) for s in self.sessions],)))
        elif member == "Reply":
            sid, text = params.unpack()
            known = sid in self.by_id
            self.log(ev="reply", id=sid, text=text[:40], known=known)
            invocation.return_value(GLib.Variant("(b)", (known,)))
        elif member == "Decide":
            request, decision = params.unpack()
            bus_name, pid, exe = self.caller_info(invocation)
            allowed = exe in self.allow
            self.log(ev="decide", request=request, decision=decision,
                     sender=bus_name, pid=pid, exe=exe, allowed=allowed)
            invocation.return_value(GLib.Variant("(b)", (allowed,)))
        elif member == "Stats":
            uptime = time.monotonic() - self.t0
            invocation.return_value(GLib.Variant("(a{sv})", ({
                "emitted": GLib.Variant("t", self.emitted),
                "seq": GLib.Variant("t", self.seq),
                "uptime_s": GLib.Variant("d", uptime),
                "socket": GLib.Variant("s", self.log_path or ""),
            },)))
        elif member == "Log":
            (line,) = params.unpack()
            self.log(ev="qml", line=line)
            invocation.return_value(GLib.Variant("(b)", (True,)))
        elif member == "AddInt":
            a, b = params.unpack()
            invocation.return_value(GLib.Variant("(i)", (a + b,)))
        elif member == "EchoVariant":
            (value,) = params.unpack()
            self.log(ev="echo_variant", kind=type(value).__name__,
                     value=str(value)[:80])
            invocation.return_value(GLib.Variant("(v)", (wrap(value),)))
        elif member == "EchoDict":
            (value,) = params.unpack()
            self.log(ev="echo_dict", keys=sorted(value.keys()))
            invocation.return_value(GLib.Variant("(a{sv})",
                                                ({k: wrap(v) for k, v in value.items()},)))
        else:
            invocation.return_dbus_error("org.coucou.Error.Unknown", member)

    def typed(self, s, extras=None):
        d = {
            "id": GLib.Variant("s", s.id),
            "machine": GLib.Variant("s", s.machine),
            "workspace": GLib.Variant("s", s.workspace),
            "label": GLib.Variant("s", s.label),
            "harness": GLib.Variant("s", s.harness),
            "state": GLib.Variant("s", s.state),
            "steps": GLib.Variant("as", s.steps),
            "rev": GLib.Variant("u", s.rev),
        }
        if extras:
            d.update(extras)
        return d

    def tick(self):
        # One random session per tick: new state and rev, then both signals.
        if not self.sessions:
            return GLib.SOURCE_CONTINUE
        s = random.choice(self.sessions)
        s.rev += 1
        s.state = random.choice(STATES)
        s.steps = [f"{s.harness} {k}:{s.state}" for k in range(3)]
        self.seq += 1
        self.emitted += 1
        payload = {
            "id": s.id,
            "state": s.state,
            "steps": list(s.steps),
            "rev": s.rev,
            "seq": self.seq,
            "ts": round(now_ms(), 3),
        }
        self.emit("Changed", GLib.Variant("(ss)", (s.id, json.dumps(payload))))
        self.emit("ChangedTyped", GLib.Variant("(a{sv})", (self.typed(s, {
            "seq": GLib.Variant("t", self.seq),
            "ts": GLib.Variant("d", payload["ts"]),
        }),)))
        now = time.monotonic()
        if now - self.last_report >= 5.0:
            dt = now - self.last_report
            self.log(ev="rate", emitted=self.emitted, seq=self.seq,
                     hz=round((self.emitted * 1.0) / max(now - self.t0, 1e-9), 1),
                     win_hz=round(1.0 / max(dt, 1e-9), 1))
            self.last_report = now
        return GLib.SOURCE_CONTINUE


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sessions", type=int, default=50)
    ap.add_argument("--rate", type=float, default=10.0)
    ap.add_argument("--allow", action="append", default=[],
                    help="executable path allowed to call Decide (repeatable)")
    ap.add_argument("--log", default="")
    args = ap.parse_args()

    daemon = Daemon(args.sessions, args.rate, args.allow, args.log)
    loop = GLib.MainLoop()

    def on_sig(_sig, _frm):
        daemon.log(ev="stop", emitted=daemon.emitted, seq=daemon.seq)
        loop.quit()

    signal.signal(signal.SIGTERM, on_sig)
    signal.signal(signal.SIGINT, on_sig)

    Gio.bus_own_name(
        Gio.BusType.SESSION, BUS_NAME, Gio.BusNameOwnerFlags.NONE,
        daemon.on_bus_acquired, None, daemon.on_name_lost,
    )
    daemon.log(ev="start", nsessions=args.sessions, rate=args.rate,
               allow=daemon.allow, pid=os.getpid())
    loop.run()
    if daemon.reg_id and daemon.conn:
        daemon.conn.unregister_object(daemon.reg_id)
    return 0


if __name__ == "__main__":
    sys.exit(main())
