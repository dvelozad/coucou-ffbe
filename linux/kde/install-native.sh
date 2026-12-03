#!/bin/sh
# Installs the native KDE Coucou for this user: the daemon, its service and
# D-Bus activation, the panel widget and its notification events.
# Does NOT stop the old Tauri Coucou or install any agent hook: switching over
# is `--switch` (stops and disables coucou.service, starts coucoud.service).
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; repo="$here/../.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"; conf="${XDG_CONFIG_HOME:-$HOME/.config}"

"$here/build-daemon.sh" build --release -p coucoud
install -Dm755 "$repo/kde/target/release/coucoud" "$HOME/.local/bin/coucoud"
# The relay every agent hook runs (upstream's, unchanged), where the hook
# entries point: $XDG_DATA_HOME/coucou/bin/coucou-hook.
( cd "$repo/windows" && env -u LD_LIBRARY_PATH PATH="/usr/local/bin:/usr/bin:/bin:${CARGO_HOME:-$HOME/.cargo}/bin" \
    CC=/usr/bin/cc CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc cargo build --release -p coucou-hook )
install -Dm755 "$repo/windows/target/release/coucou-hook" "$data/coucou/bin/coucou-hook"
install -Dm644 "$here/coucoud.service" "$conf/systemd/user/coucoud.service"
install -Dm644 "$here/org.coucou.Daemon.service" "$data/dbus-1/services/org.coucou.Daemon.service"
install -Dm644 "$repo/kde/widget/org.coucou.panel/coucou-panel.notifyrc" "$data/knotifications6/coucou-panel.notifyrc"
kpackagetool6 --type Plasma/Applet --upgrade "$repo/kde/widget/org.coucou.panel" 2>/dev/null \
  || kpackagetool6 --type Plasma/Applet --install "$repo/kde/widget/org.coucou.panel"
systemctl --user daemon-reload

if [ "${1:-}" = "--switch" ]; then
  systemctl --user disable --now coucou.service 2>/dev/null || true
  systemctl --user enable --now coucoud.service
  echo "Switched: coucoud is running; the old coucou.service is stopped and disabled."
else
  echo "Installed. Nothing was started. To switch from the old Coucou: $0 --switch"
fi
echo "Add the widget 'Coucou' (org.coucou.panel) to a panel to see it."
