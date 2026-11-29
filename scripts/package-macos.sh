#!/usr/bin/env bash
# Builds a signed-locally (ad-hoc) app bundle and a DMG for one Mac architecture.
# Usage: scripts/package-macos.sh [arm64|x86_64]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ARCH="${1:-$(uname -m)}"
case "$ARCH" in
    arm64|aarch64) ARCH=arm64 ;;
    x86_64|amd64) ARCH=x86_64 ;;
    *) echo "Unsupported Mac architecture: $ARCH" >&2; exit 1 ;;
esac

VERSION="${VERSION:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
DIST="$ROOT/dist"
BUILD="$ROOT/build/macos-$ARCH"
mkdir -p "$DIST" "$BUILD"

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
echo "Building Carbon $VERSION for macOS $ARCH..."
cargo build --release --locked

STAGE="$BUILD/stage"
APP="$STAGE/Carbon.app"
rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 target/release/carbon "$APP/Contents/MacOS/carbon"
cp README.md "$STAGE/README.md"

# Turn the simple PNG into a proper macOS icon without using any brand artwork.
ICONSET="$BUILD/Carbon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" packaging/carbon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" packaging/carbon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Carbon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Carbon</string>
    <key>CFBundleDisplayName</key>
    <string>Carbon</string>
    <key>CFBundleIdentifier</key>
    <string>dev.carbon.chat</string>
    <key>CFBundleExecutable</key>
    <string>carbon</string>
    <key>CFBundleIconFile</key>
    <string>Carbon.icns</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP"
hdiutil create -volname "Carbon $ARCH" -srcfolder "$STAGE" -ov -format UDZO \
    "$DIST/Carbon-macos-$ARCH.dmg"

echo "Mac download is in $DIST"
ls -lh "$DIST/Carbon-macos-$ARCH.dmg"
