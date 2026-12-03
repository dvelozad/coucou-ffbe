#!/usr/bin/env /usr/bin/python3
"""Probe 8: can a watcher distinguish harness variants that herdr labels the same?

For panes sharing the same herdr `agent` label, compare:
  - foreground argv shape (executable basename, argument count, absolute-path args)
  - the *names* in /proc/<pid>/environ and, for shared names, only whether the
    values are equal. No value is ever printed.
Also prints the keys of agent.explain's result, nothing else.
"""
import hashlib, itertools, json, os, socket

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))


def req(method, params):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(SOCK)
    s.sendall((json.dumps({"id": "1", "method": method, "params": params}) + "\n").encode())
    buf = b""
    while b"\n" not in buf:
        c = s.recv(1 << 16)
        if not c:
            raise EOFError
        buf += c
    s.close()
    return json.loads(buf.split(b"\n", 1)[0])


def environ_of(pid):
    try:
        with open(f"/proc/{pid}/environ", "rb") as fh:
            raw = fh.read()
    except OSError:
        return None
    out = {}
    for kv in raw.split(b"\0"):
        if b"=" in kv:
            k, v = kv.split(b"=", 1)
            out[k.decode("utf-8", "replace")] = hashlib.sha256(v).hexdigest()[:12]
    return out


snap = req("session.snapshot", {})["result"]["snapshot"]
info = {}
for p in snap["panes"]:
    pid = p["pane_id"]
    r = req("pane.process_info", {"pane_id": pid})["result"].get("process_info") or {}
    fps = r.get("foreground_processes") or []
    if not fps:
        continue
    fg = fps[0]
    argv = fg.get("argv") or []
    info[pid] = {
        "agent": p.get("agent"),
        "exe": os.path.basename(argv[0]) if argv else "?",
        "argc": len(argv),
        "abs_args": sum(1 for a in argv[1:] if a.startswith("/")),
        "dash_args": sum(1 for a in argv[1:] if a.startswith("-")),
        "env": environ_of(fg.get("pid")),
    }

by_agent = {}
for pid, d in info.items():
    if d["agent"]:
        by_agent.setdefault(d["agent"], []).append(pid)

print("argv shape per pane (no values):")
for pid, d in sorted(info.items()):
    print(f"  {pid}: agent={d['agent']} exe={d['exe']} argc={d['argc']} "
          f"abs_args={d['abs_args']} dash_args={d['dash_args']}")

print("\npairs sharing a herdr agent label:")
for ag, pids in sorted(by_agent.items()):
    for a, b in itertools.combinations(sorted(pids), 2):
        ea, eb = info[a]["env"], info[b]["env"]
        if ea is None or eb is None:
            print(f"  {ag}: {a} vs {b}: env unreadable")
            continue
        only_a = set(ea) - set(eb)
        only_b = set(eb) - set(ea)
        shared = set(ea) & set(eb)
        differ = {k for k in shared if ea[k] != eb[k]}
        print(f"  {ag}: {a} vs {b}: env names only-in-A={len(only_a)} "
              f"only-in-B={len(only_b)} shared={len(shared)} shared-with-different-values={len(differ)}")
        if differ:
            print("       differing variable names:", ",".join(sorted(differ)[:15]))
        if only_a or only_b:
            print("       asymmetric names:", ",".join(sorted(only_a | only_b)[:15]))

print("\nagent.explain (one pane) result keys only:")
r = req("agent.explain", {"target": snap["agents"][0]["pane_id"]}) if snap["agents"] else {}
res = r.get("result", {})
print(" ", sorted(res))


def shape(o, depth=0):
    if isinstance(o, dict):
        return {k: shape(v, depth + 1) for k, v in o.items()}
    if isinstance(o, list):
        return [shape(o[0], depth + 1)] if o else []
    return type(o).__name__


print("  shape:", json.dumps(shape(res))[:800])
