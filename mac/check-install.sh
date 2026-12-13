#!/bin/sh
# Exercise only on the clean GitHub-hosted macOS image. Never run the app.
set -eu
cd "$(dirname "$0")/.."
test "$GITHUB_ACTIONS" = true
test "$SKYGLIDE_RUNNER" = github-hosted
app=/Applications/SkyGlide.app
test ! -e "$app" && test ! -L "$app" || exit 1
test ! -e "$HOME/Library/Application Support/SkyGlide/devices.v1"
pkg=target/SkyGlide-macOS.pkg
pkgutil --expand "$pkg" target/package-check
test ! -e target/package-check/Application.pkg/Scripts
grep -q 'install-location="/Applications"' target/package-check/Application.pkg/PackageInfo
sudo /usr/sbin/installer -pkg "$pkg" -target /
pkgutil --pkg-info com.zoranmod.skyglide.pkg
codesign --verify --strict "$app"
lipo "$app/Contents/MacOS/SkyGlide" -verify_arch arm64 x86_64
test -x "$app/Contents/MacOS/SkyGlide"
diff -r target/SkyGlide.app "$app"
test ! -e "$HOME/Library/Application Support/SkyGlide/devices.v1"
echo "Verified SkyGlide in Applications"
