#!/usr/bin/env /usr/bin/python3
"""Probe 7: harness-variant detection.

For every pane: pane.process_info (argv/exe of the foreground process), then, for
the first foreground pid, check whether /proc/<pid>/environ is readable and list
*names only* of the environment variables that look interesting.

Nothing but ids, variable NAMES and a boolean is printed; no paths, argv values
beyond the executable basename, no env values.
"""
import json, os, socket

SOCK = os.environ.get("HERDR_SOCKET_PATH", os.path.expanduser("~/.config/herdr/herdr.sock"))
INTERESTING = ("CLAUDE", "CODEX", "GEMINI", "OPENCODE", "ANTHROPIC", "OPENAI", "AGY",
               "GEMINI_CLI", "FCC", "MODEL", "PROVIDER", "WRAPPER", "HARNESS", "SESSION")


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


snap = req("session.snapshot", {})["result"]["snapshot"]
print("pane  agent     herdr_name  fg_exe          env_read  vars(matching)")
for p in snap["panes"]:
    pid = p["pane_id"]
    agents = [a for a in snap["agents"] if a["pane_id"] == pid]
    name = agents[0].get("name") if agents else None
    info = req("pane.process_info", {"pane_id": pid})["result"].get("process_info") or {}
    fps = info.get("foreground_processes") or []
    if not fps:
        print(f"{pid:6} {str(p.get('agent')):9} {str(name):11} {'-':15} -         -")
        continue
    fg = fps[0]
    exe = os.path.basename(fg.get("argv", ["?"])[0]) if fg.get("argv") else "?"
    fpid = fg.get("pid")
    env_path = f"/proc/{fpid}/environ"
    readable = os.access(env_path, os.R_OK)
    names = []
    if readable:
        try:
            with open(env_path, "rb") as fh:
                raw = fh.read()
            names = sorted({kv.split(b"=", 1)[0].decode("utf-8", "replace")
                            for kv in raw.split(b"\0") if b"=" in kv})
        except OSError as e:
            readable = f"err:{type(e).__name__}"
    hits = [n for n in names if any(k in n.upper() for k in INTERESTING)]
    print(f"{pid:6} {str(p.get('agent')):9} {str(name):11} {exe:15} {str(readable):9} {','.join(hits[:12])}")
    print(f"       argv_count={len(fg.get('argv', []))} fg_procs={len(fps)} "
          f"shell_pid={bool(info.get('shell_pid'))} env_vars_total={len(names)}")
