#!/bin/sh
# Builds and tests the KDE daemon workspace (kde/) with the system compiler.
# Usage: build-daemon.sh [cargo args…]   (default: build --release)
set -eu
cd "$(dirname "$0")/../../kde"
# Tests may run with a throwaway HOME: find cargo before that.
CARGO_BIN="${CARGO_HOME:-$HOME/.cargo}/bin"
PATH="/usr/local/bin:/usr/bin:/bin:$CARGO_BIN"
export PATH CC=/usr/bin/cc CXX=/usr/bin/c++ PKG_CONFIG=/usr/bin/pkg-config
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc
unset LD_LIBRARY_PATH LIBRARY_PATH CPATH LDFLAGS CFLAGS CXXFLAGS
if [ $# -eq 0 ]; then set -- build --release; fi
exec cargo "$@"
