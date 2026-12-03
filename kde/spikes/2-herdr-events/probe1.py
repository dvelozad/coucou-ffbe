#!/usr/bin/env /usr/bin/python3
"""Probe 1: one connection, session.snapshot, then events.subscribe to a few
global types; print the raw wire shape (values redacted for titles/cwd/labels).

Read-only: only session.snapshot and events.subscribe are sent.
"""
import json, os, socket, sys, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))
SENSITIVE = {"title", "terminal_title", "terminal_title_stripped", "cwd",
             "foreground_cwd", "label", "matched_line", "text", "restore_error"}


def redact(obj):
    if isinstance(obj, dict):
        out = {}
        for k, v in obj.items():
            if k in SENSITIVE and v is not None:
                out[k] = "<redacted>"
            else:
                out[k] = redact(v)
        return out
    if isinstance(obj, list):
        return [redact(v) for v in obj]
    return obj


def connect():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    return s


class Conn:
    def __init__(self, s):
        self.s = s
        self.buf = b""
        self.n = 0

    def send(self, method, params=None):
        self.n += 1
        rid = str(self.n)
        msg = {"id": rid, "method": method, "params": params or {}}
        self.s.sendall((json.dumps(msg) + "\n").encode())
        return rid

    def read_line(self, timeout=5):
        self.s.settimeout(timeout)
        while b"\n" not in self.buf:
            chunk = self.s.recv(65536)
            if not chunk:
                raise EOFError("socket closed")
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)


s = connect()
c = Conn(s)
c.send("session.snapshot")
resp = c.read_line()
print("== session.snapshot response envelope keys:", sorted(resp))
print(json.dumps(redact(resp), indent=1)[:12000])

# subscribe to global pane + tab + workspace + agent events
subs = [{"type": t} for t in ("pane.created", "pane.closed", "pane.updated",
                              "pane.moved", "pane.focused", "pane.exited",
                              "pane.agent_detected", "tab.created", "tab.closed",
                              "workspace.created", "workspace.closed")]

print("\n== events.subscribe reply ==")
c.send("events.subscribe", {"subscriptions": subs})
reply = c.read_line()
print(json.dumps(reply, indent=1)[:2000])

print("\n== pushed messages for 45 s ==")
t0 = time.time()
count = 0
while time.time() - t0 < 45:
    try:
        msg = c.read_line(timeout=45 - (time.time() - t0))
    except socket.timeout:
        break
    count += 1
    print(f"[{time.time()-t0:7.3f}s] {json.dumps(redact(msg))[:900]}")
print("pushed:", count)
s.close()
