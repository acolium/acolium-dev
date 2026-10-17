# Native HTML render evidence

The checked-in native evidence was captured locally on macOS 14.7.1, arm64, Apple M1 Pro using WGPU's Metal backend. One renderer produced nine canonical captures at backing scale factor 2; metadata reports CSS viewport sizes in logical pixels.

Reproduce the current baselines with `./scripts/native-render-smoke.sh`. The script writes PPM frames, JSON metadata and PNG previews under `target/native-captures/`, validates decoded pixels/counters, and compares the generated RGB pixels with the checked-in PNG baselines. PNG compression bytes are not themselves the visual contract. Ordinary smoke runs must leave tracked evidence unchanged; intentional visual baseline regeneration uses the explicit update mode and requires review of every changed frame.

## Captures

| Frame | Logical viewport | Physical capture | Scene generation | Recorded uploaded bytes | Recorded GPU capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| `basic-800x600` | 800×600 | 1600×1200 | 2 | 46,460 | 11,907,184 B |
| `basic-320x480` | 320×480 | 640×960 | 3 | 19,224 | 6,684,784 B |
| `basic-1000x600` | 1000×600 | 2000×1200 | 4 | 19,224 | 13,827,184 B |
| `tall-top-320x480` | 320×480 | 640×960 | 5 | 289,090 | 6,914,160 B |
| `tall-scrolled-320x480` | 320×480 | 640×960 | 5 | 16 | 6,914,160 B |
| `lists-400x500` | 400×500 | 800×1000 | 6 | 22,064 | 7,656,560 B |
| `links-420x520` | 420×520 | 840×1040 | 7 | 33,464 | 7,950,960 B |
| `images-440x540` | 440×540 | 880×1080 | 8 | 30,540 | 8,262,256 B |
| `author-css-500x520` | 500×520 | 1000×1040 | 9 | 60,056 | 8,419,952 B |

These numbers belong to the recorded run that generated the evidence. They are observations, not stable benchmark thresholds. Later source changes require a new run before claiming the same values still hold.

The native smoke shares renderer resources across its captures. The new CJK link fixture loads one
23,278,008-byte fallback face, within the existing 32 MiB limit; later-frame JSON metadata therefore
includes that retained face and cumulative shaping-cache activity even when the later screenshot
is pixel-identical to its earlier baseline.

The tall fixture has 872.615 logical pixels of content in the current Unicode-line-planning baseline; its 320-pixel line wrapping remains pixel-identical to the pre-integration capture. Its scrolled capture uses a 120-pixel logical offset, keeps the same scene generation and uploads only the 16-byte transform. The smoke also exercises an unchanged redraw with zero upload work.

## Text and bidi evidence

Layout retains HarfRust-shaped glyph IDs, byte clusters, advances, offsets, font-face identity and direction through `acro-text`. `unicode-bidi` visual runs split mixed-direction content inside non-whitespace tokens rather than assigning an entire whitespace-delimited word one direction. Deterministic tests cover Latin kerning/ligature opportunity, combining marks, supplementary code points, Arabic shaping, installed-font fallback, mixed LTR/RTL tokens, European numbers/punctuation/emoji adjacency, source-range preservation and wrapping that keeps the directional pieces of one current word together.

Shaped resources retain aggregate fallback-face ascent/descent and primary-face metrics. `acro-layout` consumes the shared-baseline/half-leading contract, paint carries the absolute baseline, and the macOS renderer uses it across shaped fallback runs and unshaped text. Inline images align by their bottom edge; margins and `vertical-align` remain unsupported. `acro-layout` now consumes the Unicode 15.0 cluster-safe logical line planner, then orders bidi runs within each selected line. A text node that starts midline plans its first range against the remaining width; when no legal break fits there, it begins on a fresh line and replans with full width. The current collapse subset is limited to the five ASCII CSS whitespace bytes. The new links fixture covers CJK, a combining mark and a long URL; deterministic layout tests also cover emoji ZWJ and mixed bidi.

Each loaded font face uses one raster-font backing that the shaping path reads through a shared view; the shaping layer no longer intentionally retains a second raw font-byte allocation for the same face. The shaping cache remains bounded to 4,096 runs / 4 MiB of counted source+glyph payload. Optional fallback faces are bounded to eight loaded faces / 32 MiB and `trim_memory()` releases their loaded bytes while preserving stable IDs for lazy restoration.

The shaped-text baseline update changed line wrapping and therefore several historical screenshots. `shaped-text-change.json` records the hash-bound comparison with the older committed images; exploratory overlays/heatmaps remain generated artifacts under `target/`. The preserved pre-emphasis files continue to document the earlier transition to bold `<strong>` rendering.

Current limitations include incomplete CSS Text whitespace behavior, no grapheme/caret model, no bidi mirroring, no color-glyph path, incomplete inline formatting and no guarantee that system-font raster output is identical across OS versions/machines. The Unicode-planner change and its one changed native capture are recorded in [Unicode line-break evidence](../unicode-line-break-boundaries.md). The shared-baseline pixel change is recorded in [inline baseline evidence](../inline-baseline-contract.md).

## Lists, links, images and CSS evidence

The list baseline documents the transition to explicit unordered/ordered/nested markers and indentation. The link baseline documents blue underlined anchors plus retained logical hit regions; actual pointer-driven navigation is still not implemented.

The image evidence has two historical layers:

1. an older baseline before image fragments participated in inline flow, used to document the original sizing change; and
2. the **current** implementation, which decodes bounded local/in-memory PNG/JPEG resources, exposes intrinsic dimensions/aspect ratio to layout, retains decoded resources through paint/scene, uploads current-scene textures to the renderer, and emits alternate text for missing/failed resources.

Do not describe current images as placeholders-only. A neutral 300×150 placeholder remains only for unresolved/failed resources (with non-empty `alt` text rendered when present). URL resolution, network fetch, response MIME handling, asynchronous decode scheduling, animation, responsive sources and page-resource lifecycle remain absent.

The author-CSS baseline documents the bounded embedded stylesheet/inline-style subset, inheritance, specificity/source order, display changes, box dimensions/padding/margins and canvas-background propagation. The margin-collapse evidence under `../layout-margin-collapse.md` documents the later intentional vertical shifts. The PR #5 review fixed mixed-sign sibling-margin collapse to be order-independent, but that review itself did not produce fresh native pixels; as with every later change, do not extend the checked-in capture evidence to an unexecuted head without a new successful native run.

## Runtime/resource accounting

Per-frame metadata records parse/style/layout/paint CPU durations and output counts. Renderer metadata records scene rebuild time; renderer-side shaped-glyph lookup/raster/quad time; glyph rasterization; glyph-atlas used/dirty/upload bytes and upload-region count; shaping-cache hits/misses; fallback-face retained bytes; scene/text resource sizes; vertex scratch/buffer use; capture-target capacity when present; image texture bytes; draw calls; queue submissions; and total renderer-accounted GPU capacity.

Newly rasterized atlas content is uploaded as bounded dirty row regions with a one-texel sampling gutter rather than retransferring the full used atlas rectangle. Warm identical rebuilds should report zero dirty/uploaded atlas bytes. These transfer metrics measure queue-write payload, not GPU execution time.

Normal non-capture frames render directly to the surface and release any full-size offscreen capture target. Capture frames allocate the offscreen target needed for deterministic readback/presentation. Renderer-accounted GPU capacity may therefore include a current capture target while a capture is active; it is not a permanent normal-frame tax.

`trim_memory()` releases CPU atlas backing/glyph entries, vertex scratch/oversized document vertex storage as implemented, shaping runs, loaded optional fallback faces and cached image textures. The fixed 2048×2048 R8 GPU glyph-atlas texture remains intentionally reserved, so a trimmed renderer is bounded but not GPU-zero. The native smoke checks idempotent trim and that subsequent rendering restores the same pixels/resources.

The recorded same-size reload loop showed stable bounded capacities and shaping-cache reuse. Those samples are not process RSS, allocator totals or driver memory. WGPU/Metal metadata, driver-retained surfaces, GPU execution time, allocator fragmentation, live-window open/close retention and idle CPU remain outside current accounting.

## Historical visual comparisons

Historical comparison reports remain useful evidence for intentional visual changes and should not be interpreted as current implementation descriptions:

- `shaped-text-change.json` — shaped-text baseline transition;
- `style-emphasis-diff/` and `basic-800x600-vs-cpu-after-emphasis/` — bold emphasis transition;
- `tall-top-vs-scrolled.json` and `tall-scroll-diff/` — transform-only scrolling;
- `list-marker-diff/` — list-marker/indent transition;
- `link-style-diff/` — link color/underline transition;
- `image-sizing-diff/` — initial image-box sizing transition before decoded-image support matured;
- `author-css-diff/` — initial author-CSS visual transition.

Generated exploratory diff products should normally stay under `target/`; check in only canonical baselines and compact evidence needed to explain an architectural/behavioral decision.

## Verification boundary

The checked-in native run establishes the listed nine macOS frames at scale factor 2, exact decoded RGB baselines, unchanged-redraw/transform-only-scroll behavior, bounded renderer accounting, current shaping/fallback behavior and the exercised PNG/JPEG paths at the commit that produced the evidence. Separate deterministic tests cover parser/layout/resource invariants that do not require a native surface.

It does **not** establish full HTML/CSS/text compatibility, network image loading, selection/editing, full inline formatting/vertical-align, color glyphs, pointer-driven navigation, real device-wheel direction, display-to-display scale changes, repeated window open/close memory behavior, process RSS, GPU time, idle CPU, accessibility/IME completeness or any Windows/Linux runtime behavior.

If the generated `.app` fails through LaunchServices (`NSOSStatusErrorDomain -10822`) but the direct example executable succeeds, record those as distinct outcomes. Never report the app-bundle launcher as successful merely because the direct binary rendered successfully.
