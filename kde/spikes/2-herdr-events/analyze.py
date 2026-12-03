#!/usr/bin/env /usr/bin/python3
"""Analyse a watch.py run: event signal vs the 2 s `herdr agent list` reference.

Usage: analyze.py RUN_DIR [RUN_DIR ...]
Prints counts, coverage, delays and the reconnect result. Only ids and statuses
are printed; events.jsonl already carries nothing else.
"""
import json, os, statistics, sys
from collections import Counter


def load(path):
    out = []
    if not os.path.exists(path):
        return out
    with open(path) as fh:
        for line in fh:
            line = line.strip()
            if line:
                out.append(json.loads(line))
    return out


def ref_transitions(polls):
    """Status changes as first seen by the 2 s poll."""
    last, trans = {}, []
    for p in polls:
        for a in p["agents"]:
            pid, st = a["pane_id"], a["agent_status"]
            if pid not in last:
                last[pid] = st
                continue
            if st != last[pid]:
                trans.append({"pane_id": pid, "from": last[pid], "to": st,
                              "ts": p["ts"], "seq": a.get("state_change_seq")})
                last[pid] = st
    return trans


def ev_transitions(events, kinds, seed=None):
    """Deduplicated status transitions carried by the given subscription kinds.

    `seed` maps pane_id -> status known at subscription time (the snapshot), so
    the first event for a pane is a transition, not an initial state.
    """
    last = dict(seed or {})
    out = []
    for e in events:
        ev, d = e["event"], (e.get("data") or {})
        if ev not in kinds:
            continue
        if ev == "pane_updated":
            p = d.get("pane") or {}
            pid, st = p.get("pane_id"), p.get("agent_status")
        else:
            pid, st = d.get("pane_id"), d.get("agent_status")
        if not pid or not st:
            continue
        if pid not in last:
            last[pid] = st
            continue
        if st != last[pid]:
            out.append({"pane_id": pid, "from": last[pid], "to": st, "ts": e["ts"]})
            last[pid] = st
    return out


def match(refs, evs, window=120.0):
    pool = {}
    for i, e in enumerate(evs):
        pool.setdefault((e["pane_id"], e["to"]), []).append(i)
    used, pairs, missed = set(), [], []
    for r in sorted(refs, key=lambda r: r["ts"]):
        best, bestdt = None, None
        for i in pool.get((r["pane_id"], r["to"]), []):
            if i in used:
                continue
            dt = r["ts"] - evs[i]["ts"]
            if abs(dt) <= window and (bestdt is None or abs(dt) < abs(bestdt)):
                best, bestdt = i, dt
        if best is None:
            missed.append(r)
        else:
            used.add(best)
            pairs.append((r, evs[best], bestdt))
    extra = [e for i, e in enumerate(evs) if i not in used]
    return pairs, missed, extra


def stats(xs):
    if not xs:
        return "n=0"
    s = sorted(xs)
    return ("n=%d min=%+.3fs median=%+.3fs p90=%+.3fs max=%+.3fs mean=%+.3fs"
            % (len(s), s[0], statistics.median(s), s[int(0.9 * (len(s) - 1))],
               s[-1], statistics.fmean(s)))


def run(d, ref_dir=None):
    events = load(os.path.join(d, "events.jsonl"))
    polls = load(os.path.join(d, "polls.jsonl"))
    if ref_dir and not polls:
        polls = load(os.path.join(ref_dir, "polls.jsonl"))
        print(f"(reference polls taken from {ref_dir})")
    sump = os.path.join(d, "summary.json")
    meta = json.load(open(sump)) if os.path.exists(sump) else {}
    logp = os.path.join(d, "watch.log")
    log_lines = open(logp).read().splitlines() if os.path.exists(logp) else []

    print(f"### {d}  mode={meta.get('mode')}")
    print(f"window={meta.get('seconds')}s polls={len(polls)} events={len(events)}")
    if meta:
        print(f"cpu_self={meta.get('cpu_self_s')}s cpu_children={meta.get('cpu_children_s')}s "
              f"bytes_in={meta.get('bytes_in')} bytes_out={meta.get('bytes_out')} "
              f"connects={meta.get('connects')} reconnects={meta.get('reconnects')} "
              f"poll_bytes={meta.get('poll_subprocess_bytes')} "
              f"worst_poll_ms={meta.get('worst_poll_ms')}")
    print("events by type:", dict(Counter(e["event"] for e in events)))
    print("pane-related events by pane:",
          dict(Counter((e["data"].get("pane_id") or
                        (e["data"].get("pane") or {}).get("pane_id")) for e in events)))

    for line in log_lines:
        if "reconnect" in line or "error" in line or "pane.created" in line:
            print("log:", line)

    refs = ref_transitions(polls)
    print(f"\nreference transitions (2 s poll): {len(refs)}  per pane:",
          dict(Counter(r["pane_id"] for r in refs)))
    for r in refs:
        print(f"   {r['ts']:.3f} {r['pane_id']} {r['from']} -> {r['to']}")

    out = {}
    seed = {a["pane_id"]: a["agent_status"]
            for a in meta.get("agents_at_start", [])}
    for label, kinds in (
            ("global pane.updated only", {"pane_updated"}),
            ("per-pane pane.agent_status_changed only", {"pane.agent_status_changed"}),
            ("both signals", {"pane_updated", "pane.agent_status_changed"})):
        evs = ev_transitions(events, kinds, seed)
        pairs, missed, extra = match(refs, evs)
        delays = [dt for _, _, dt in pairs]
        out[label] = {"ev": len(evs), "matched": len(pairs),
                      "missed": len(missed), "extra": len(extra), "delays": delays}
        print(f"\n-- {label}: event transitions={len(evs)} matched={len(pairs)} "
              f"missed={len(missed)} event-only={len(extra)}")
        print("   delay (first poll showing the state - event):", stats(delays))
        for r in missed[:10]:
            print("   MISSED", r)
        for e in extra[:10]:
            print("   EVENT-ONLY", e)

    # reconnect blind window from the log
    subs = [float(l.split()[0]) for l in log_lines if "subscribed (" in l]
    closes = [float(l.split()[0]) for l in log_lines if "closing own event" in l]
    for c in closes:
        after = [s for s in subs if s > c]
        if after:
            print(f"\nreconnect: closed at {c:.3f}, resubscribed at {after[0]:.3f} "
                  f"-> blind window {after[0] - c:.3f}s")
        near = [r for r in refs if abs(r["ts"] - c) < 10]
        print("  reference transitions within 10 s:", near)
    if "reconnect" in meta:
        rc = meta["reconnect"]
        print(f"  state consistent across reconnect: {rc['same']}  diff={rc['diff']}")
    return out


if __name__ == "__main__":
    ref = None
    args = sys.argv[1:]
    if "--ref" in args:
        i = args.index("--ref")
        ref = args[i + 1]
        del args[i:i + 2]
    for d in args:
        run(d, ref)
        print()
