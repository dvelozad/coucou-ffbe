#!/bin/sh
# Installs Coucou's small desktop programs for this user: coucouctl and
# coucou-krunner in ~/.local/bin, the KRunner runner plugin and its D-Bus
# activation file, the Dolphin "Send to Coucou" service menu, and the KWin
# script that opens the dashboard from a screen edge (install-edge.sh).
#
# It does NOT touch the daemon, the widget, the user's agent hooks or any
# running service, and it never answers anything on the user's behalf. Run it
# again after an update; it is idempotent. `--uninstall` removes exactly the
# files installed here.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
repo="$here/../.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"

runner_desktop="$data/krunner/dbusplugins/org.kde.coucou.runner.desktop"
runner_service="$data/dbus-1/services/org.kde.coucou.runner.service"
service_menu="$data/kio/servicemenus/coucou-send.desktop"

refresh() {
  # KRunner and Dolphin read their plugin/menu registries from sycoca.
  kbuildsycoca6 >/dev/null 2>&1 || true
}

if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$bin/coucouctl" "$bin/coucou-krunner" "$runner_desktop" "$runner_service" "$service_menu"
  "$here/install-edge.sh" --uninstall
  refresh
  echo "Removed coucouctl, coucou-krunner, the KRunner runner and the Dolphin menu."
  echo "The daemon, the widget and your agent hooks are untouched."
  exit 0
fi

if [ "${1:-}" != "" ]; then
  echo "usage: $0 [--uninstall]" >&2
  exit 2
fi

# Build both binaries with the system compiler (the same script the daemon
# uses); nothing is installed before the build succeeds.
"$here/build-daemon.sh" build --release -p coucou-ctl

install -Dm755 "$repo/kde/target/release/coucouctl" "$bin/coucouctl"
install -Dm755 "$repo/kde/target/release/coucou-krunner" "$bin/coucou-krunner"

install -Dm644 "$here/krunner/org.kde.coucou.runner.desktop" "$runner_desktop"

mkdir -p "$data/dbus-1/services"
sed "s|@BIN@|$bin/coucou-krunner|g" \
  "$here/krunner/org.kde.coucou.runner.service.in" > "$runner_service"
chmod 644 "$runner_service"

mkdir -p "$data/kio/servicemenus"
sed "s|@BIN@|$bin/coucouctl|g" \
  "$here/servicemenus/coucou-send.desktop.in" > "$service_menu"
chmod 644 "$service_menu"

"$here/install-edge.sh"

refresh
echo "Installed:"
echo "  $bin/coucouctl"
echo "  $bin/coucou-krunner"
echo "  $runner_desktop"
echo "  $runner_service"
echo "  $service_menu"
echo
echo "KRunner: type 'coucou' to list the sessions waiting for you, or a title,"
echo "project or harness to open one."
echo "Dolphin: right-click a file and choose 'Send to Coucou'. Until the daemon"
echo "serves Daemon1.OfferFiles, that says so and sends nothing."
