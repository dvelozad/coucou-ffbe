#!/bin/sh
# Sets Coucou up as a KDE desktop app: the desktop file the portal needs for
# its shortcuts, the icon, the user service that starts it at login, and the
# panel widget. The binaries are expected in ~/.local/bin (see
# docs/UPSTREAM-MERGE.md). Run again after an update; it is idempotent.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
conf="${XDG_CONFIG_HOME:-$HOME/.config}"

install -Dm644 "$here/fr.louisraille.coucou.desktop" "$data/applications/fr.louisraille.coucou.desktop"
install -Dm644 "$here/../../windows/src-tauri/icons/128x128.png" "$data/icons/hicolor/128x128/apps/fr.louisraille.coucou.png"
install -Dm644 "$here/../../windows/src-tauri/icons/32x32.png" "$data/icons/hicolor/32x32/apps/fr.louisraille.coucou.png"
update-desktop-database "$data/applications" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true

install -Dm644 "$here/coucou.service" "$conf/systemd/user/coucou.service"
systemctl --user daemon-reload
systemctl --user enable coucou.service

"$here/../plasma/install-widget.sh"
echo "Start it now with: systemctl --user restart coucou.service"
