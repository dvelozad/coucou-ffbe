// The page's side of the bridge (bridge.rs). Loaded before the island's own
// code, it stands in for the Tauri webview API: `invoke` goes over loopback
// HTTP to the running app, and the app's events are long-polled back.
// The token comes in the URL fragment, which is never sent to a server.
(() => {
  "use strict";
  const token = new URLSearchParams(location.hash.slice(1)).get("token") || "";
  history.replaceState(null, "", location.pathname);

  const listeners = new Map(); // id → { event, callback }
  let nextId = 0;
  const refused = new Set();

  const callbackOf = (id) => window[`_${id}`];

  async function invoke(cmd, args = {}) {
    if (cmd === "plugin:event|listen") {
      const id = ++nextId;
      listeners.set(id, { event: args.event, handler: args.handler });
      return id;
    }
    if (cmd === "plugin:event|unlisten") {
      listeners.delete(args.eventId);
      return null;
    }
    // Window and plugin calls have no meaning outside the app's own windows.
    if (cmd.startsWith("plugin:")) return null;
    const response = await fetch("/invoke", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Coucou-Token": token },
      body: JSON.stringify({ cmd, args }),
    });
    if (!response.ok) throw new Error(`bridge: ${response.status}`);
    const answer = await response.json();
    if (answer.refused && !refused.has(cmd)) {
      refused.add(cmd);
      console.log(`bridge: not carried yet: ${cmd}`);
    }
    if (!answer.ok) throw answer.error;
    return answer.data;
  }

  function deliver(event, payload) {
    for (const [id, listener] of listeners) {
      if (listener.event !== event) continue;
      const callback = callbackOf(listener.handler);
      if (callback) callback({ event, id, payload });
    }
  }

  async function poll() {
    let since = null;
    for (;;) {
      try {
        const response = await fetch(since === null ? "/events" : `/events?since=${since}`, {
          headers: { "X-Coucou-Token": token },
        });
        if (!response.ok) throw new Error(String(response.status));
        const batch = await response.json();
        since = batch.seq;
        for (const item of batch.events) deliver(item.event, item.payload);
      } catch {
        await new Promise((resolve) => setTimeout(resolve, 2000));
      }
    }
  }

  window.__COUCOU_BRIDGE__ = true;
  window.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback(callback, once = false) {
      const id = ++nextId;
      window[`_${id}`] = (value) => {
        if (once) delete window[`_${id}`];
        return callback && callback(value);
      };
      return id;
    },
    unregisterCallback(id) {
      delete window[`_${id}`];
    },
    metadata: { currentWindow: { label: "island" }, currentWebview: { label: "island", windowLabel: "island" } },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => listeners.delete(id) };
  poll();
})();
