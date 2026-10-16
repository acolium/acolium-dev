# Native HTML render evidence

Captured locally on macOS 14.7.1, arm64, Apple M1 Pro using WGPU's Metal backend. One native window produced all nine captures at a backing scale factor of 2; metadata reports CSS viewport sizes in logical pixels.

Reproduce the captures with `./scripts/native-render-smoke.sh`. The script saves PPM frames, JSON metadata and PNG previews under `target/native-captures/`. The checked-in PNGs are lossless previews generated from those PPM frames by Python's standard-library zlib/PNG writer. Each metadata sidecar records the original RGBA8 format and row stride.

## Captures

| Frame | Logical viewport | Physical capture | Scene generation | Uploaded bytes | GPU capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| `basic-800x600` | 800×600 | 1600×1200 | 2 | 46,676 | 11,893,856 B |
| `basic-320x480` | 320×480 | 640×960 | 3 | 46,676 | 6,671,456 B |
| `basic-1000x600` | 1000×600 | 2000×1200 | 4 | 46,676 | 13,813,856 B |
| `tall-top-320x480` | 320×480 | 640×960 | 5 | 310,420 | 6,912,296 B |
| `tall-scrolled-320x480` | 320×480 | 640×960 | 5 | 16 | 6,912,296 B |
| `lists-400x500` | 400×500 | 800×1000 | 6 | 30,772 | 7,411,048 B |
| `links-420x520` | 420×520 | 840×1040 | 7 | 27,804 | 7,700,912 B |
| `images-440x540` | 440×540 | 880×1080 | 8 | 33,066 | 8,009,624 B |
| `author-css-500x520` | 500×520 | 1000×1040 | 9 | 69,232 | 8,390,488 B |

The tall fixture has 852.3983 logical pixels of content. Its scrolled capture uses a 120-pixel offset, keeps scene generation 5 and uploads only the 16-byte shader transform. The smoke run performs an unchanged redraw and records zero uploaded bytes. Each captured frame uses one queue submission. `run-status.json` contains the smoke assertions.

Current GPU-capacity figures include the 96-byte presentation blit buffer. Older visual-diff paragraphs below retain the values recorded before that fixed buffer was added to accounting.

## Visual checks

The preserved `basic-800x600-pre-emphasis.png` is the earlier capture before `<strong>` selected a bold face. It exactly matched the then-current CPU frame (`1,920,000` pixels, zero changes, MAE `0`, SSIM `1`). Those historical results are in [basic-800x600-pre-emphasis-vs-cpu.json](basic-800x600-pre-emphasis-vs-cpu.json).

The current capture renders `flows` in bold. Compared with the preserved pre-emphasis image, `4,429` of `1,920,000` pixels changed (`0.2307%`), MAE is `0.2456`, SSIM is `0.996178` and edge F1 is `0.962717`. The diff regions lie on the text row containing `flows`; the large white page area is unchanged. Inputs have the same 1600×1200 dimensions and were neither resized nor padded. The report uses the visual-diff skill's general-render profile (`diff_threshold=8`, white alpha background); see [the full report](style-emphasis-diff/report.json), [overlay](style-emphasis-diff/visual_diff_overlay.png) and [style comparison notes](style-emphasis-diff/README.md).

The CPU reference still reflects the pre-emphasis behavior, so the current bold capture is expected to differ there. Its after-style comparison and artifacts are in [basic-800x600-vs-cpu-after-emphasis](basic-800x600-vs-cpu-after-emphasis/report.json).

The top and scrolled tall captures differ as expected: `179,906` of `614,400` pixels changed (`29.28%`), MAE `34.11` and SSIM `0.3832`. The report is [tall-top-vs-scrolled.json](tall-top-vs-scrolled.json), with full diff artifacts under [tall-scroll-diff](tall-scroll-diff/). This indicates visible movement and viewport clipping; scene generation stays unchanged and the scroll upload remains 16 bytes.

The list baseline was captured from the same recovered DOM before marker/indent layout was enabled. After support was added, `16,103` of `800,000` pixels changed (`2.012875%`, threshold 8), MAE was `2.2339`, SSIM was `0.959101`, and edge F1 was `0.497469`. The report classifies the frames as different; the changed regions are confined to the list-content area (`x=0..344`, `y=110..266` physical pixels), where markers and indentation are expected. Compare the [baseline](lists-400x500-before-markers.png) and [marked capture](lists-400x500.png). The [report](list-marker-diff/report.json), [overlay](list-marker-diff/list-markers_overlay.png), and [heatmap](list-marker-diff/list-markers_heatmap.png) preserve this comparison. Both captures use an 800×1000 image with strict size matching and a white alpha background. Metadata records one submission at scene generation 6; marker rendering increased the captured upload from 27,544 to 30,772 bytes and the renderer's accounted GPU capacity from 7,409,440 to 7,410,952 bytes.

The link fixture baseline uses black text without decoration. The styled frame changes `3,440` of `873,600` pixels above threshold 8 (`0.394%`), with MAE `0.2418`, SSIM `0.996652` and edge F1 `0.958928`; the comparator classifies it as similar. Changed regions stay on the linked text row (`x=0..363`, `y=127..155` physical pixels). The [unstyled baseline](links-420x520-before-styling.png), [styled capture](links-420x520.png), [report](link-style-diff/report.json), and [overlay](link-style-diff/link-style_overlay.png) preserve the comparison. The native hit-test is covered by deterministic layout/paint/scene tests; actual pointer-driven navigation is not implemented. Link styling added 432 uploaded bytes and 432 bytes to accounted renderer capacity for underline geometry.

The image-sizing baseline is captured before image fragments participated in inline flow: both images were absent and following text flowed as if they had no size. With sizing enabled, explicit `80×36` and fallback `300×150` logical-pixel neutral placeholders are visible. The strict-size comparison changes `200,195` of `950,400` pixels (`21.0643%`), with MAE `4.0194`, SSIM `0.970781`, and edge F1 `0.426862`; the comparator classifies it as different, as expected for two newly reserved image boxes and the resulting text flow. The largest changed component matches the default placeholder at physical pixels `[166,226,766,526]`. Inputs are both 880×1080, with no resizing or padding, `diff_threshold=8`, and white alpha compositing. See the [before capture](images-440x540-before-sizing.png), [sized capture](images-440x540.png), [metadata](images-440x540.json), [full report](image-sizing-diff/report.json) and [overlay](image-sizing-diff/image-sizing_overlay.png). The image frame upload increased from 32,634 to 33,066 bytes and accounted GPU capacity from 8,009,096 to 8,009,528 bytes (432 bytes for two rectangle quads). Images are still placeholders: no fetch, decode, intrinsic dimensions/ratio, or `alt` rendering is implemented.

The author-CSS baseline predates stylesheet extraction and displays all fixture text in default styling, including the paragraph later hidden by `display:none`. The final frame applies type, compound class/type, class and ID rules with source-order and specificity, inherited text color/size/weight/style, a colored block background, width, margins and padding. The strict-size comparison changes `110,997` of `1,040,000` pixels (`10.6728%`), with MAE `4.9276`, SSIM `0.910154` and edge F1 `0.430839`; the comparator classifies the expected color, visibility and box-layout changes as different. The largest changed region is the padded panel (`x=19..720`, `y=176..311` physical pixels). The baseline and final captures are both 1000×1040; comparison used no resizing or padding, `diff_threshold=8`, and white alpha compositing. See the [unstyled baseline](author-css-500x520-before-css.png), [styled capture](author-css-500x520.png), [metadata](author-css-500x520.json), [full report](author-css-diff/report.json) and [overlay](author-css-diff/author-css_overlay.png). The frame uploaded 69,232 bytes versus 67,446 before CSS; accounted GPU capacity was 8,390,392 versus 8,394,496 bytes. Each capture used one queue submission. These are renderer counters, not measurements of driver-retained memory. CSS remains a deliberately small embedded subset; its parser and property limits are listed in the render-pipeline architecture note.

## Runtime accounting

The native smoke writes parse, style, layout and paint CPU durations and output counts for each captured document. Renderer metadata records scene rebuild time, time spent processing text draw commands, glyph and raster counts, atlas extent/capacity, scene/text resource sizes, the active offscreen target and vertex buffer, GPU upload bytes, draw calls and queue submissions. Exact per-frame samples and run-status assertions are preserved in [performance/native-run.json](performance/native-run.json).

The unchanged redraw reports zero uploaded bytes, no scene rebuild, no text commands processed and no glyph rasterization. The tall-page scroll keeps the scene generation, performs no text/glyph processing and uploads only the 16-byte scroll transform. The smoke then replaces and renders the same CSS page 16 times through the live renderer. It requires command/text capacities, glyph-map capacity, atlas extent, vertex scratch/buffer sizes, target bytes and renderer-accounted GPU capacity to remain stable across those replacements. It also captures repeated viewport sizes and checks the accounted frame-target size follows the active physical dimensions.

In the recorded macOS 14.7.1 arm64 run, the 16 reload-and-render cycles took `233,555,042` CPU nanoseconds in total. The retained CSS scene had 36 commands in capacity 218 and 13 text resources using 213 source bytes; glyph-map capacity was 112 entries and CPU vertex scratch capacity was 442,368 bytes. Renderer-accounted GPU capacity was `8,390,488` bytes both before and after the reloads. Across the eight scene-building captures, parse took 25.7–60.7 μs, style 10.9–90.1 μs, layout 0.279–5.977 ms, paint 1.1–4.3 μs, scene rebuild 1.13–19.11 ms and codepoint processing 0.92–8.13 ms. These samples are included as observations, not thresholds or benchmark results.

These are local accounting checks, not benchmark claims. CPU durations are one instrumented run and include timer overhead. `renderer_text_processing_ns` measures the current per-codepoint lookup/kerning/raster/quad path, not Unicode shaping. Atlas extent bytes describe its used rectangle, not occupied texels. GPU capacity includes the fixed atlas, current offscreen target, transform uniform, document vertex buffer and presentation blit vertex buffer; it does not include WGPU/driver metadata, driver-retained surface memory or process RSS. Allocator counts, GPU execution time, live-window open/close cycles and idle CPU use remain unmeasured.

![Basic fixture at 800×600 logical pixels](basic-800x600.png)

![Tall fixture before scrolling, with bold and italic text](tall-top-320x480.png)

![Tall fixture after scrolling 120 logical pixels](tall-scrolled-320x480.png)

![List fixture with unordered, ordered and nested markers](lists-400x500.png)

![Link fixture with blue underlined links and a plain anchor](links-420x520.png)

![Image fixture with explicit-size and fallback-size placeholders](images-440x540.png)

![Author CSS fixture with cascade, inheritance, hidden text and a padded colored block](author-css-500x520.png)

## Verification boundary

This evidence covers the ASCII fixture, copyright/euro punctuation, four system sans-serif style faces (regular, bold, italic and bold italic), ordered/unordered/nested list markers, link color/underline, three viewport sizes, and one 120-pixel scroll at backing scale 2. Link hit testing is verified by deterministic engine/scene tests, not native pointer input. It does not establish real device-wheel input, display-to-display scale changes, repeated open/close memory behavior, idle CPU usage, complex shaping, font fallback, bidi, broad Unicode or non-macOS runtime behavior. GPU capacity is the renderer's explicit accounting for its fixed atlas, current offscreen target, transform uniform and vertex buffer; it is not an operating-system measurement of driver-retained allocations.
