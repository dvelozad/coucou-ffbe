// What the KDE widget asks of the island it shows through the bridge
// (linux/plasma/org.coucou.lab). The widget's tab bar is native, so it drives
// the island's views from outside and sizes its web view to the island.

import type { IslandViewName } from "../core/layout";
import { State } from "../core/state";
import { BotEngine } from "../mochi/engine";
import { loadCompanion, setCompanionDir } from "../mochi/sprite";
import { setChatRoom } from "../core/layout";
import type { Island } from "./island";
import { runGlobalShortcut } from "./shortcuts";
import { onEvent } from "../core/bridge";

/** Shortcuts that show the island: the widget opens its popup for them. */
const SHOWING = new Set(["toggleIsland", "openChat", "goToAlert", "nextPill", "prevPill"]);

export function widgetApi(island: Island) {
  const stay = () => island.setPinned(true);
  let closes = 0;
  let summons = 0;
  void onEvent<string>("shortcut", (action) => {
    if (SHOWING.has(action)) summons++;
  });
  void onEvent<null>("open-wardrobe", () => void summons++);
  island.hostClose = () => void closes++;
  return {
    /** The popup opened: the island opens in it and stays. */
    open() {
      island.alert(State.defaultView());
      stay();
    },
    /** Shows one view; "home" is whichever the island opens on. */
    show(view: IslandViewName | "home") {
      island.alert(view === "home" ? State.defaultView() : view);
      stay();
    },
    /** One of the app's shortcut actions, run on this island. */
    shortcut(action: string) {
      if (action === "wardrobeToggle") island.wardrobeAnywhere();
      else runGlobalShortcut(island, action, () => {});
      stay();
    },
    /** A card is waiting for an answer. */
    waiting: () => State.pendingApproval !== null,
    /** What the widget polls: the card, the view and how tall the island is. */
    status() {
      return JSON.stringify({
        waiting: State.pendingApproval !== null,
        view: State.view,
        mode: State.mode,
        closes,
        summons,
        height: Math.ceil(document.getElementById("island")?.getBoundingClientRect().height ?? 0),
        sound: State.settings.soundEnabled,
      });
    },
    /** Files dragged over the widget: their paths, and where, in CSS pixels. */
    drop(drag: { type: "enter" | "over" | "drop" | "leave"; paths?: string[]; x?: number; y?: number }) {
      const dpr = window.devicePixelRatio || 1;
      island.hostDrag({
        type: drag.type,
        paths: drag.paths,
        position: drag.x === undefined ? undefined : { x: drag.x * dpr, y: (drag.y ?? 0) * dpr },
      } as Parameters<Island["hostDrag"]>[0]);
      stay();
    },
    /** The room the widget has for the chat, in CSS pixels (0: the usual size). */
    chatRoom(height: number) {
      setChatRoom(height);
    },
    /** The companion picked in the widget's menu. */
    wear(dir: string) {
      if (!setCompanionDir(dir)) return;
      void loadCompanion().then((set) => {
        BotEngine.companion = set ?? BotEngine.companion;
        island.reloadSprite();
      });
    },
  };
}
