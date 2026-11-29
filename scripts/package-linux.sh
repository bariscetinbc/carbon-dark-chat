#!/usr/bin/env bash
# Builds the plain Linux archive and a single-file AppImage from this checkout.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
DIST="$ROOT/dist"
BUILD="$ROOT/build/linux"
mkdir -p "$DIST" "$BUILD"

echo "Building Carbon $VERSION for Linux..."
cargo build --release --locked

# Plain, portable Linux download.
rm -rf "$BUILD/tarball"
mkdir -p "$BUILD/tarball"
install -m 755 target/release/carbon "$BUILD/tarball/carbon"
cp README.md "$BUILD/tarball/README.md"
tar -C "$BUILD/tarball" -czf "$DIST/carbon-linux-x86_64.tar.gz" carbon README.md

# AppImage tools. appimagetool is extracted so no FUSE mount is needed while
# building; the linuxdeploy AppImage is run the same way below.
LINUXDEPLOY_URL="https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage"
APPIMAGETOOL_URL="https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage"
if [ ! -x "$BUILD/linuxdeploy.AppImage" ]; then
    curl -fsSL "$LINUXDEPLOY_URL" -o "$BUILD/linuxdeploy.AppImage"
    chmod +x "$BUILD/linuxdeploy.AppImage"
fi
if [ ! -x "$BUILD/appimagetool.AppImage" ]; then
    curl -fsSL "$APPIMAGETOOL_URL" -o "$BUILD/appimagetool.AppImage"
    chmod +x "$BUILD/appimagetool.AppImage"
fi
if [ ! -x "$BUILD/squashfs-root/AppRun" ]; then
    (cd "$BUILD" && ./appimagetool.AppImage --appimage-extract >/dev/null)
    chmod +x "$BUILD/squashfs-root/AppRun"
fi
mkdir -p "$BUILD/tools"
ln -sf "$BUILD/squashfs-root/AppRun" "$BUILD/tools/appimagetool"
export PATH="$BUILD/tools:$PATH"

APPDIR="$BUILD/AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/512x512/apps"
install -m 755 target/release/carbon "$APPDIR/usr/bin/carbon"
cp packaging/carbon.desktop "$APPDIR/usr/share/applications/carbon.desktop"
cp packaging/carbon.png "$APPDIR/usr/share/icons/hicolor/512x512/apps/carbon.png"

export LDAI_OUTPUT="$DIST/carbon-x86_64.AppImage"
export LDAI_NO_APPSTREAM=1
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"
"$BUILD/linuxdeploy.AppImage" --appimage-extract-and-run \
    --appdir "$APPDIR" \
    --executable target/release/carbon \
    --desktop-file packaging/carbon.desktop \
    --icon-file packaging/carbon.png \
    --output appimage

echo "Linux downloads are in $DIST"
ls -lh "$DIST/carbon-linux-x86_64.tar.gz" "$DIST/carbon-x86_64.AppImage"
