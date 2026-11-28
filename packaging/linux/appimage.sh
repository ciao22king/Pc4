#!/usr/bin/env bash
# Builds a portable AppImage from an already-built release binary.
#
#   packaging/linux/appimage.sh            # writes dist/Pc4-<version>-<arch>.AppImage
#
# Set APPIMAGETOOL to use a copy you already have, or NO_BUILD=1 to skip cargo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(uname -m)"
DIST="$ROOT/dist"
WORK="$DIST/appimage"
TOOLS="$DIST/tools"
APPDIR="$WORK/Pc4.AppDir"
OUT="$DIST/Pc4-$VERSION-$ARCH.AppImage"

if [[ "${NO_BUILD:-0}" != "1" ]]; then
    cargo build --release
fi

rm -rf "$WORK"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
         "$TOOLS"

install -m 755 target/release/pc4 "$APPDIR/usr/bin/pc4"
install -m 644 packaging/linux/pc4.desktop "$APPDIR/usr/share/applications/pc4.desktop"
install -m 644 assets/icon.png "$APPDIR/usr/share/icons/hicolor/512x512/apps/pc4.png"
# The bundle root repeats the desktop file and the icon, as AppImage expects.
cp "$APPDIR/usr/share/applications/pc4.desktop" "$APPDIR/pc4.desktop"
cp assets/icon.png "$APPDIR/pc4.png"
ln -sf usr/share/icons/hicolor/512x512/apps/pc4.png "$APPDIR/.DirIcon"

cat > "$APPDIR/AppRun" <<'LAUNCHER'
#!/bin/sh
# Runs the emulator with the caller's arguments. The GPU driver, the X11 or
# Wayland libraries and the session bus come from the host on purpose.
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/pc4" "$@"
LAUNCHER
chmod 755 "$APPDIR/AppRun"

if [[ -z "${APPIMAGETOOL:-}" ]]; then
    APPIMAGETOOL="$TOOLS/appimagetool-$ARCH.AppImage"
    if [[ ! -x "$APPIMAGETOOL" ]]; then
        echo "fetching appimagetool"
        curl -fsSL -o "$APPIMAGETOOL" \
            "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
        chmod +x "$APPIMAGETOOL"
    fi
fi

# appimagetool is itself an AppImage: extract-and-run avoids needing FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH
"$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT"

echo "built $OUT"
