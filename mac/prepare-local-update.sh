#!/bin/sh
# Offline recovery from a complete, already signed desktop release.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
exec /usr/bin/python3 -I -B tools/preview.py local "$version" target/desktop-update
