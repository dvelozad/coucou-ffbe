#!/bin/sh
# Release build for this desktop with the system's compiler and libraries. A
# Conda or other toolchain first on PATH would otherwise link Coucou against
# its own GTK and WebKit dependencies (an rpath into that environment).
set -eu
cd "$(dirname "$0")/../../windows"
PATH="/usr/local/bin:/usr/bin:/bin:$HOME/.cargo/bin:$(dirname "$(command -v node)")"
export PATH CC=/usr/bin/cc CXX=/usr/bin/c++ PKG_CONFIG=/usr/bin/pkg-config
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc
unset LD_LIBRARY_PATH LIBRARY_PATH CPATH LDFLAGS CFLAGS CXXFLAGS
npx tauri build --no-bundle "$@"
for bin in target/release/coucou target/release/coucou-hook; do
  if readelf -d "$bin" | grep -qE 'R(UN)?PATH'; then
    echo "error: $bin still carries a library path:" >&2
    readelf -d "$bin" | grep -E 'R(UN)?PATH' >&2
    exit 1
  fi
done
echo "built without a foreign library path"
