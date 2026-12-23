#!/usr/bin/env bash
# Build K2M.app — a self-contained macOS application bundle in dist/.
#
# Usage:
#   scripts/bundle.sh              Build the release binary and dist/K2M.app
#   scripts/bundle.sh --install    Also copy K2M.app to /Applications
#   scripts/bundle.sh --open       Also open the freshly built app
#
# The icon is rendered in code (`k2m --export-icon`) and assembled into an
# .icns with the standard macOS tools, so no binary artwork lives in git.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

INSTALL=0
OPEN_APP=0
for arg in "$@"; do
    case "$arg" in
        --install) INSTALL=1 ;;
        --open) OPEN_APP=1 ;;
        -h|--help)
            sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "bundle.sh: unknown option: $arg" >&2
            exit 2
            ;;
    esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "bundle.sh: K2M.app can only be assembled on macOS." >&2
    exit 1
fi

APP_NAME="K2M"
BUNDLE="$ROOT/dist/$APP_NAME.app"
BUILD_TMP="$(mktemp -d "${TMPDIR:-/tmp}/k2m-bundle.XXXXXX")"
trap 'rm -rf "$BUILD_TMP"' EXIT

echo "==> Building release binary"
cargo build --release

BIN="$ROOT/target/release/k2m"
VERSION="$("$BIN" --version | awk '{print $2}')"
echo "==> Assembling $APP_NAME.app (v$VERSION)"

rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"
cp "$BIN" "$BUNDLE/Contents/MacOS/k2m"
chmod 755 "$BUNDLE/Contents/MacOS/k2m"

# Info.plist with the version from Cargo.toml.
sed "s/@VERSION@/$VERSION/g" "$ROOT/packaging/Info.plist" > "$BUNDLE/Contents/Info.plist"
printf 'APPL????' > "$BUNDLE/Contents/PkgInfo"

# App icon: render a 1024px PNG, derive every iconset size, convert to .icns.
echo "==> Rendering app icon"
ICONSET="$BUILD_TMP/AppIcon.iconset"
mkdir -p "$ICONSET"
"$BIN" --export-icon "$BUILD_TMP/icon-1024.png" > /dev/null
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$BUILD_TMP/icon-1024.png" \
        --out "$ICONSET/icon_${size}x${size}.png" > /dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$BUILD_TMP/icon-1024.png" \
        --out "$ICONSET/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$ICONSET" -o "$BUNDLE/Contents/Resources/AppIcon.icns"

# Ad-hoc signature. macOS anchors Accessibility permission to the code
# signature; with a Developer ID or a stable self-signed certificate (set
# K2M_SIGN_IDENTITY) the permission survives rebuilds, with ad-hoc "-" it has
# to be granted again after each build.
SIGN_IDENTITY="${K2M_SIGN_IDENTITY:--}"
echo "==> Signing with identity: $SIGN_IDENTITY"
codesign --force --deep --options runtime --sign "$SIGN_IDENTITY" "$BUNDLE" 2>/dev/null \
    || codesign --force --deep --sign "$SIGN_IDENTITY" "$BUNDLE"

echo "==> Built $BUNDLE"

if [[ "$INSTALL" == "1" ]]; then
    DEST="${K2M_INSTALL_DIR:-/Applications}"
    echo "==> Installing to $DEST/$APP_NAME.app"
    rm -rf "${DEST:?}/$APP_NAME.app"
    cp -R "$BUNDLE" "$DEST/$APP_NAME.app"
    echo "    Installed. Open it once and grant Accessibility in System Settings."
fi

if [[ "$OPEN_APP" == "1" ]]; then
    open "$BUNDLE"
fi
