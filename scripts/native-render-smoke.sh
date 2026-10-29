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

python3 - "$root/target/native-captures" "$root" <<'PY'
import json
import os
import platform
import struct
import sys
import zlib
from pathlib import Path

directory = Path(sys.argv[1])
root = Path(sys.argv[2])
evidence_directory = root / "docs/evidence/native-render"
update_evidence = os.environ.get("ACRO_UPDATE_NATIVE_EVIDENCE") == "1"


def read_simple_rgb_png(path):
    data = path.read_bytes()
    assert data.startswith(b"\x89PNG\r\n\x1a\n"), path
    cursor = 8
    width = height = None
    idat = bytearray()
    while cursor < len(data):
        assert cursor + 12 <= len(data), path
        length = struct.unpack(">I", data[cursor : cursor + 4])[0]
        kind = data[cursor + 4 : cursor + 8]
        payload_start = cursor + 8
        payload_end = payload_start + length
        assert payload_end + 4 <= len(data), path
        payload = data[payload_start:payload_end]
        expected_crc = struct.unpack(">I", data[payload_end : payload_end + 4])[0]
        assert zlib.crc32(kind + payload) & 0xFFFFFFFF == expected_crc, path
        cursor = payload_end + 4
        if kind == b"IHDR":
            width, height, depth, color_type, compression, filtering, interlace = struct.unpack(
                ">IIBBBBB", payload
            )
            assert (depth, color_type, compression, filtering, interlace) == (8, 2, 0, 0, 0), path
        elif kind == b"IDAT":
            idat.extend(payload)
        elif kind == b"IEND":
            break
    assert width is not None and height is not None, path
    decoded = zlib.decompress(bytes(idat))
    stride = width * 3
    assert len(decoded) == (stride + 1) * height, path
    rows = []
    for row_index in range(height):
        start = row_index * (stride + 1)
        assert decoded[start] == 0, path
        rows.append(decoded[start + 1 : start + 1 + stride])
    return width, height, b"".join(rows)


status = json.loads((directory / "run-status.json").read_text())
assert status["successful"] is True, status
assert status["capture_count"] == 10, status
assert status["steady_redraw_uploaded_bytes"] == 0, status
assert status["scroll_uploaded_bytes"] == 16, status
assert status["image_redraw_uploaded_bytes"] == 0, status
assert status["image_redraw_scene_rebuilt"] is False, status
assert status["image_redraw_texture_count"] == 2, status
assert status["image_redraw_texture_bytes"] == 4096, status
assert status["image_redraw_texture_upload_bytes"] == 0, status
assert status["image_redraw_image_draw_call_count"] == 3, status
assert status["image_trim_gpu_capacity"] > 0, status
assert status["image_trim_idempotent"] is True, status
assert status["image_restore_uploaded_bytes"] > 0, status
assert status["image_restore_scene_rebuilt"] is True, status
assert status["image_restore_texture_count"] == 2, status
assert status["image_restore_texture_bytes"] == 4096, status
assert status["image_restore_texture_upload_bytes"] == 4096, status
assert status["opacity_resize_probe_budget_rejected"] is True, status
assert status["opacity_resize_pending_after_rejection"] is True, status
assert status["opacity_resize_recovery_pixels_match"] is True, status
assert status["opacity_target_accounting_unchanged_after_rejection"] is True, status
assert status["opacity_target_bytes_before_rejection"] == status["opacity_target_bytes_after_recovery"], status
assert 0 < status["opacity_target_bytes_after_recovery"] <= 64 * 1024 * 1024, status
assert status["opacity_recovery_submissions"] == 1, status
assert status["steady_redraw_frame_target_bytes"] == 0, status
assert status["steady_redraw_draw_call_count"] == 1, status
assert status["scroll_frame_target_bytes"] == 0, status
assert status["scroll_draw_call_count"] == 4, status
assert status["block_scroll_probe_offset_upload_bytes"] == 16, status
assert status["block_scroll_probe_scene_rebuilt"] is False, status
assert status["block_scroll_probe_text_commands_processed"] == 0, status
assert status["reload_frame_target_bytes"] == 0, status
assert status["reload_draw_call_count"] == 5, status
for prefix in ("steady_redraw", "scroll"):
    assert status[f"{prefix}_scene_rebuilt"] is False, status
    assert status[f"{prefix}_text_commands_processed"] == 0, status
    assert status[f"{prefix}_glyph_rasterization_count"] == 0, status
assert status["reload_count"] == 16, status
assert status["reload_total_cpu_ns"] > 0, status
assert status["reload_shaping_cache_hit_count"] > 0, status
assert status["reload_gpu_capacity_before"] == status["reload_gpu_capacity_after"], status
assert status["reload_blit_buffer_bytes"] > 0, status
assert status["reload_glyph_cache_capacity_entries"] >= 1, status
assert status["reload_vertex_scratch_capacity_bytes"] > 0, status
assert status["reload_vertex_buffer_used_bytes"] > 0, status
assert status["reload_vertex_buffer_used_bytes"] <= status["reload_vertex_buffer_capacity_bytes"], status
assert status["reload_scene_command_count"] > 0, status
assert status["reload_scene_command_capacity"] >= status["reload_scene_command_count"], status
assert status["reload_scene_text_resource_count"] > 0, status
assert status["reload_scene_text_source_capacity_bytes"] >= status["reload_scene_text_source_bytes"], status
assert status["reload_glyph_atlas_dirty_bytes"] == 0, status
assert status["reload_glyph_atlas_upload_bytes"] == 0, status
author_css_metadata = json.loads((directory / "author-css-500x520.json").read_text())
for key in (
    "trim_glyph_atlas_capacity_bytes",
    "trim_glyph_atlas_dirty_bytes",
    "trim_glyph_cache_capacity_entries",
    "trim_vertex_scratch_capacity_bytes",
    "trim_vertex_buffer_used_bytes",
    "trim_vertex_buffer_capacity_bytes",
    "trim_frame_target_bytes",
):
    assert status[key] == 0, (key, status)
# The captured page can retain fewer buffers than the warmed reload renderer;
# both observations must still show that every measured releasable buffer was dropped.
assert status["trim_gpu_capacity_bytes"] <= (
    status["reload_gpu_capacity_before"]
    - author_css_metadata["renderer_vertex_buffer_capacity_bytes"]
    - author_css_metadata["renderer_viewport_overlay_vertex_buffer_capacity_bytes"]
    - (author_css_metadata["renderer_clip_context_buffer_bytes"] - 64)
), status
assert status["trim_idempotent"] is True, status
assert status["restore_uploaded_bytes"] > 0, status
assert status["restore_scene_rebuilt"] is True, status
assert status["restore_glyph_rasterization_count"] > 0, status
assert status["restore_glyph_atlas_dirty_bytes"] > 0, status
assert status["restore_glyph_atlas_dirty_bytes"] <= status["restore_glyph_atlas_upload_bytes"], status
assert status["restore_glyph_atlas_upload_bytes"] > 0, status
assert status["restore_glyph_atlas_capacity_bytes"] > 0, status
assert status["restore_vertex_scratch_capacity_bytes"] > 0, status
assert status["restore_vertex_buffer_used_bytes"] > 0, status
assert status["restore_vertex_buffer_used_bytes"] <= status["restore_vertex_buffer_capacity_bytes"], status
assert status["restore_frame_target_bytes"] == author_css_metadata["renderer_frame_target_bytes"], status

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
    "opacity-groups-121x80",
)
for name in names:
    capture = directory / f"{name}.ppm"
    metadata = json.loads(capture.with_suffix(".json").read_text())
    lines = capture.read_bytes().split(b"\n", 3)
    assert len(lines) == 4 and lines[0] == b"P6" and lines[2] == b"255", name
    width, height = map(int, lines[1].split())
    assert [width, height] == metadata["physical_size"], name
    assert metadata["page_zoom"] == 1.0, (name, metadata)
    assert len(lines[3]) == width * height * 3, name
    assert metadata["pipeline_parse_ns"] > 0, (name, metadata)
    assert metadata["pipeline_style_ns"] > 0, (name, metadata)
    assert metadata["pipeline_layout_ns"] > 0, (name, metadata)
    assert metadata["pipeline_paint_ns"] > 0, (name, metadata)
    assert metadata["renderer_glyph_atlas_dirty_bytes"] <= metadata["renderer_glyph_atlas_upload_bytes"], (
        name,
        metadata,
    )
    assert metadata["renderer_glyph_atlas_upload_bytes"] <= metadata["renderer_glyph_atlas_accounted_bytes"], (
        name,
        metadata,
    )
    assert (metadata["renderer_glyph_atlas_upload_region_count"] > 0) == (
        metadata["renderer_glyph_atlas_dirty_bytes"] > 0
    ), (name, metadata)
    overlay_command_count = 3 if name.startswith("tall-") else 0
    feedback_rect_count = 1 if name.startswith("tall-") else 0
    assert metadata["scene_command_count"] == (
        metadata["pipeline_paint_commands"] + overlay_command_count
    ), (name, metadata)
    assert metadata["scene_viewport_feedback_rect_count"] == feedback_rect_count, (name, metadata)
    assert metadata["renderer_viewport_feedback_rect_count"] == feedback_rect_count, (name, metadata)
    assert metadata["renderer_viewport_feedback_draw_call_count"] == feedback_rect_count, (name, metadata)
    selection_draw_call_count = 1 if name.startswith("tall-") else 0
    assert metadata["renderer_selection_draw_call_count"] == selection_draw_call_count, (name, metadata)
    assert metadata["scene_text_resource_count"] == metadata["pipeline_text_resource_count"], (name, metadata)
    assert metadata["scene_text_source_bytes"] <= metadata["scene_text_source_capacity_bytes"], (name, metadata)
    assert metadata["renderer_text_source_bytes"] <= metadata["renderer_text_source_capacity_bytes"], (name, metadata)
    assert metadata["pipeline_image_resource_count"] == metadata["scene_image_resource_count"], (name, metadata)
    assert metadata["pipeline_image_decoded_bytes"] == metadata["scene_image_decoded_bytes"], (name, metadata)
    assert metadata["renderer_image_texture_count"] <= metadata["scene_image_resource_count"], (name, metadata)
    assert metadata["renderer_image_texture_bytes"] <= metadata["scene_image_decoded_bytes"], (name, metadata)
    assert metadata["renderer_image_texture_upload_bytes"] <= metadata["renderer_image_texture_bytes"], (name, metadata)
    assert metadata["renderer_image_draw_call_count"] <= metadata["pipeline_image_fragments"], (name, metadata)
    assert metadata["renderer_shaping_cache_run_count"] <= 4096, (name, metadata)
    assert metadata["renderer_shaping_cache_retained_bytes"] <= 4 * 1024 * 1024, (name, metadata)
    assert metadata["renderer_fallback_font_face_count"] <= 8, (name, metadata)
    assert metadata["renderer_fallback_font_retained_bytes"] <= 32 * 1024 * 1024, (name, metadata)
    assert metadata["renderer_clip_context_count"] == metadata["scene_clip_context_count"], (name, metadata)
    assert metadata["renderer_clip_context_buffer_bytes"] >= 64, (name, metadata)
    assert metadata["renderer_clip_context_buffer_bytes"] % 64 == 0, (name, metadata)
    assert metadata["renderer_clip_context_scratch_capacity_bytes"] >= (
        metadata["renderer_clip_context_count"] + 1
    ) * 64, (name, metadata)
    expected_clip_upload = (
        metadata["renderer_clip_context_count"] + 1
    ) * 64 if metadata["renderer_scene_rebuilt"] and metadata["renderer_clip_context_count"] else 0
    assert metadata["renderer_clip_context_upload_bytes"] == expected_clip_upload, (name, metadata)
    assert metadata["renderer_glyph_atlas_accounted_bytes"] <= metadata["renderer_glyph_atlas_capacity_bytes"], (name, metadata)
    assert metadata["renderer_glyph_atlas_upload_bytes"] <= metadata["renderer_glyph_atlas_accounted_bytes"], (name, metadata)
    assert metadata["renderer_glyph_rasterization_count"] <= metadata["renderer_glyph_count"], (name, metadata)
    assert metadata["renderer_frame_target_bytes"] == width * height * 4, (name, metadata)
    assert metadata["renderer_opacity_target_retained_bytes"] == metadata[
        "renderer_opacity_target_required_bytes"
    ], (name, metadata)
    assert metadata["renderer_vertex_buffer_used_bytes"] <= metadata["renderer_vertex_buffer_capacity_bytes"], (name, metadata)
    assert metadata["renderer_gpu_capacity_bytes"] == (
        metadata["renderer_glyph_atlas_capacity_bytes"]
        + metadata["renderer_frame_target_bytes"]
        + metadata["renderer_opacity_target_retained_bytes"]
        + metadata["renderer_opacity_composite_vertex_buffer_bytes"]
        + 32
        + status["reload_blit_buffer_bytes"]
        + metadata["renderer_vertex_buffer_capacity_bytes"]
        + metadata["renderer_viewport_overlay_vertex_buffer_capacity_bytes"]
        + metadata["renderer_selection_vertex_buffer_capacity_bytes"]
        + metadata["renderer_viewport_feedback_vertex_buffer_capacity_bytes"]
        + metadata["renderer_clip_context_buffer_bytes"]
        + metadata["renderer_block_scroll_offset_buffer_bytes"]
        + metadata["renderer_image_texture_bytes"]
    ), (name, metadata)
    assert metadata["submission_count"] == 1, (name, metadata)
    if name == "opacity-groups-121x80":
        expected_draw_calls = 8
    elif name == "images-440x540":
        expected_draw_calls = 8
    elif name == "author-css-500x520":
        expected_draw_calls = 6
    elif name.startswith("tall-"):
        expected_draw_calls = 5
    else:
        expected_draw_calls = 2
    assert metadata["renderer_draw_call_count"] == expected_draw_calls, (name, metadata)
    if name != "tall-scrolled-320x480":
        assert metadata["renderer_scene_rebuilt"] is True, (name, metadata)
        if name == "opacity-groups-121x80":
            assert metadata["renderer_text_commands_processed"] == 0, (name, metadata)
        else:
            assert metadata["renderer_text_commands_processed"] > 0, (name, metadata)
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
    generated_png = capture.with_suffix(".png")
    generated_png.write_bytes(png)
    baseline_png = evidence_directory / f"{name}.png"
    if update_evidence:
        baseline_png.write_bytes(png)
    else:
        assert baseline_png.exists(), f"missing native render baseline: {baseline_png}"
        baseline_width, baseline_height, baseline_pixels = read_simple_rgb_png(baseline_png)
        assert (baseline_width, baseline_height) == (width, height), f"native render baseline size mismatch: {name}"
        assert baseline_pixels == lines[3], f"native render baseline pixel mismatch: {name}"

canonical_after_trim = (directory / "author-css-500x520.ppm").read_bytes()
trimmed_restore = (directory / "author-css-500x520-after-trim.ppm").read_bytes()
assert trimmed_restore == canonical_after_trim, "trim changed the restored frame pixels"

top = json.loads((directory / "tall-top-320x480.json").read_text())
scrolled = json.loads((directory / "tall-scrolled-320x480.json").read_text())
assert top["content_height"] > top["logical_viewport"][1], top
assert top["scene_generation"] == scrolled["scene_generation"], (top, scrolled)
assert top["scroll_offset"][1] == 0, top
assert scrolled["scroll_offset"][1] == 120, scrolled
assert scrolled["uploaded_bytes"] == 16, scrolled
assert scrolled["renderer_scene_rebuilt"] is False, scrolled
assert scrolled["renderer_text_commands_processed"] == 0, scrolled
assert scrolled["renderer_glyph_rasterization_count"] == 0, scrolled
assert scrolled["renderer_viewport_feedback_rebuilt"] is False, scrolled

def ppm_pixels(name):
    lines = (directory / f"{name}.ppm").read_bytes().split(b"\n", 3)
    width, height = map(int, lines[1].split())
    return width, height, lines[3]

block_scroll_before_meta = json.loads((directory / "block-scroll-before.json").read_text())
block_scroll_after_meta = json.loads((directory / "block-scroll-after.json").read_text())
assert block_scroll_before_meta["logical_viewport"] == block_scroll_after_meta["logical_viewport"]
assert block_scroll_before_meta["scene_generation"] == block_scroll_after_meta["scene_generation"]

def sample_logical_pixel(name, x, y):
    metadata = json.loads((directory / f"{name}.json").read_text())
    width, height, pixels = ppm_pixels(name)
    physical_x = int(x * metadata["scale_factor"])
    physical_y = int(y * metadata["scale_factor"])
    assert 0 <= physical_x < width and 0 <= physical_y < height, (name, metadata)
    offset = (physical_y * width + physical_x) * 3
    return tuple(pixels[offset : offset + 3])

assert sample_logical_pixel("block-scroll-before", 5, 5) == (255, 0, 0), (
    "initial block-scroll content did not render at the top of its scrollport"
)
assert sample_logical_pixel("block-scroll-after", 5, 5) == (0, 255, 0), (
    "block-scroll offset did not move the next child into the scrollport"
)
assert sample_logical_pixel("block-scroll-before", 34, 5) == (17, 34, 51), (
    "block-scroll thumb did not use its computed CSS color"
)
assert sample_logical_pixel("block-scroll-before", 34, 30) == (68, 85, 102), (
    "block-scroll track did not use its computed CSS color"
)
assert sample_logical_pixel("block-scroll-after", 34, 5) == (68, 85, 102), (
    "block-scroll track moved with its scroll offset instead of staying pinned"
)
assert sample_logical_pixel("block-scroll-after", 34, 15) == (17, 34, 51), (
    "block-scroll thumb did not move with its scroll offset"
)
assert sample_logical_pixel("block-scroll-after", 34, 30) == (68, 85, 102), (
    "block-scroll track geometry changed while the thumb moved"
)
assert sample_logical_pixel("block-scroll-after", 5, 45) == (255, 255, 255), (
    "block-scroll content escaped its fixed scrollport clip"
)
assert sample_logical_pixel("block-scroll-after", 34, 45) == (255, 255, 255), (
    "block-scroll overlay escaped its fixed scrollport clip"
)
print("block-scroll pixels passed: content and thumb moved, track and clip stayed fixed")

author_width, author_height, author_pixels = ppm_pixels("author-css-500x520")

def author_pixel(x, y):
    offset = (y * author_width + x) * 3
    return tuple(author_pixels[offset : offset + 3])


rounded_child_red = {
    (x, y)
    for y in range(400, author_height)
    for x in range(200)
    if author_pixel(x, y) == (204, 0, 0)
}
assert rounded_child_red, "rounded overflow fixture did not render its child"
red_top = min(y for _, y in rounded_child_red)
red_bottom = max(y for _, y in rounded_child_red)
red_middle = (red_top + red_bottom) // 2
top_row_red = [x for x, y in rounded_child_red if y == red_top]
middle_row_red = [x for x, y in rounded_child_red if y == red_middle]
assert min(top_row_red) > min(middle_row_red), "rounded overflow clip kept a square top-left corner"
assert max(top_row_red) < max(middle_row_red), "rounded overflow clip kept a square top-right corner"

axis_clip_color = (240, 13, 209)
axis_clip_pixels = [
    (x, y)
    for y in range(author_height)
    for x in range(author_width)
    if author_pixel(x, y) == axis_clip_color
]
assert axis_clip_pixels, "single-axis overflow clip child did not render"
axis_left = min(x for x, _ in axis_clip_pixels)
axis_top = min(y for _, y in axis_clip_pixels)
axis_right = max(x for x, _ in axis_clip_pixels)
axis_bottom = max(y for _, y in axis_clip_pixels)
assert axis_right - axis_left + 1 == 128, "single-axis clip did not constrain the horizontal edge"
assert axis_bottom - axis_top + 1 == 144, "single-axis clip constrained the visible vertical edge"
assert author_pixel(axis_left, axis_top) == axis_clip_color, "single-axis clip rounded its square edge"
print("single-axis clip pixels passed: 128x144 bounds with a square upper-left corner")

top_width, top_height, top_pixels = ppm_pixels("tall-top-320x480")
scrolled_width, scrolled_height, scrolled_pixels = ppm_pixels("tall-scrolled-320x480")
assert (top_width, top_height) == (scrolled_width, scrolled_height) == (640, 960)
toolbar_row_bytes = top_width * 3 * 96
assert top_pixels[:toolbar_row_bytes] == scrolled_pixels[:toolbar_row_bytes], (
    "viewport overlay pixels moved with document scroll"
)
zoomed = json.loads((directory / "tall-scrolled-zoom-320x480.json").read_text())
zoomed_width, zoomed_height, zoomed_pixels = ppm_pixels("tall-scrolled-zoom-320x480")
assert (zoomed_width, zoomed_height) == (scrolled_width, scrolled_height), zoomed
assert zoomed["page_zoom"] == 1.25, zoomed
assert zoomed["logical_viewport"] == scrolled["logical_viewport"], zoomed
assert zoomed["scroll_offset"] == scrolled["scroll_offset"], (zoomed, scrolled)
assert zoomed["scene_generation"] == scrolled["scene_generation"], (zoomed, scrolled)
assert zoomed_pixels[:toolbar_row_bytes] == scrolled_pixels[:toolbar_row_bytes], (
    "viewport overlay pixels moved with page zoom"
)
assert zoomed_pixels[toolbar_row_bytes:] != scrolled_pixels[toolbar_row_bytes:], (
    "page zoom did not change document pixels"
)
lists = json.loads((directory / "lists-400x500.json").read_text())
assert lists["logical_viewport"] == [400, 500], lists
assert lists["physical_size"] == [800, 1000], lists
assert lists["scene_generation"] == 6, lists
links = json.loads((directory / "links-420x520.json").read_text())
assert links["logical_viewport"] == [420, 520], links
assert links["physical_size"] == [840, 1040], links
assert links["scene_generation"] == 7, links
images = json.loads((directory / "images-440x540.json").read_text())
assert (directory / "images-after-trim.ppm").read_bytes() == (directory / "images-440x540.ppm").read_bytes(), "image render after trim changed captured pixels"
assert images["logical_viewport"] == [440, 540], images
assert images["physical_size"] == [880, 1080], images
assert images["scene_generation"] == 8, images
assert images["pipeline_image_resource_count"] == 2, images
assert images["pipeline_image_decoded_bytes"] == 4096, images
assert images["scene_image_resource_count"] == 2, images
assert images["scene_image_decoded_bytes"] == 4096, images
assert images["renderer_image_texture_count"] == 2, images
assert images["renderer_image_texture_bytes"] == 4096, images
assert images["renderer_image_texture_upload_bytes"] == 4096, images
assert images["renderer_image_draw_call_count"] == 3, images
css = json.loads((directory / "author-css-500x520.json").read_text())
assert css["logical_viewport"] == [500, 520], css
assert css["physical_size"] == [1000, 1040], css
assert css["scene_generation"] == 9, css
assert css["scene_clip_context_count"] == 2, css
assert css["renderer_clip_context_count"] == 2, css
assert css["renderer_clip_context_upload_bytes"] == 192, css
assert css["renderer_image_texture_count"] == 0, css
assert css["renderer_image_texture_bytes"] == 0, css
opacity_groups = json.loads((directory / "opacity-groups-121x80.json").read_text())
assert opacity_groups["logical_viewport"] == [121, 80], opacity_groups
assert opacity_groups["physical_size"] == [242, 160], opacity_groups
assert opacity_groups["scene_generation"] >= 10, opacity_groups
assert opacity_groups["scene_link_hit_region_count"] > 0, opacity_groups
assert opacity_groups["pipeline_text_fragments"] > 0, opacity_groups
assert opacity_groups["renderer_text_commands_processed"] == 0, opacity_groups
assert opacity_groups["renderer_glyph_rasterization_count"] == 0, opacity_groups
assert opacity_groups["renderer_opacity_group_count"] == 3, opacity_groups
assert opacity_groups["renderer_opacity_target_depth"] == 2, opacity_groups
assert opacity_groups["renderer_opacity_target_required_bytes"] == 309760, opacity_groups
assert opacity_groups["renderer_opacity_target_retained_bytes"] == 309760, opacity_groups
assert opacity_groups["renderer_opacity_composite_draw_call_count"] == 2, opacity_groups
assert opacity_groups["renderer_opacity_composite_vertex_buffer_bytes"] > 0, opacity_groups
assert sample_logical_pixel("opacity-groups-121x80", 10, 10) == (255, 255, 255), (
    "zero-opacity background or child content changed the canvas pixels"
)
assert sample_logical_pixel("opacity-groups-121x80", 81, 20) == (255, 255, 255), (
    "zero-opacity outline changed the canvas pixels"
)
assert sample_logical_pixel("opacity-groups-121x80", 10, 45) == (0, 170, 0), (
    "visible sibling after zero-opacity group did not render"
)
assert sample_logical_pixel("opacity-groups-121x80", 40, 50) == (164, 124, 99), (
    "nested opacity groups did not composite the overlapping content as a group"
)
assert sample_logical_pixel("opacity-groups-121x80", 80, 50) == (255, 225, 188), (
    "nested child outline was not composited inside its opacity group"
)
assert sample_logical_pixel("opacity-groups-121x80", 18, 50) == (188, 124, 188), (
    "parent outline was not composited inside its opacity group"
)
small = json.loads((directory / "basic-320x480.json").read_text())
tall_small = json.loads((directory / "tall-top-320x480.json").read_text())
assert small["renderer_frame_target_bytes"] == tall_small["renderer_frame_target_bytes"], (small, tall_small)

frames = {name: json.loads((directory / f"{name}.json").read_text()) for name in names}
performance = {
    "platform": platform.platform(),
    "reload": {
        key: value
        for key, value in status.items()
        if key.startswith("reload_")
    },
    "steady_redraw": {
        key: value
        for key, value in status.items()
        if key.startswith("steady_redraw_")
    },
    "scroll": {
        key: value
        for key, value in status.items()
        if key.startswith("scroll_")
    },
    "frames": frames,
    "limits": [
        "single-run CPU timings include instrumentation overhead",
        "renderer_text_processing_ns covers shaped glyph lookup, rasterization, and quad emission; layout shaping reuse is reported separately",
        "GPU capacity is renderer accounting, not driver or process memory",
        "allocator counts and repeated native window open/close behavior are not measured",
    ],
}
(directory / "native-run.json").write_text(json.dumps(performance, indent=2, sort_keys=True) + "\n")

if update_evidence:
    for name, metadata in frames.items():
        (evidence_directory / f"{name}.json").write_text(
            json.dumps(metadata, indent=2, sort_keys=True) + "\n"
        )
    (evidence_directory / "run-status.json").write_text(
        json.dumps(status, indent=2, sort_keys=True) + "\n"
    )
    evidence = evidence_directory / "performance/native-run.json"
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(performance, indent=2, sort_keys=True) + "\n")
    print("native render smoke passed and checked-in evidence was explicitly updated")
else:
    print("native render smoke passed: ten visual baselines, zoomed overlay, and block-scroll probe matched; tracked evidence unchanged")
PY
