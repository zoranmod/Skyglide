#!/bin/sh
# Wrap the same signed app that goes into the updater ZIP. No install scripts.
set -eu
cd "$(dirname "$0")/.."
app=target/SkyGlide.app
plist="$app/Contents/Info.plist"
version=$(plutil -extract CFBundleShortVersionString raw -o - "$plist")
[ "$version" = "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)" ]
[ "$(plutil -extract CFBundleIdentifier raw -o - "$plist")" = com.zoranmod.skyglide ]
codesign --verify --strict "$app"
# Some versions of lipo treat the second architecture as another input file.
for arch in arm64 x86_64; do
    lipo "$app/Contents/MacOS/SkyGlide" -verify_arch "$arch"
done
work=$(mktemp -d "$PWD/target/installer.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/root" "$work/resources"
ditto "$app" "$work/root/SkyGlide.app"
# Never update an old, misplaced app in Downloads instead of Applications.
pkgbuild --analyze --root "$work/root" "$work/components.plist"
[ "$(plutil -extract 0.RootRelativeBundlePath raw -o - "$work/components.plist")" = SkyGlide.app ]
plutil -replace 0.BundleIsRelocatable -bool false "$work/components.plist"
plutil -replace 0.BundleIsVersionChecked -bool true "$work/components.plist"
plutil -replace 0.BundleHasStrictIdentifier -bool true "$work/components.plist"
plutil -replace 0.BundleOverwriteAction -string upgrade "$work/components.plist"
pkgbuild --root "$work/root" --component-plist "$work/components.plist" \
    --identifier com.zoranmod.skyglide.pkg --version "$version" --install-location /Applications \
    "$work/Application.pkg"
cat > "$work/Distribution" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>SkyGlide $version</title>
  <options customize="never" allow-external-scripts="no" hostArchitectures="arm64,x86_64"/>
  <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
  <welcome file="Welcome.html" mime-type="text/html"/>
  <conclusion file="Done.html" mime-type="text/html"/>
  <volume-check><allowed-os-versions><os-version min="13.0"/></allowed-os-versions></volume-check>
  <choices-outline><line choice="app"/></choices-outline>
  <choice id="app" title="SkyGlide" visible="false"><pkg-ref id="com.zoranmod.skyglide.pkg"/></choice>
  <pkg-ref id="com.zoranmod.skyglide.pkg" version="$version" onConclusion="none">#Application.pkg</pkg-ref>
  <pkg-ref id="com.zoranmod.skyglide.pkg"><must-close><app id="com.zoranmod.skyglide"/></must-close></pkg-ref>
</installer-gui-script>
EOF
cat > "$work/resources/Welcome.html" <<EOF
<html><head><meta charset="utf-8"><style>body{font:13px -apple-system}h2{font-size:19px}p{line-height:1.45}</style></head>
<body><h2>Welcome to SkyGlide</h2>
<p>Share your mouse and keyboard between nearby Macs and Windows PCs.</p>
<p>This installer will place <b>SkyGlide $version</b> in <b>Applications</b>. Your existing names, settings and pairings will stay on this Mac.</p>
<p>If SkyGlide is running, quit it from the menu bar before continuing.</p></body></html>
EOF
cat > "$work/resources/Done.html" <<EOF
<html><head><meta charset="utf-8"><style>body{font:13px -apple-system}h2{font-size:19px}p{line-height:1.45}</style></head>
<body><h2>SkyGlide is in Applications</h2>
<p>Open <b>Finder → Applications → SkyGlide</b>. Click the SkyGlide icon in the menu bar.</p>
<p>Choose <b>Pair a computer</b> on both devices and confirm the matching codes. Drag the screens into their real order in Settings.</p>
<p>To open SkyGlide automatically, enable <b>Start at login</b> in Settings.</p></body></html>
EOF
set -- --distribution "$work/Distribution" --resources "$work/resources" --package-path "$work"
if [ -n "${SKYGLIDE_INSTALLER_SIGN:-}" ]; then
    set -- "$@" --sign "$SKYGLIDE_INSTALLER_SIGN"
fi
productbuild "$@" target/SkyGlide-macOS.pkg
