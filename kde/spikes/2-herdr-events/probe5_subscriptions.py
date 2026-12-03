#!/usr/bin/env /usr/bin/python3
"""Probe 5: can a subscription be added to a live event connection?

1. open a connection, events.subscribe [pane.updated]
2. after subscription_started, send a second events.subscribe on the same socket
   -> reply, error, or connection gone?
3. also try a plain request (session.snapshot) on the event connection.
Read-only.
"""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def drain(s, buf, timeout):
    s.settimeout(timeout)
    try:
        while b"\n" not in buf:
            c = s.recv(1 << 16)
            if not c:
                return None, buf, "EOF"
            buf += c
    except socket.timeout:
        return None, buf, "timeout"
    line, buf = buf.split(b"\n", 1)
    return json.loads(line), buf, None


s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(SOCK)
s.sendall(b'{"id":"1","method":"events.subscribe","params":{"subscriptions":[{"type":"pane.updated"}]}}\n')
m, buf, err = drain(s, b"", 5)
print("first subscribe reply:", json.dumps(m), err)

print("\nsecond events.subscribe on the same socket ...")
try:
    s.sendall(b'{"id":"2","method":"events.subscribe","params":{"subscriptions":[{"type":"pane.focused"}]}}\n')
    m, buf, err = drain(s, buf, 5)
    print("  ->", json.dumps(m), err)
except OSError as e:
    print("  -> send failed:", repr(e))

print("\nplain session.snapshot on the event socket ...")
try:
    s.sendall(b'{"id":"3","method":"session.snapshot","params":{}}\n')
    m, buf, err = drain(s, buf, 5)
    print("  ->", (json.dumps(m)[:120] if m else None), err)
except OSError as e:
    print("  -> send failed:", repr(e))

s.close()

# how long does an idle subscription connection stay open? (server-side idle timeout)
print("\nidle subscription open for 300 s (checking for EOF every 10 s) ...")
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(SOCK)
s.sendall(b'{"id":"9","method":"events.subscribe","params":{"subscriptions":[{"type":"pane.focused"}]}}\n')
m, buf, err = drain(s, b"", 5)
print("  subscribe reply:", json.dumps(m), err)
t0 = time.time()
alive = True
while time.time() - t0 < 300:
    try:
        s.settimeout(10)
        c = s.recv(1 << 16)
        if not c:
            print(f"  EOF after {time.time()-t0:.0f}s")
            alive = False
            break
        print(f"  bytes after {time.time()-t0:.0f}s: {c[:120]}")
    except socket.timeout:
        continue
print("  still open" if alive else "  closed")
s.close()
