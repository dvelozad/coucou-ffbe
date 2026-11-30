#!/bin/sh
# Installs or updates the Coucou panel widget.
set -eu
cd "$(dirname "$0")/org.coucou.lab"
kpackagetool6 --type Plasma/Applet --upgrade . 2>/dev/null || kpackagetool6 --type Plasma/Applet --install .
echo "A widget already on a panel keeps the old code until:"
echo "  systemctl --user restart plasma-plasmashell.service"
