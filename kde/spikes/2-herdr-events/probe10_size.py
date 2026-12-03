#!/usr/bin/env /usr/bin/python3
"""Probe 10: how many subscription entries does one events.subscribe accept?

Duplicates of an existing pane id (read-only; no side effect). Reports the size
of the request and whether the server replies subscription_started.
"""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))
PANE = os.environ.get("HERDR_PANE_ID", "w4:p9")


def try_n(n):
    subs = [{"type": "pane.agent_status_changed", "pane_id": PANE}] * n
    payload = json.dumps({"id": "1", "method": "events.subscribe",
                          "params": {"subscriptions": subs}}) + "\n"
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(SOCK)
    t0 = time.time()
    s.sendall(payload.encode())
    buf = b""
    try:
        while b"\n" not in buf:
            c = s.recv(1 << 16)
            if not c:
                return len(payload), None, time.time() - t0
            buf += c
        return len(payload), json.loads(buf.split(b"\n", 1)[0]), time.time() - t0
    finally:
        s.close()


for n in (1, 100, 1000, 5000):
    size, reply, dt = try_n(n)
    r = (reply or {}).get("result", {}).get("type") or json.dumps((reply or {}).get("error"))[:120]
    print(f"n={n:5d} request={size:7d}B -> {r} in {dt*1000:.1f}ms")
