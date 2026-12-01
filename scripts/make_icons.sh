#!/usr/bin/env bash
# Regenerate the platform icons from assets/logo.svg.
#
#   ./scripts/make_icons.sh
#
# Writes assets/icons/auto.icns (macOS), assets/icons/auto.ico (Windows) and
# PNGs for Linux. The results are committed, so release builds never need
# rsvg-convert or iconutil — only run this after changing the logo.
# Needs: rsvg-convert (brew install librsvg), python3; iconutil on macOS.

set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SVG="$ROOT/assets/logo.svg"
OUT="$ROOT/assets/icons"
command -v rsvg-convert >/dev/null || { echo "rsvg-convert not found (brew install librsvg)" >&2; exit 1; }

mkdir -p "$OUT"
for size in 16 32 48 64 128 256 512 1024; do
  rsvg-convert -w "$size" -h "$size" "$SVG" -o "$OUT/auto-$size.png"
done

# macOS .icns via an .iconset folder.
if command -v iconutil >/dev/null; then
  set_dir="$(mktemp -d)/auto.iconset"
  mkdir -p "$set_dir"
  for size in 16 32 128 256 512; do
    cp "$OUT/auto-$size.png" "$set_dir/icon_${size}x${size}.png"
    cp "$OUT/auto-$((size * 2)).png" "$set_dir/icon_${size}x${size}@2x.png"
  done
  iconutil -c icns "$set_dir" -o "$OUT/auto.icns"
fi

# Windows .ico: PNG-compressed entries (supported since Vista).
python3 - "$OUT" <<'PY'
import struct, sys, pathlib
out = pathlib.Path(sys.argv[1])
sizes = [16, 32, 48, 64, 128, 256]
blobs = [(out / f"auto-{s}.png").read_bytes() for s in sizes]
header = struct.pack("<HHH", 0, 1, len(sizes))
offset = 6 + 16 * len(sizes)
entries = b""
for s, b in zip(sizes, blobs):
    dim = 0 if s >= 256 else s  # 0 means 256 in the ICO format
    entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(b), offset)
    offset += len(b)
(out / "auto.ico").write_bytes(header + entries + b"".join(blobs))
PY

# Keep only the sizes something actually uses.
rm -f "$OUT"/auto-{16,32,48,64,1024}.png
echo "icons written to $OUT"
ls -1 "$OUT"
