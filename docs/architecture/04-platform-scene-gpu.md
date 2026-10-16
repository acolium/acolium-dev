# Platform, scene and GPU boundary

Acrolium separates three concerns that are often accidentally coupled:

1. `acro-platform` owns logical window/event contracts, sizes and device scale.
2. `acro-scene` owns retained paint state and its lifetime/generation.
3. `acro-gpu` consumes only a retained scene + frame descriptor and reports upload/submission accounting.

The DOM, CSS/style and layout layers must never import OS or GPU APIs. Metal/DX12/Vulkan implementations live below these traits and may use unsafe code only inside narrowly audited FFI modules.

The initial `Scene::replace` deliberately reuses command-vector capacity but replaces all commands and the scene-scoped text-source table together. The immutable source strings are shared through reference-counted storage; command IDs are valid only with the table in the same scene generation. This gives the project a stable lifetime boundary immediately. Incremental scene diffing, damage tracking, command interning and GPU upload reuse can evolve behind the same ownership boundary after benchmarks exist.

`FrameStats` starts performance accounting at the renderer interface so later agents can measure whether supposedly incremental designs actually reduce transfers/submissions.

`SurfaceMetrics` keeps CSS-pixel viewport dimensions and backing scale separate from bounded integer drawable dimensions. It rounds fractional drawable extents up and caps a surface at 32,768 pixels per axis and 64 Mi pixels total. `FrameDescriptor` binds those metrics to the scene generation, canvas clear color, full-viewport scissor and a logical-pixel scroll offset. The WGPU Metal backend applies scrolling with a small vertex-shader uniform; scrolling does not rebuild layout or scene vertices. Captures use explicit RGBA8/BGRA8 format, row stride and owned pixel bytes.

The current macOS renderer uses a bounded 2048×2048 alpha glyph atlas, a one-million-vertex scene limit and one offscreen sRGB target. It draws solid rectangles and codepoint-level glyphs from regular, bold, italic and bold-italic system sans-serif faces. The layout subset emits `•` for unordered items, decimal `n.` labels beginning at one for ordered items, and a fixed 24-pixel content indent per list/item level. Anchors with `href` use blue underlined text; the retained scene carries logical-pixel word-run hit regions and can test a pointer location after applying the current scroll offset. Inline images reserve rectangles from integer dimensions or a 300×150 fallback and paint as neutral placeholders; network loading, decoding, intrinsic size/ratio and alternate text remain unsupported. Embedded CSS supports type/class/id compound selectors, specificity/source order, color/background, display, font size/weight/style, and logical-pixel margins, padding and block/image dimensions. Complex shaping, fallback fonts, bidi, color glyphs, ordered-list attributes, link activation and broader script coverage remain unimplemented. The native fixture smoke covers ASCII plus copyright/euro punctuation, bold and italic text, ordered, unordered and nested list markers, links, image-size placeholders, author CSS, Retina scale factor 2, two resizes, an unchanged redraw and a translated tall-page capture.
