#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "error: native render smoke requires macOS" >&2
    exit 1
fi

./scripts/assert-no-ci.sh
cargo build --locked -p acro-platform-macos --example native_render

app="$root/target/Acrolium.app"
mkdir -p "$app/Contents/MacOS"
ln -sf "$root/target/debug/examples/native_render" "$app/Contents/MacOS/native_render"
cat >"$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>native_render</string>
  <key>CFBundleIdentifier</key><string>dev.acrolium.native-render</string>
  <key>CFBundleName</key><string>Acrolium</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>0.0.1</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
</dict>
</plist>
PLIST

/usr/bin/open -n -W "$app"

python3 - "$root/target/native-captures" <<'PY'
import json
import struct
import sys
import zlib
from pathlib import Path

directory = Path(sys.argv[1])
status = json.loads((directory / "run-status.json").read_text())
assert status["successful"] is True, status
assert status["capture_count"] == 9, status
assert status["steady_redraw_uploaded_bytes"] == 0, status
assert status["scroll_uploaded_bytes"] == 16, status

names = (
    "basic-800x600",
    "basic-320x480",
    "basic-1000x600",
    "tall-top-320x480",
    "tall-scrolled-320x480",
    "lists-400x500",
    "links-420x520",
    "images-440x540",
    "author-css-500x520",
)
for name in names:
    capture = directory / f"{name}.ppm"
    metadata = json.loads(capture.with_suffix(".json").read_text())
    lines = capture.read_bytes().split(b"\n", 3)
    assert len(lines) == 4 and lines[0] == b"P6" and lines[2] == b"255", name
    width, height = map(int, lines[1].split())
    assert [width, height] == metadata["physical_size"], name
    assert len(lines[3]) == width * height * 3, name
    stride = width * 3
    raw = b"".join(b"\0" + lines[3][y * stride : (y + 1) * stride] for y in range(height))

    def chunk(kind, payload):
        return (
            struct.pack(">I", len(payload))
            + kind
            + payload
            + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
        )

    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )
    capture.with_suffix(".png").write_bytes(png)

top = json.loads((directory / "tall-top-320x480.json").read_text())
scrolled = json.loads((directory / "tall-scrolled-320x480.json").read_text())
assert top["content_height"] > top["logical_viewport"][1], top
assert top["scene_generation"] == scrolled["scene_generation"], (top, scrolled)
assert top["scroll_offset"][1] == 0, top
assert scrolled["scroll_offset"][1] == 120, scrolled
assert scrolled["uploaded_bytes"] == 16, scrolled
lists = json.loads((directory / "lists-400x500.json").read_text())
assert lists["logical_viewport"] == [400, 500], lists
assert lists["physical_size"] == [800, 1000], lists
assert lists["scene_generation"] == 6, lists
links = json.loads((directory / "links-420x520.json").read_text())
assert links["logical_viewport"] == [420, 520], links
assert links["physical_size"] == [840, 1040], links
assert links["scene_generation"] == 7, links
images = json.loads((directory / "images-440x540.json").read_text())
assert images["logical_viewport"] == [440, 540], images
assert images["physical_size"] == [880, 1080], images
assert images["scene_generation"] == 8, images
css = json.loads((directory / "author-css-500x520.json").read_text())
assert css["logical_viewport"] == [500, 520], css
assert css["physical_size"] == [1000, 1040], css
assert css["scene_generation"] == 9, css
print("native render smoke passed: nine frames, zero unchanged uploads, 16-byte scroll transform")
PY
