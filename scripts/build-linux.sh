#!/usr/bin/env bash
set -euo pipefail

# Builds Key to Mouse (K2M) for Linux (X11 and Wayland) — UNTESTED PREVIEW.
# Contains no secrets or personal paths.
# Usage: ./scripts/build-linux.sh [--target x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu]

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

if [[ -n "${TARGET}" ]]; then
  cargo build --release --target "${TARGET}"
  BIN_PATH="target/${TARGET}/release/k2m"
  ARCH_LABEL="${TARGET%%-*}"
else
  cargo build --release
  BIN_PATH="target/release/k2m"
  ARCH_LABEL="$(uname -m)"
fi

STAGE_DIR="${ROOT_DIR}/dist/k2m-linux-${ARCH_LABEL}-untested-preview"
rm -rf "${STAGE_DIR}"
mkdir -p "${STAGE_DIR}/bin" "${STAGE_DIR}/share/applications"

cp "${BIN_PATH}" "${STAGE_DIR}/bin/k2m"
chmod +x "${STAGE_DIR}/bin/k2m"
cp "${ROOT_DIR}/LICENSE" "${STAGE_DIR}/LICENSE"
cp "${ROOT_DIR}/docs/wayland.md" "${STAGE_DIR}/WAYLAND.md"

for size in 16 24 32 48 64 128 256 512; do
  mkdir -p "${STAGE_DIR}/share/icons/hicolor/${size}x${size}/apps"
  cp "${ROOT_DIR}/assets/icons/linux/${size}x${size}/k2m.png" \
     "${STAGE_DIR}/share/icons/hicolor/${size}x${size}/apps/k2m.png"
done

cat > "${STAGE_DIR}/share/applications/k2m.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Key to Mouse
GenericName=Keyboard Mouse Controller
Comment=Control the mouse pointer entirely from the keyboard
Exec=k2m
Icon=k2m
Terminal=false
Categories=Utility;Accessibility;
EOF

cat > "${STAGE_DIR}/PREVIEW.txt" <<'EOF'
Key to Mouse (K2M) — Linux Build (UNTESTED PREVIEW)

This Linux build (X11 and Wayland) has not yet been verified on physical Linux hardware.
See WAYLAND.md for Wayland compositor limitations and required permissions.
EOF

echo "Staged Linux preview build: ${STAGE_DIR}"
