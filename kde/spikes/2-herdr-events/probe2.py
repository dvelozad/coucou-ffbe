#!/usr/bin/env /usr/bin/python3
"""Probe 2: does one connection serve several requests?"""
import json, os, socket, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def talk(msgs, wait_after=0.5):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    out = []
    buf = b""
    for i, (method, params) in enumerate(msgs, 1):
        try:
            s.sendall((json.dumps({"id": str(i), "method": method, "params": params}) + "\n").encode())
        except OSError as e:
            out.append(("send failed", method, repr(e)))
            break
        time.sleep(0.1)
        try:
            s.settimeout(3)
            while b"\n" not in buf:
                c = s.recv(65536)
                if not c:
                    out.append(("EOF", method))
                    break
                buf += c
            if b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                out.append(("reply", method, line[:200]))
        except socket.timeout:
            out.append(("timeout", method))
    time.sleep(wait_after)
    try:
        s.settimeout(1)
        extra = s.recv(65536)
        out.append(("extra-after", extra[:300]))
    except Exception as e:
        out.append(("extra-after", repr(e)))
    s.close()
    return out


print("ping then ping:")
for r in talk([("ping", {}), ("ping", {})]):
    print(" ", r)

print("\nsnapshot then ping:")
for r in talk([("session.snapshot", {}), ("ping", {})]):
    print(" ", r)

print("\nping then snapshot:")
for r in talk([("ping", {}), ("session.snapshot", {})]):
    print(" ", r)
