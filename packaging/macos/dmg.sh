#!/usr/bin/env bash
# Builds a universal .app bundle and wraps it in a .dmg. Runs on macOS.
#
#   packaging/macos/dmg.sh       # writes dist/Pc4-<version>-macos-universal.dmg
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST="$ROOT/dist"
WORK="$DIST/macos"
APP="$WORK/Pc4.app"
OUT="$DIST/Pc4-$VERSION-macos-universal.dmg"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
    "target/aarch64-apple-darwin/release/pc4" \
    "target/x86_64-apple-darwin/release/pc4" \
    -output "$APP/Contents/MacOS/pc4"
strip -x "$APP/Contents/MacOS/pc4"
chmod 755 "$APP/Contents/MacOS/pc4"

iconutil -c icns assets/icon.iconset -o "$APP/Contents/Resources/Pc4.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"

# Ad-hoc signature: enough for the bundle to launch after a right-click Open.
codesign --force --deep --sign - "$APP"

# Staging folder for the disk image: the app plus the usual drag target.
mkdir -p "$WORK/staging"
cp -R "$APP" "$WORK/staging/Pc4.app"
ln -s /Applications "$WORK/staging/Applications"

rm -f "$OUT"
hdiutil create -volname "Pc4 $VERSION" -srcfolder "$WORK/staging" -ov -format UDZO "$OUT"

echo "built $OUT"
