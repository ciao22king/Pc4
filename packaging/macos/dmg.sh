#!/usr/bin/env bash
# Builds a universal .app bundle and wraps it in a .dmg. Runs on macOS.
#
#   packaging/macos/dmg.sh       # writes dist/Pc4-<version>-macos-universal.dmg
#
# The bundle ships MoltenVK, the Vulkan implementation on Metal, so the app has
# a working Vulkan device on machines without a Vulkan driver. `NO_MOLTENVK=1`
# skips it, `MOLTENVK_DYLIB=/path/libMoltenVK.dylib` uses a local copy.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST="$ROOT/dist"
WORK="$DIST/macos"
APP="$WORK/Pc4.app"
OUT="$DIST/Pc4-$VERSION-macos-universal.dmg"
MOLTENVK_VERSION="${MOLTENVK_VERSION:-1.3.0}"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"

lipo -create \
    "target/aarch64-apple-darwin/release/pc4" \
    "target/x86_64-apple-darwin/release/pc4" \
    -output "$APP/Contents/MacOS/pc4"
strip -x "$APP/Contents/MacOS/pc4"
chmod 755 "$APP/Contents/MacOS/pc4"

iconutil -c icns assets/icon.iconset -o "$APP/Contents/Resources/Pc4.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"

# Vulkan on Metal. The emulator loads libMoltenVK.dylib from Contents/Frameworks
# by path, so no loader or ICD registration is needed.
if [[ "${NO_MOLTENVK:-0}" != "1" ]]; then
    DYLIB="${MOLTENVK_DYLIB:-}"
    if [[ -z "$DYLIB" ]]; then
        ARCHIVE="$DIST/tools/MoltenVK-macos.tar"
        mkdir -p "$DIST/tools"
        if [[ ! -f "$ARCHIVE" ]]; then
            echo "fetching MoltenVK $MOLTENVK_VERSION"
            curl -fsSL -o "$ARCHIVE" \
                "https://github.com/KhronosGroup/MoltenVK/releases/download/v$MOLTENVK_VERSION/MoltenVK-macos.tar"
        fi
        EXTRACT="$DIST/tools/moltenvk"
        rm -rf "$EXTRACT"
        mkdir -p "$EXTRACT"
        tar -xf "$ARCHIVE" -C "$EXTRACT"
        DYLIB="$(find "$EXTRACT" -name libMoltenVK.dylib -path '*macOS*' | head -1)"
        LICENSE="$(find "$EXTRACT" -name LICENSE | head -1)"
        [[ -n "$DYLIB" ]] || { echo "MoltenVK archive has no dylib" >&2; exit 1; }
        if [[ -n "$LICENSE" ]]; then
            install -m 644 "$LICENSE" "$APP/Contents/Resources/MoltenVK-LICENSE"
        fi
    fi
    install -m 755 "$DYLIB" "$APP/Contents/Frameworks/libMoltenVK.dylib"
    echo "bundled MoltenVK $MOLTENVK_VERSION"
fi

# Ad-hoc signature: enough for the bundle to launch after a right-click Open.
codesign --force --deep --sign - "$APP"

# Staging folder for the disk image: the app plus the usual drag target.
mkdir -p "$WORK/staging"
cp -R "$APP" "$WORK/staging/Pc4.app"
ln -s /Applications "$WORK/staging/Applications"

rm -f "$OUT"
hdiutil create -volname "Pc4 $VERSION" -srcfolder "$WORK/staging" -ov -format UDZO "$OUT"

echo "built $OUT"
