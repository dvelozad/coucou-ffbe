#!/usr/bin/env /usr/bin/python3
"""Probe 3: events.subscribe in one request; what arrives, and in what shape.

Subscription list = globals + per-pane pane.agent_status_changed for every
pane in the snapshot. Read-only.
"""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def recv_lines(s, buf, timeout):
    s.settimeout(timeout)
    while b"\n" not in buf:
        c = s.recv(1 << 16)
        if not c:
            raise EOFError
        buf += c
    line, buf = buf.split(b"\n", 1)
    return json.loads(line), buf


def one(method, params):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    s.sendall((json.dumps({"id": "0", "method": method, "params": params}) + "\n").encode())
    msg, buf = recv_lines(s, b"", 5)
    s.close()
    return msg


snap = one("session.snapshot", {})["result"]["snapshot"]
panes = [p["pane_id"] for p in snap["panes"]]
print("panes in snapshot:", panes)

subs = [{"type": "pane.updated"}, {"type": "pane.agent_detected"},
        {"type": "pane.created"}, {"type": "pane.closed"}, {"type": "pane.exited"}]
subs += [{"type": "pane.agent_status_changed", "pane_id": p} for p in panes]

s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(SOCK)
s.sendall((json.dumps({"id": "1", "method": "events.subscribe",
                       "params": {"subscriptions": subs}}) + "\n").encode())
buf = b""
reply, buf = recv_lines(s, buf, 5)
print("subscribe reply:", json.dumps(reply))

t0 = time.time()
while time.time() - t0 < 60:
    try:
        msg, buf = recv_lines(s, buf, 60 - (time.time() - t0))
    except (socket.timeout, EOFError):
        print("end:", "timeout" if not isinstance(err := None, EOFError) else "eof")
        break
    d = msg.get("data", {})
    keep = {k: v for k, v in d.items() if k in ("type", "pane_id", "workspace_id",
            "agent_status", "agent", "display_agent", "final_status", "released")}
    print(f"[{time.time()-t0:7.3f}] keys={sorted(msg)} event={msg.get('event')} {json.dumps(keep)}")
print("done")
