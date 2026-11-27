#!/bin/sh
# Installs or updates the widget, and gives it the original Coucou's sounds from
# this checkout (they are not part of the widget package; see LICENSE-ASSETS.md).
set -eu
cd "$(dirname "$0")/org.coucou.lab"
dest="${XDG_DATA_HOME:-$HOME/.local/share}/coucou-lab/sounds"
mkdir -p "$dest"
cp ../../../NotchBuddy/Resources/sounds/*.wav "$dest/"
kpackagetool6 --type Plasma/Applet --upgrade . 2>/dev/null || kpackagetool6 --type Plasma/Applet --install .
echo "A widget already on a panel keeps the old code until:"
echo "  systemctl --user restart plasma-plasmashell.service"
