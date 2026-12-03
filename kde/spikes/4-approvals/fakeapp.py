# Plays Coucou's side of $XDG_RUNTIME_DIR/coucou.sock for spike 4.
# Usage: fakeapp.py allow|deny|silent  (silent = accept and never answer)
import json, os, socket, sys, time, threading
mode = sys.argv[1]
path = os.path.join(os.environ["XDG_RUNTIME_DIR"], "coucou.sock")
if os.path.exists(path):
    os.unlink(path)
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(path); os.chmod(path, 0o600); srv.listen(16)
log = open(os.path.join(os.path.dirname(__file__), f"fake-{mode}.log"), "a", buffering=1)
def serve(conn):
    data = b""
    while not data.endswith(b"\n"):
        chunk = conn.recv(65536)
        if not chunk: break
        data += chunk
    try: ev = json.loads(data)
    except Exception: ev = {}
    name = ev.get("hook_event_name", "?")
    tool = ev.get("tool_name", "")
    cmd = (ev.get("tool_input") or {}).get("command", "")
    log.write(f"{time.time():.3f} {name} tool={tool} cmd={cmd[:60]!r} pane={ev.get('herdr_pane','')} agent={ev.get('coucou_agent','')}\n")
    if name == "PermissionRequest" and mode in ("allow", "deny"):
        time.sleep(0.4)
        conn.sendall((mode + "\n").encode())
        log.write(f"{time.time():.3f} answered {mode}\n")
    if mode != "silent":
        conn.close()
while True:
    c, _ = srv.accept()
    threading.Thread(target=serve, args=(c,), daemon=True).start()
