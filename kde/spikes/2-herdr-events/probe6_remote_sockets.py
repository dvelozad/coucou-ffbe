#!/usr/bin/env /usr/bin/python3
"""Probe 6: do the per-machine forwarding sockets speak the same protocol?

For each /tmp/herdr-ssh-*.sock: one session.snapshot, then (separate connection)
one events.subscribe, read for 60 s. Read-only, one attempt per socket.
"""
import glob, json, os, socket, time


def one(path, method, params, timeout=20):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    t0 = time.time()
    try:
        s.connect(path)
    except OSError as e:
        return None, 0.0, repr(e)
    s.sendall((json.dumps({"id": "1", "method": method, "params": params}) + "\n").encode())
    buf = b""
    try:
        while b"\n" not in buf:
            c = s.recv(1 << 16)
            if not c:
                return None, time.time() - t0, "EOF"
            buf += c
    except OSError as e:
        return None, time.time() - t0, repr(e)
    s.close()
    return json.loads(buf.split(b"\n", 1)[0]), time.time() - t0, None


def stream(path, seconds=60):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(20)
    s.connect(path)
    s.sendall(b'{"id":"1","method":"events.subscribe","params":{"subscriptions":[{"type":"pane.updated"},{"type":"pane.created"}]}}\n')
    buf = b""
    t0 = time.time()
    reply = None
    n = 0
    while time.time() - t0 < seconds:
        try:
            s.settimeout(seconds - (time.time() - t0))
            c = s.recv(1 << 16)
        except socket.timeout:
            break
        if not c:
            return reply, n, "EOF after %.1fs" % (time.time() - t0)
        buf += c
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            m = json.loads(line)
            if "result" in m and reply is None:
                reply = m
            else:
                n += 1
                if n <= 3:
                    print("    push:", json.dumps(m)[:200])
    s.close()
    return reply, n, "open"


for path in sorted(glob.glob("/tmp/herdr-ssh-*.sock")):
    print("==", path)
    r, dt, err = one(path, "session.snapshot", {})
    if r and "result" in r:
        snap = r["result"]["snapshot"]
        print("  snapshot ok in %.2fs: protocol=%s version=%s workspaces=%d tabs=%d panes=%d agents=%d"
              % (dt, snap.get("protocol"), snap.get("version"), len(snap["workspaces"]),
                 len(snap["tabs"]), len(snap["panes"]), len(snap["agents"])))
    else:
        print("  snapshot failed in %.2fs: %s %s" % (dt, err, (json.dumps(r)[:150] if r else "")))
    try:
        reply, n, how = stream(path, 60)
        print("  events.subscribe reply:", json.dumps(reply) if reply else None,
              "| pushes:", n, "|", how)
    except OSError as e:
        print("  events.subscribe failed:", repr(e))
