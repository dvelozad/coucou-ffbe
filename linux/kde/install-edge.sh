#!/bin/sh
# Installs the KWin script that opens the Coucou dashboard from a screen edge
# or corner, and switches it on. It assigns NO edge: choose one in System
# Settings > Screen Edges, where "Coucou Dashboard" appears in the list for
# each edge and corner. It also installs the KWin effect that slides the
# dashboard's drawer in and out. `--uninstall` removes both and their settings.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
target="$data/kwin/scripts/coucou-edge"
effect="$data/kwin/effects/coucou-drawer"

reload() {
  # KWin reads its script list again; nothing else is restarted.
  for qdbus in qdbus6 qdbus-qt6 qdbus; do
    if command -v "$qdbus" >/dev/null 2>&1; then
      "$qdbus" org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
      "$qdbus" org.kde.KWin /Scripting org.kde.kwin.Scripting.start >/dev/null 2>&1 || true
      # The effect is read again: out, and back in unless it was removed.
      "$qdbus" org.kde.KWin /Effects org.kde.kwin.Effects.unloadEffect coucou-drawer >/dev/null 2>&1 || true
      if [ -d "$effect" ]; then
        "$qdbus" org.kde.KWin /Effects org.kde.kwin.Effects.loadEffect coucou-drawer >/dev/null 2>&1 || true
      fi
      return 0
    fi
  done
}

if [ "${1:-}" = "--uninstall" ]; then
  rm -rf "$target" "$effect"
  kwriteconfig6 --file kwinrc --group Plugins --key coucou-edgeEnabled --delete 2>/dev/null || true
  kwriteconfig6 --file kwinrc --group Plugins --key coucou-drawerEnabled --delete 2>/dev/null || true
  kwriteconfig6 --file kwinrc --group Script-coucou-edge --key BorderActivate --delete 2>/dev/null || true
  kwriteconfig6 --file kwinrc --group Script-coucou-edge --key TouchBorderActivate --delete 2>/dev/null || true
  reload
  echo "Removed the Coucou screen-edge script and the drawer effect."
  exit 0
fi

if [ "${1:-}" != "" ]; then
  echo "usage: $0 [--uninstall]" >&2
  exit 2
fi

rm -rf "$target"
mkdir -p "$target/contents/code"
install -m644 "$here/kwin-script/coucou-edge/metadata.json" "$target/metadata.json"
install -m644 "$here/kwin-script/coucou-edge/contents/code/main.js" "$target/contents/code/main.js"
kwriteconfig6 --file kwinrc --group Plugins --key coucou-edgeEnabled true

rm -rf "$effect"
mkdir -p "$effect/contents/code"
install -m644 "$here/kwin-effect/coucou-drawer/metadata.json" "$effect/metadata.json"
install -m644 "$here/kwin-effect/coucou-drawer/contents/code/main.js" "$effect/contents/code/main.js"
kwriteconfig6 --file kwinrc --group Plugins --key coucou-drawerEnabled true
reload
echo "Installed $target"
echo "Installed $effect"
echo "Now choose the edge: System Settings > Screen Edges, click an edge or"
echo "corner and pick 'Coucou Dashboard'. Reaching it opens the dashboard;"
echo "reaching it again closes it."
