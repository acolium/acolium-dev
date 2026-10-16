# Initial render pipeline

The permanent CPU pipeline is represented in code as:

`acro-html → acro-dom → acro-style → acro-layout → acro-paint → acro-engine`

It remains backend-neutral. `TextMeasurer` is injected so native/system shaping can evolve without putting platform APIs into layout. Paint text commands retain compact text-resource/range references rather than cloning each word into the display list.

The `trace_html --dump` example exposes DOM nodes, computed styles, layout fragments, and paint commands. `scripts/render-smoke.sh` compares that deterministic trace with `tests/fixtures/basic.trace`.

Layout traversal is iterative rather than recursive. A malformed page with extreme nesting therefore grows an explicit heap work stack instead of risking the native thread stack.

## Retained text, links and native drawing

Text paint references compact `TextResourceId` slots. Layout creates one owned source resource per DOM text node, and multiple fragments reference that same resource with byte ranges. When the injected `TextMeasurer` can shape text, layout also retains a `ShapedTextId` for each fragment. The backend-neutral shaped resource carries glyph IDs, advances, offsets, source clusters, font-face IDs and run direction. `DisplayList` and retained `Scene` share immutable source and shaped-text storage, so a GPU backend can render after the `Document` is dropped.

Resource IDs are scoped to their owning resource collections. Cross-scene caches must key derived resources with identity that is stable for exactly the lifetime being reused: decoded image IDs include immutable collection identity, while glyph cache keys use the selected font-face identity, glyph ID and pixel size. Scene generation may invalidate scene geometry, but it is not required in every derived-resource key when a stronger stable resource identity permits correct reuse across scene replacement.

Anchors with an `href` carry one shared target string through their text fragments. Paint creates underlines and logical-pixel hit regions; the scene retains those regions and exposes reverse-order hit testing that accounts for the caller's scroll offset. These regions describe text fragments joined across inter-word spaces. The scene and GPU remain independent of DOM/HTML ownership; pointer activation and URL navigation belong to a future platform/navigation layer.

Inline `<img>` elements reserve a replaced-element rectangle using valid non-negative integer `width` and `height` attributes as logical pixels. When a decoded image resource resolves the element's `src`, intrinsic dimensions and ratio participate in sizing; explicit dimensions override them while preserving the ratio when only one is set. Unresolved or failed resources use the 300×150 fallback dimensions and render non-empty `alt` text. Paint emits decoded image texture commands when a resource exists and a neutral placeholder otherwise. URL fetching and asynchronous decode scheduling are not implemented.

Embedded `<style>` contents support one compound type/class/id selector per selector-list entry, selector specificity and source order. Inline `style` attributes use the same supported declaration subset and override normal stylesheet declarations. The computed-style subset covers color, background color, display, font size/weight/style, line-height (`normal`, unitless numbers and `px`), margin, padding, width and height. Unitless line-height values inherit as multipliers; pixel values inherit as lengths. Other lengths accept the `px` unit case-insensitively, and unitless values are accepted only when numerically zero. Block widths/heights use a content box plus padding. Adjacent in-flow block siblings collapse vertical margins using the greatest positive and most negative margins regardless of which sibling contributes either sign; parent/child and other margin-collapse cases remain unsupported. Width/height can override image attributes. Relative/percentage/`auto` values and box-model effects on inline elements are ignored. The word-based line layout centers glyph bounds in each used line-height, but does not yet model full inline boxes or baseline alignment across fonts. CSS selector parsing, declaration parsing, matching/cascade, computed values and block layout live in separate code paths. Descendant/combinator/pseudo selectors, external sheets, `!important`, font families and full CSS tokenization are not supported.

The macOS text measurer shapes directional fragments with HarfRust, while layout uses `unicode-bidi` visual runs to split mixed-direction text inside non-whitespace tokens and preserve source byte ranges. A token's directional fragments stay together during the current whitespace-only wrapping step. Each font face uses one raster font backing that HarfRust reads through a shared byte view rather than retaining an independent copy. Font fallback is selected lazily from the installed font database; the loaded fallback set is bounded to eight faces and 32 MiB of retained font bytes. Memory trimming releases loaded fallback face bytes and shaping-cache entries while preserving fallback IDs so retained scenes can lazily reload the same faces. The shaping cache is bounded to 4,096 runs and 4 MiB of counted source/glyph payload. The GPU crate consumes only `acro-text` shaped resources and rasterizes monochrome glyph outlines into the bounded atlas. Line breaking still occurs only at whitespace; Unicode line-break opportunities, grapheme-aware layout, bidi mirroring, color glyphs, mixed-font baseline alignment and full inline formatting remain unsupported. CPU traces prove layout/paint command generation; native captures establish rendering only for the checked-in fixtures and current macOS platform.

## Known intentionally-small behavior

- HTML tokenization/tree construction is a growing subset, not yet WHATWG complete.
- Style combines initial user-agent defaults, basic link color/decoration and the limited embedded author-CSS subset described above.
- Layout supports basic block/inline text flow, `<br>`, replaced image boxes and adjacent sibling margin collapse, not full formatting contexts.
- Text measurement and shaping are injected through `TextMeasurer`; the current macOS implementation retains glyph IDs and positioned clusters through the scene boundary. Selection, Unicode line breaking, color glyphs and full inline formatting remain future work.
- Paint emits rectangles, underlined text, decoded image texture commands or neutral placeholders, and scene-resolvable link hit regions; the Metal renderer presents current fixture content and retains bounded glyph/image resources.
- Paint begins each display list with a canvas clear command. For HTML documents, the opaque root background is used when present; otherwise the first body background is propagated to the viewport and its layout box is not painted again. A hidden root or body contributes no canvas background, leaving the platform's opaque white surface fallback visible. Background images and alpha colors are not part of the current CSS subset.

These limitations extend existing contracts rather than requiring replacement architecture.
