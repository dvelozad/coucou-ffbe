#!/usr/bin/python3
"""Run mock daemon + viewer, sample CPU, collect the QML's own counters.

  measure.py --tag r1 --sessions 50 --rate 10 --seconds 35 \
             --viewer "plasmawindowed org.coucou.spike3" \
             --allow /usr/bin/plasmawindowed --platform wayland

CPU comes from /proc/<pid>/stat (utime+stime), never from the viewer itself.
"""

import argparse
import json
import os
import shlex
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
LOGS = os.path.join(HERE, "logs")
CLK = os.sysconf("SC_CLK_TCK")
PAGE = os.sysconf("SC_PAGE_SIZE")


def cpu_ticks(pid):
    try:
        with open(f"/proc/{pid}/stat", "rb") as fh:
            fields = fh.read().split()
        # fields 14,15 are utime,stime (1-based) -> index 13,14
        return int(fields[13]) + int(fields[14])
    except (OSError, IndexError, ValueError):
        return None


def rss_kb(pid):
    try:
        with open(f"/proc/{pid}/statm", "rb") as fh:
            return int(fh.read().split()[1]) * PAGE // 1024
    except (OSError, IndexError, ValueError):
        return None


def wait_for_name(timeout=8.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        rc = subprocess.run(["/usr/bin/gdbus", "call", "--session",
                             "--dest", "org.freedesktop.DBus",
                             "--object-path", "/org/freedesktop/DBus",
                             "--method", "org.freedesktop.DBus.NameHasOwner",
                             "org.coucou.Spike3"],
                            capture_output=True, text=True)
        if "true" in rc.stdout:
            return True
        time.sleep(0.05)
    return False


def start_mock(cfg, tag):
    log = os.path.join(LOGS, f"mock-{tag}.jsonl")
    cmd = ["/usr/bin/python3", os.path.join(HERE, "mockd.py"),
           "--sessions", str(cfg.sessions), "--rate", str(cfg.rate),
           "--log", log]
    for a in cfg.allow:
        cmd += ["--allow", a]
    out = open(os.path.join(LOGS, f"mock-{tag}.out"), "a")
    proc = subprocess.Popen(cmd, stdout=out, stderr=subprocess.STDOUT)
    if not wait_for_name():
        proc.send_signal(signal.SIGTERM)
        raise SystemExit(f"mock did not own {cfg.bus} in time")
    return proc, log


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tag", required=True)
    ap.add_argument("--sessions", type=int, default=50)
    ap.add_argument("--rate", type=float, default=10)
    ap.add_argument("--seconds", type=float, default=35)
    ap.add_argument("--viewer", default="plasmawindowed org.coucou.spike3")
    ap.add_argument("--allow", action="append", default=[])
    ap.add_argument("--platform", default="wayland",
                    help="QT_QPA_PLATFORM for the viewer (wayland/offscreen)")
    ap.add_argument("--restart-at", type=float, default=0)
    ap.add_argument("--restart-delay", type=float, default=4)
    cfg = ap.parse_args()
    cfg.bus = "org.coucou.Spike3"

    os.makedirs(LOGS, exist_ok=True)
    mock, mock_log = start_mock(cfg, cfg.tag)

    env = dict(os.environ)
    env["QT_FORCE_STDERR_LOGGING"] = "1"
    env["QT_QPA_PLATFORM"] = cfg.platform
    env.setdefault("XDG_RUNTIME_DIR", "/run/user/1000")
    env.setdefault("WAYLAND_DISPLAY", "wayland-0")

    viewer_log = open(os.path.join(LOGS, f"viewer-{cfg.tag}.log"), "w")
    viewer = subprocess.Popen(shlex.split(cfg.viewer), env=env,
                              stdout=viewer_log, stderr=subprocess.STDOUT)
    t0 = time.time()
    samples = []
    restarted = None
    next_sample = t0
    while True:
        now = time.time()
        elapsed = now - t0
        if elapsed >= cfg.seconds:
            break
        if cfg.restart_at and restarted is None and elapsed >= cfg.restart_at:
            mock.send_signal(signal.SIGTERM)
            try:
                mock.wait(timeout=5)
            except subprocess.TimeoutExpired:
                mock.kill()
            time.sleep(cfg.restart_delay)
            mock, mock_log = start_mock(cfg, cfg.tag + "-b")
            restarted = time.time() - t0
        if now >= next_sample:
            samples.append((round(elapsed, 2),
                            cpu_ticks(viewer.pid), rss_kb(viewer.pid),
                            cpu_ticks(mock.pid)))
            next_sample = now + 0.5
        time.sleep(0.05)

    viewer.send_signal(signal.SIGTERM)
    try:
        viewer.wait(timeout=5)
    except subprocess.TimeoutExpired:
        viewer.kill()
    viewer_log.close()
    mock.send_signal(signal.SIGTERM)
    try:
        mock.wait(timeout=5)
    except subprocess.TimeoutExpired:
        mock.kill()

    # CPU% between consecutive samples for both processes
    def pct(idx):
        vals = []
        for (ta, *prev), (tb, *cur) in zip(samples, samples[1:]):
            if prev[idx] is None or cur[idx] is None or tb <= ta:
                continue
            vals.append(100.0 * (cur[idx] - prev[idx]) / ((tb - ta) * CLK))
        return vals

    viewer_cpu = pct(0)
    mock_cpu = pct(2)
    rss = [s[2] for s in samples if s[2] is not None]

    lines = []
    with open(os.path.join(LOGS, f"viewer-{cfg.tag}.log")) as fh:
        for line in fh:
            k = line.find("SPIKE3 ")
            if k >= 0:
                try:
                    lines.append(json.loads(line[k + 7:]))
                except ValueError:
                    pass

    summaries = [x for x in lines if x.get("ev") == "summary"]
    rtts = [x["ms"] for x in lines if x.get("ev") == "rtt"]
    snaps = [x for x in lines if x.get("ev") in ("snapshot", "bench", "name_up",
                                                  "name_down", "client_start",
                                                  "call_reject", "call_error")]
    last = summaries[-1] if summaries else {}

    def avg(v):
        return round(sum(v) / len(v), 2) if v else None

    result = {
        "tag": cfg.tag, "sessions": cfg.sessions, "rate": cfg.rate,
        "seconds": cfg.seconds, "viewer": cfg.viewer, "platform": cfg.platform,
        "restart_at": cfg.restart_at, "restarted_at": restarted,
        "viewer_cpu_avg_pct": avg(viewer_cpu),
        "viewer_cpu_max_pct": round(max(viewer_cpu), 2) if viewer_cpu else None,
        "mock_cpu_avg_pct": avg(mock_cpu),
        "mock_cpu_max_pct": round(max(mock_cpu), 2) if mock_cpu else None,
        "viewer_rss_mb": round(rss[-1] / 1024, 1) if rss else None,
        "rtt_ms": rtts, "rtt_avg": avg(rtts),
        "rtt_min": min(rtts) if rtts else None,
        "rtt_max": max(rtts) if rtts else None,
        "summary": last, "summaries": len(summaries),
        "samples": samples,
        "viewer_cpu_avg_after_3s": avg([v for (a, *p), v in zip(samples, viewer_cpu)
                                          if a >= 3]),
        "snapshots": snaps,
    }
    with open(os.path.join(LOGS, f"result-{cfg.tag}.json"), "w") as fh:
        json.dump(result, fh, indent=1)

    print(json.dumps({k: result[k] for k in (
        "tag", "sessions", "rate", "seconds", "viewer_cpu_avg_pct",
        "viewer_cpu_max_pct", "mock_cpu_avg_pct", "viewer_rss_mb",
        "rtt_avg", "rtt_min", "rtt_max")}, indent=1))
    if last:
        print(json.dumps(last, indent=1))
    # A 30 s window: compare the summaries bracketing 30 s of runtime.
    win = None
    for a in summaries:
        for b in summaries:
            d = b.get("elapsed_s", 0) - a.get("elapsed_s", 0)
            if 29.5 <= d <= 31.0:
                win = {"from_s": a["elapsed_s"], "to_s": b["elapsed_s"],
                       "recv": b["recv"] - a["recv"],
                       "seqGaps": b["seqGaps"] - a["seqGaps"],
                       "outOfOrder": b["outOfOrder"] - a["outOfOrder"],
                       "revGaps": b["revGaps"] - a["revGaps"],
                       "expected": b["lastSeq"] - a["lastSeq"],
                       "latMax": b["latMax"], "latAvg": b["latAvg"]}
    if win:
        print("WINDOW", json.dumps(win))
        result["window"] = win
        with open(os.path.join(LOGS, f"result-{cfg.tag}.json"), "w") as fh:
            json.dump(result, fh, indent=1)
    for s in snaps:
        print("EVENT", json.dumps(s))
    return 0


if __name__ == "__main__":
    sys.exit(main())
