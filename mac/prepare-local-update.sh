#!/bin/sh
# Release-time only. Never ship the locally signed copy or signing identity.
set -eu
umask 077
cd "$(dirname "$0")/.."
: "${SKYGLIDE_SIGN:?Set SKYGLIDE_SIGN to the installed Apple Development identity}"
installed=/Applications/SkyGlide.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
zip="target/desktop-update/SkyGlide-$version-macOS-Universal.zip"
req=$(codesign -d -r- "$installed" 2>/dev/null | sed -n 's/^designated => //p')
case "$req" in
    *'Apple Development:'*) ;;
    *) echo "Expected an installed Apple Development build" >&2; exit 1 ;;
esac
codesign --verify --strict --all-architectures -R "=$req" "$installed"
root="${SKYGLIDE_PREPARE_HOME:-$HOME}/Library/Application Support/SkyGlideUpdates"
mkdir -p "$root"
work=$(mktemp -d "$root/.prepare.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
cp "$zip" "$work/source.zip"
hash=$(shasum -a 256 "$work/source.zip" | cut -d' ' -f1)
test "${#hash}" -eq 64
# Check the original release manifest and every staged package before signing.
cargo test --locked --offline --bin skyglide -- --exact update::tests::staged_desktop_update --ignored > "$work/check.log"
grep -q 'test result: ok. 1 passed' "$work/check.log"
cmp "$work/source.zip" "$zip"
ditto -x -k "$work/source.zip" "$work"
app="$work/SkyGlide.app"
plist="$app/Contents/Info.plist"
test -d "$app" && test ! -L "$app"
codesign --verify --strict --all-architectures "$app"
codesign -dv "$app" 2>&1 | grep -qx 'Signature=adhoc'
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = com.zoranmod.skyglide
test "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$version"
test "$(plutil -extract CFBundleExecutable raw "$plist")" = SkyGlide
plutil -insert SkyGlideLocalUpdates -bool YES "$plist"
plutil -insert SkyGlideSourceSHA256 -string "$hash" "$plist"
codesign --force --sign "$SKYGLIDE_SIGN" "$app"
codesign --verify --strict --all-architectures -R "=$req" "$app"
dest="$root/$hash/SkyGlide.update"
mkdir -p "$root/$hash"
if test -e "$dest" || test -L "$dest"; then
    echo "Update already staged. Refusing to overwrite it." >&2
    exit 1
fi
mv -n "$app" "$dest"
codesign --verify --strict --all-architectures -R "=$req" "$dest"
echo "Prepared local SkyGlide $version for $hash"
