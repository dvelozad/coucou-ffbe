#!/usr/bin/env /usr/bin/python3
"""Probe 9: error behaviour and latency of events.subscribe.

- subscribe to a pane id that does not exist
- subscribe to an unknown subscription type
- subscribe with an agent_status filter
- time connect -> subscription_started, 5 times
All read-only.
"""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def sub_once(subs, timeout=5):
    t0 = time.time()
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(SOCK)
    s.sendall((json.dumps({"id": "1", "method": "events.subscribe",
                           "params": {"subscriptions": subs}}) + "\n").encode())
    buf = b""
    while b"\n" not in buf:
        c = s.recv(1 << 16)
        if not c:
            return None, time.time() - t0, "EOF"
        buf += c
    s.close()
    return json.loads(buf.split(b"\n", 1)[0]), time.time() - t0, None


cases = {
    "nonexistent pane": [{"type": "pane.agent_status_changed", "pane_id": "w9:pZ"}],
    "unknown type": [{"type": "pane.bogus"}],
    "status filter": [{"type": "pane.agent_status_changed", "pane_id": os.environ.get("HERDR_PANE_ID", "w4:p9"),
                       "agent_status": "idle"}],
    "empty list": [],
}
for label, subs in cases.items():
    r, dt, err = sub_once(subs)
    print(f"{label:18} {dt*1000:6.1f}ms -> {json.dumps(r) if r else None} {err or ''}")

print("\nconnect -> subscription_started, 5 times:")
ts = []
for _ in range(5):
    r, dt, err = sub_once([{"type": "pane.updated"}])
    ts.append(dt)
    print(f"  {dt*1000:6.1f}ms {json.dumps(r) if r else None}")
print("  min %.1fms median %.1fms max %.1fms" % (min(ts) * 1000,
      sorted(ts)[2] * 1000, max(ts) * 1000))
