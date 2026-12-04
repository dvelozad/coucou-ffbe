#!/bin/sh
# Every mock scenario, one after another, each on its own private bus.
#
#   kde/widget/tests/scenarios.sh [output-dir]
#
# The widget is installed into a throwaway HOME per run, so nothing is written
# under the user's ~/.config or ~/.local, and the mock never claims
# org.coucou.Daemon on the user's session bus. Each run opens a small window on
# the screen for a few seconds (plasmawindowed), then closes it.
set -u

here=$(cd "$(dirname "$0")" && pwd)
out=${1:-/tmp/opencode/coucou-widget-tests}
mkdir -p "$out" || exit 1

status=0
for scenario in calm busy approval queue question burst restart chat storage voice; do
    echo "== $scenario"
    case "$scenario" in
        queue)
            # Two requests at once: both cards must be on screen and answered
            # separately; answering one leaves the other waiting.
            set -- --scenario approval --queue
            ;;
        *)
            set -- --scenario "$scenario"
            ;;
    esac
    if ! dbus-run-session -- /usr/bin/python3 "$here/run-scenario.py" \
            "$@" --out "$out"; then
        status=1
    fi
done

echo "== logs in $out"
exit $status
