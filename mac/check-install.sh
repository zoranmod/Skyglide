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
for arch in arm64 x86_64; do
    lipo "$app/Contents/MacOS/SkyGlide" -verify_arch "$arch"
done
test -x "$app/Contents/MacOS/SkyGlide"
diff -r target/SkyGlide.app "$app"
test ! -e "$HOME/Library/Application Support/SkyGlide/devices.v1"
settings="$HOME/Library/Application Support/SkyGlide/devices.v1"
mkdir -p "$(dirname "$settings")"
printf '%s' 'SkyGlide disposable installer test' > "$settings"
before=$(shasum -a 256 "$settings")
sudo /usr/sbin/installer -pkg "$pkg" -target /
test "$before" = "$(shasum -a 256 "$settings")"
diff -r target/SkyGlide.app "$app"
echo "Verified SkyGlide in Applications, reinstall and settings preservation"
