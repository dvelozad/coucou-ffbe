#!/usr/bin/env /usr/bin/python3
"""Probe 4: events.wait for pane_agent_status_changed on one pane (request/reply
form), to learn the envelope shape and confirm delivery. Read-only."""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def conn():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(SOCK)
    return s


def req(s, method, params, timeout=10):
    s.sendall((json.dumps({"id": "1", "method": method, "params": params}) + "\n").encode())
    s.settimeout(timeout)
    buf = b""
    while b"\n" not in buf:
        c = s.recv(1 << 16)
        if not c:
            raise EOFError
        buf += c
    return json.loads(buf.split(b"\n", 1)[0])


s = conn()
snap = req(s, "session.snapshot", {})["result"]["snapshot"]
s.close()
panes = [(p["pane_id"], p.get("agent"), p["agent_status"]) for p in snap["panes"]]
print("panes:", panes)
mine = os.environ.get("HERDR_PANE_ID")
print("my pane:", mine)

s = conn()
params = {"match_event": {"event": "pane_agent_status_changed", "pane_id": mine},
          "timeout_ms": 120000}
t0 = time.time()
try:
    r = req(s, "events.wait", params, timeout=125)
    print(f"waited {time.time()-t0:.1f}s ->", json.dumps(r)[:1500])
except Exception as e:
    print(f"{time.time()-t0:.1f}s -> {type(e).__name__}: {e}")
s.close()
