#!/usr/bin/env /usr/bin/python3
"""Spike 2 watcher.

One long-lived event connection (events.subscribe: all global pane/tab/workspace
types + pane.agent_status_changed for every known pane) plus a reference poll of
`herdr agent list` every 2 s, in a thread.

Read-only. Writes events.jsonl, polls.jsonl, meta.json, summary.json in the
given out-dir. Titles, cwd, labels are never written.

Usage: watch.py --out DIR [--seconds 1320] [--interval 2.0] [--reconnect-at 660]
"""
import argparse, json, os, resource, socket, subprocess, sys, threading, time

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))
SENSITIVE = {"title", "terminal_title", "terminal_title_stripped", "cwd",
             "foreground_cwd", "label", "matched_line", "text", "restore_error"}

GLOBAL_SUBS = ["pane.created", "pane.closed", "pane.updated", "pane.moved",
               "pane.focused", "pane.exited", "pane.agent_detected",
               "tab.created", "tab.closed", "tab.focused", "tab.renamed", "tab.moved",
               "workspace.created", "workspace.closed", "workspace.updated",
               "workspace.renamed", "workspace.focused", "layout.updated"]

KEEP_EVENT_FIELDS = ("type", "pane_id", "workspace_id", "tab_id", "agent",
                     "display_agent", "agent_status", "final_status", "released",
                     "revision", "insert_index", "focused")


def redacted_fields(d):
    """Field names present, values kept only for the whitelist."""
    out = {k: d[k] for k in KEEP_EVENT_FIELDS if k in d}
    if isinstance(d.get("pane"), dict):
        p = d["pane"]
        out["pane"] = {k: p[k] for k in ("pane_id", "workspace_id", "tab_id",
                                         "agent", "agent_status", "revision")
                       if k in p}
    if isinstance(d.get("tab"), dict):
        t = d["tab"]
        out["tab"] = {k: t[k] for k in ("tab_id", "workspace_id", "agent_status",
                                        "pane_count", "number", "focused") if k in t}
    if isinstance(d.get("workspace"), dict):
        w = d["workspace"]
        out["workspace"] = {k: w[k] for k in ("workspace_id", "agent_status",
                                              "pane_count", "tab_count",
                                              "number", "focused") if k in w}
    return out


def snapshot():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(SOCK)
    s.sendall(b'{"id":"s","method":"session.snapshot","params":{}}\n')
    buf = b""
    while b"\n" not in buf:
        c = s.recv(1 << 16)
        if not c:
            raise EOFError("snapshot: closed")
        buf += c
    s.close()
    return json.loads(buf.split(b"\n", 1)[0])["result"]["snapshot"]


class EventStream(threading.Thread):
    def __init__(self, out, log, mode="full", shared=None):
        super().__init__(daemon=True)
        self.out = out
        self.log = log
        self.mode = mode
        self.shared = shared if shared is not None else {}
        self.shared.setdefault("bytes_in", 0)
        self.shared.setdefault("bytes_out", 0)
        self.shared.setdefault("connects", 0)
        self.shared.setdefault("reconnects", 0)
        self.panes = set()
        self.stopping = False
        self.sock = None
        self.sub_types = []

    def build_subs(self, panes):
        subs = [{"type": t} for t in GLOBAL_SUBS]
        if self.mode == "full":
            subs += [{"type": "pane.agent_status_changed", "pane_id": p}
                     for p in sorted(panes)]
        return subs

    def run(self):
        delay = 0.5
        while not self.stopping:
            try:
                self.session()
                delay = 0.5
            except Exception as e:
                self.log("stream error: %s: %s" % (type(e).__name__, e))
                if self.stopping:
                    break
                time.sleep(delay)
                delay = min(delay * 2, 10)

    def session(self):
        snap = snapshot()
        panes = set(p["pane_id"] for p in snap["panes"])
        panes |= self.panes
        self.panes = panes
        subs = self.build_subs(panes)
        self.sub_types = [s["type"] for s in subs]
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(None)
        s.connect(SOCK)
        self.sock = s
        msg = json.dumps({"id": "sub", "method": "events.subscribe",
                          "params": {"subscriptions": subs}}) + "\n"
        s.sendall(msg.encode())
        self.shared["bytes_out"] += len(msg)
        self.shared["connects"] += 1
        if self.shared["connects"] > 1:
            self.shared["reconnects"] += 1
        self.log("subscribed (%d subs, %d panes)" % (len(subs), len(panes)))
        buf = b""
        while True:
            while b"\n" not in buf:
                chunk = s.recv(1 << 16)
                if not chunk:
                    raise EOFError("event stream closed")
                self.shared["bytes_in"] += len(chunk)
                buf += chunk
            line, buf = buf.split(b"\n", 1)
            now = time.time()
            m = json.loads(line)
            if "result" in m:
                self.log("subscribe reply: %s" % json.dumps(m["result"]))
                continue
            if "error" in m:
                raise RuntimeError("subscribe error: %s" % json.dumps(m["error"]))
            data = m.get("data", {}) or {}
            rec = {"ts": now, "event": m.get("event"),
                   "data": redacted_fields(data)}
            self.out.write(json.dumps(rec) + "\n")
            self.out.flush()
            if m.get("event") in ("pane.created",) and self.mode == "full":
                pid = data.get("pane", {}).get("pane_id") or data.get("pane_id")
                if pid and pid not in self.panes:
                    self.panes.add(pid)
                    self.log("pane.created %s -> reconnect to add its subscription" % pid)
                    s.close()
                    return

    def stop(self):
        self.stopping = True
        if self.sock:
            try:
                self.sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                self.sock.close()
            except OSError:
                pass


def poll_agents(out, stop_evt, interval, log, stats):
    env = dict(os.environ)
    env["PATH"] = "/usr/local/bin:/usr/bin:/bin:" + env.get("HOME", "") + "/.local/bin"
    n = 0
    worst = 0.0
    while not stop_evt.is_set():
        t0 = time.time()
        try:
            r = subprocess.run(["herdr", "agent", "list"], capture_output=True,
                               timeout=10, env=env)
            dt = time.time() - t0
            worst = max(worst, dt)
            stats["poll_bytes"] += len(r.stdout)
            res = json.loads(r.stdout)["result"]["agents"]
            rec = {"ts": t0, "poll_ms": round(dt * 1000, 1), "agents": []}
            for a in res:
                rec["agents"].append({
                    "pane_id": a.get("pane_id"),
                    "agent": a.get("agent"),
                    "agent_status": a.get("agent_status"),
                    "state_change_seq": a.get("state_change_seq"),
                    "revision": a.get("revision"),
                    "name": bool(a.get("name")),
                })
            out.write(json.dumps(rec) + "\n")
            out.flush()
            n += 1
        except Exception as e:
            log("poll error: %s: %s" % (type(e).__name__, e))
        stop_evt.wait(max(0.0, interval - (time.time() - t0)))
    stats["polls"] = n
    stats["worst_poll_ms"] = round(worst * 1000, 1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--seconds", type=float, default=1320)
    ap.add_argument("--interval", type=float, default=2.0)
    ap.add_argument("--reconnect-at", type=float, default=660)
    ap.add_argument("--mode", choices=("global", "full"), default="full")
    ap.add_argument("--poll", type=int, choices=(0, 1), default=1)
    args = ap.parse_args()

    os.makedirs(args.out, exist_ok=True)
    logf = open(os.path.join(args.out, "watch.log"), "a", buffering=1)

    def log(msg):
        logf.write("%.3f %s\n" % (time.time(), msg))

    ev = open(os.path.join(args.out, "events.jsonl"), "a", buffering=1)
    po = open(os.path.join(args.out, "polls.jsonl"), "a", buffering=1)

    r0 = resource.getrusage(resource.RUSAGE_SELF)
    t0 = time.time()
    meta = {"start": t0, "socket": SOCK, "interval": args.interval,
            "planned_seconds": args.seconds, "reconnect_at": args.reconnect_at,
            "mode": args.mode}
    snap0 = snapshot()
    meta["panes_at_start"] = [p["pane_id"] for p in snap0["panes"]]
    meta["agents_at_start"] = [{"pane_id": p["pane_id"], "agent": p.get("agent"),
                                "agent_status": p["agent_status"]}
                               for p in snap0["panes"] if p.get("agent")]
    meta["snapshot_keys"] = sorted(snap0.keys())
    meta["pane_keys"] = sorted(snap0["panes"][0].keys()) if snap0["panes"] else []
    meta["agent_keys"] = sorted(snap0["agents"][0].keys()) if snap0["agents"] else []

    shared = {}
    stream = EventStream(ev, log, mode=args.mode, shared=shared)
    stream.start()

    stats = {"poll_bytes": 0}
    stop_evt = threading.Event()
    pt = threading.Thread(target=poll_agents,
                          args=(po, stop_evt, args.interval, log, stats), daemon=True)
    if args.poll:
        pt.start()

    did_reconnect = False
    gap_state = None
    while True:
        elapsed = time.time() - t0
        if elapsed >= args.seconds:
            break
        if not did_reconnect and elapsed >= args.reconnect_at:
            did_reconnect = True
            log("reconnect test: closing own event connection")
            before = {p["pane_id"]: p["agent_status"] for p in snapshot()["panes"]}
            t_close = time.time()
            stream.stop()
            stream.join(timeout=5)
            time.sleep(0.2)
            stream = EventStream(ev, log, mode=args.mode, shared=shared)
            stream.panes = set(before)
            stream.start()
            time.sleep(0.5)
            after_snap = snapshot()
            after = {p["pane_id"]: p["agent_status"] for p in after_snap["panes"]}
            gap_state = {"before": before, "after": after,
                         "same": before == after,
                         "closed_at": t_close,
                         "diff": {k: (before.get(k), after.get(k))
                                  for k in set(before) | set(after)
                                  if before.get(k) != after.get(k)}}
            log("reconnect test: state consistent=%s" % gap_state["same"])
            meta["reconnect"] = gap_state
        time.sleep(0.5)

    log("stopping")
    stream.stop()
    stop_evt.set()
    time.sleep(0.2)
    r1 = resource.getrusage(resource.RUSAGE_SELF)
    rc1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    summary = {
        "seconds": round(time.time() - t0, 1),
        "cpu_self_s": round((r1.ru_utime - r0.ru_utime) + (r1.ru_stime - r0.ru_stime), 3),
        "cpu_children_s": round(rc1.ru_utime + rc1.ru_stime, 3),
        "bytes_in": stream.shared["bytes_in"],
        "bytes_out": stream.shared["bytes_out"],
        "connects": stream.shared["connects"],
        "reconnects": stream.shared["reconnects"],
        "poll_subprocess_bytes": stats.get("poll_bytes", 0),
        "polls": stats.get("polls", 0),
        "worst_poll_ms": stats.get("worst_poll_ms"),
        "subscriptions": stream.sub_types,
    }
    meta.update(summary)
    json.dump(meta, open(os.path.join(args.out, "summary.json"), "w"), indent=1)
    log(json.dumps(summary))
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
