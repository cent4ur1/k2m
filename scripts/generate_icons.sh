#!/usr/bin/env bash
set -euo pipefail

# Generates macOS (.icns), Windows (.ico), Linux hicolor PNGs (16..512 px),
# and menu bar / system tray PNGs from the unmodified master SVG and small solid pointer SVG.
# Requires: rsvg-convert (supports SVG feGaussianBlur & feDropShadow), python3, and iconutil (on macOS).

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ICON_DIR="${ROOT_DIR}/assets/icons"
MASTER_SVG="${ICON_DIR}/k2m_icon.svg"
SMALL_SVG="${ICON_DIR}/k2m_small.svg"
TRAY_TEMPLATE_SVG="${ICON_DIR}/k2m_tray_template.svg"
LINUX_DIR="${ICON_DIR}/linux"

if ! command -v rsvg-convert >/dev/null 2>&1; then
  echo "Error: rsvg-convert is required (librsvg supports SVG blur and shadows)." >&2
  exit 1
fi

# 1. Linux hicolor PNGs (16..512 px):
#    - 16, 24, 32 px use the simple solid pointer (no characters, light & dark readable).
#    - 48, 64, 128, 256, 512 px use the unmodified master SVG.
for size in 16 24 32; do
  mkdir -p "${LINUX_DIR}/${size}x${size}"
  rsvg-convert -w "${size}" -h "${size}" "${SMALL_SVG}" -o "${LINUX_DIR}/${size}x${size}/k2m.png"
done

for size in 48 64 128 256 512; do
  mkdir -p "${LINUX_DIR}/${size}x${size}"
  rsvg-convert -w "${size}" -h "${size}" "${MASTER_SVG}" -o "${LINUX_DIR}/${size}x${size}/k2m.png"
done

# 2. Tray icons (simple solid pointer, no characters):
#    - tray.png (32x32, outlined solid pointer for Windows & Linux light/dark trays)
#    - tray_template.png (36x36 @2x monochrome silhouette for macOS NSStatusItem template)
rsvg-convert -w 32 -h 32 "${SMALL_SVG}" -o "${ICON_DIR}/tray.png"
rsvg-convert -w 36 -h 36 "${TRAY_TEMPLATE_SVG}" -o "${ICON_DIR}/tray_template.png"

# 3. Windows .ico (16, 24, 32 from small solid pointer; 48, 64, 128, 256 from master SVG).
python3 - "${LINUX_DIR}" "${ICON_DIR}/k2m.ico" <<'PY'
import os
import struct
import sys

linux_dir, out_ico = sys.argv[1], sys.argv[2]
sizes = [16, 24, 32, 48, 64, 128, 256]
images = []
for s in sizes:
    p = os.path.join(linux_dir, f"{s}x{s}", "k2m.png")
    with open(p, "rb") as f:
        images.append((s, f.read()))

# Standard ICO header: reserved(0), type(1=icon), count
header = struct.pack("<HHH", 0, 1, len(images))
offset = 6 + 16 * len(images)
entries = []
for s, data in images:
    dim = 0 if s >= 256 else s
    entries.append(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
    offset += len(data)

with open(out_ico, "wb") as f:
    f.write(header)
    for e in entries:
        f.write(e)
    for _, data in images:
        f.write(data)
PY

# 4. macOS .icns via iconutil (16/32 px use small solid pointer; 64..1024 px use master SVG).
if command -v iconutil >/dev/null 2>&1; then
  TMP_DIR="$(mktemp -d /tmp/k2m-iconset.XXXXXX)"
  TMP_ICONSET="${TMP_DIR}/k2m.iconset"
  mkdir -p "${TMP_ICONSET}"
  trap 'rm -rf "${TMP_DIR}"' EXIT

  rsvg-convert -w 16   -h 16   "${SMALL_SVG}"  -o "${TMP_ICONSET}/icon_16x16.png"
  rsvg-convert -w 32   -h 32   "${SMALL_SVG}"  -o "${TMP_ICONSET}/icon_16x16@2x.png"
  rsvg-convert -w 32   -h 32   "${SMALL_SVG}"  -o "${TMP_ICONSET}/icon_32x32.png"
  rsvg-convert -w 64   -h 64   "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_32x32@2x.png"
  rsvg-convert -w 128  -h 128  "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_128x128.png"
  rsvg-convert -w 256  -h 256  "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_128x128@2x.png"
  rsvg-convert -w 256  -h 256  "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_256x256.png"
  rsvg-convert -w 512  -h 512  "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_256x256@2x.png"
  rsvg-convert -w 512  -h 512  "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_512x512.png"
  rsvg-convert -w 1024 -h 1024 "${MASTER_SVG}" -o "${TMP_ICONSET}/icon_512x512@2x.png"

  iconutil -c icns "${TMP_ICONSET}" -o "${ICON_DIR}/k2m.icns"
else
  echo "Warning: iconutil not found (non-macOS host); skipping .icns generation." >&2
fi

echo "Generated icons in ${ICON_DIR}:"
ls -lh "${ICON_DIR}/k2m.ico" "${ICON_DIR}/tray.png" "${ICON_DIR}/tray_template.png"
if [[ -f "${ICON_DIR}/k2m.icns" ]]; then
  ls -lh "${ICON_DIR}/k2m.icns"
fi
