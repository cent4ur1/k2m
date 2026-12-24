#!/usr/bin/env bash
set -euo pipefail

# Builds Key to Mouse (K2M) for macOS and creates a self-contained app bundle in dist/.
# Contains no secrets, signing identities, or personal paths.
# Usage: ./scripts/build-macos.sh [--target aarch64-apple-darwin|x86_64-apple-darwin]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET="${2:-}"
      shift 2
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

cd "${ROOT_DIR}"
VERSION="$(awk -F'"' '/^version =/{print $2; exit}' Cargo.toml)"

if [[ -n "${TARGET}" ]]; then
  cargo build --release --target "${TARGET}"
  BIN_PATH="target/${TARGET}/release/k2m"
  ARCH_LABEL="${TARGET%%-*}"
else
  cargo build --release
  BIN_PATH="target/release/k2m"
  ARCH_LABEL="$(uname -m)"
fi

APP_DIR="${ROOT_DIR}/dist/macos-${ARCH_LABEL}/Key to Mouse.app"
rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"

cp "${BIN_PATH}" "${APP_DIR}/Contents/MacOS/k2m"
chmod +x "${APP_DIR}/Contents/MacOS/k2m"
cp "${ROOT_DIR}/assets/icons/k2m.icns" "${APP_DIR}/Contents/Resources/k2m.icns"

cat > "${APP_DIR}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Key to Mouse</string>
  <key>CFBundleDisplayName</key>
  <string>Key to Mouse</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.cent4ur1.k2m</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>k2m</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleIconFile</key>
  <string>k2m</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

echo "Built macOS app bundle: ${APP_DIR}"
