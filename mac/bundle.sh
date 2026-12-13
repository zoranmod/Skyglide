#!/bin/sh
# Run on macOS with Xcode command line tools and a stable Rust toolchain.
set -eu
cd "$(dirname "$0")/.."
# An ad hoc signature identifies just one binary. Never silently switch a
# developer's next build to a different identity if signing isn't configured.
if [ -z "${SKYGLIDE_SIGN:-}" ]; then
    echo 'Set SKYGLIDE_SIGN to your signing identity (e.g. "Apple Development").' >&2
    echo 'Use SKYGLIDE_SIGN=- only for disposable builds without persistent input access.' >&2
    exit 1
fi
if [ "$SKYGLIDE_SIGN" = "-" ]; then
    echo 'Ad hoc test build. macOS input permissions may be lost on replacement.' >&2
fi
export MACOSX_DEPLOYMENT_TARGET=13.0
app=target/SkyGlide.app
icons=target/SkyGlide.iconset
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ "${1:-}" = "--universal" ]; then
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        cargo build --release --locked --target "$target"
    done
    lipo -create target/aarch64-apple-darwin/release/skyglide target/x86_64-apple-darwin/release/skyglide -output "$app/Contents/MacOS/SkyGlide"
else
    cargo build --release --locked
    cp target/release/skyglide "$app/Contents/MacOS/SkyGlide"
fi
for side in 16 32 128 256 512; do
    sips -z "$side" "$side" assets/SkyGlide.png --out "$icons/icon_${side}x${side}.png" >/dev/null
    twice=$((side * 2))
    sips -z "$twice" "$twice" assets/SkyGlide.png --out "$icons/icon_${side}x${side}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/SkyGlide.icns"
cp LICENSE "$app/Contents/Resources/LICENSE"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>SkyGlide</string>
<key>CFBundleDisplayName</key><string>SkyGlide</string>
<key>CFBundleIdentifier</key><string>com.zoranmod.skyglide</string>
<key>CFBundleExecutable</key><string>SkyGlide</string>
<key>CFBundleIconFile</key><string>SkyGlide.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>SkyGlidePreviewProtocol</key><integer>1</integer>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>SkyGlide finds and connects to the computers you pair on your local network.</string>
<key>NSInputMonitoringUsageDescription</key><string>SkyGlide shares your mouse and optional keyboard with a computer you paired.</string>
<key>NSHumanReadableCopyright</key><string>GPL-3.0-or-later</string>
</dict></plist>
PLIST
if [ "${SKYGLIDE_LOCAL_UPDATES:-0}" = 1 ]; then
    test "$SKYGLIDE_SIGN" != "-" || { echo "Local updates need a signing identity" >&2; exit 1; }
    plutil -insert SkyGlideLocalUpdates -bool YES "$app/Contents/Info.plist"
fi
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign "$SKYGLIDE_SIGN" "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" target/SkyGlide-macOS.zip
echo "Built $app and target/SkyGlide-macOS.zip"
