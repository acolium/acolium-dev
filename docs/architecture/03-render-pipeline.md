# Initial render pipeline

The first CPU vertical slice is now represented in code:

`acro-html → acro-dom → acro-style → acro-layout → acro-paint → acro-engine`

This is deliberately backend-neutral. `TextMeasurer` is injected so platform text shaping can arrive without putting CoreText or another platform API into layout. Paint text commands retain compact text-resource/range references rather than cloning each word into the display list.

The `trace_html --dump` example exposes DOM nodes, computed styles, layout fragments, and paint commands. `scripts/render-smoke.sh` compares that deterministic trace with `tests/fixtures/basic.trace`.

Layout traversal is iterative rather than recursive. A malformed page with extreme nesting therefore grows an explicit heap work stack instead of risking the native thread stack.

## Retained text, links and native drawing

Text paint references compact `TextResourceId` slots. Layout creates one owned source resource per DOM text node, and multiple word fragments reference that same resource with byte ranges. `DisplayList` and retained `Scene` share immutable source storage, so a GPU backend resolves the characters without a `Document` and the DOM can be dropped after scene creation. IDs are scoped to their resource table; a renderer that caches derived glyphs across scene replacement must include the scene generation in its cache key.

Anchors with an `href` carry one shared target string through their text fragments. Paint creates underlines and logical-pixel hit regions; the scene retains those regions and exposes reverse-order hit testing that accounts for the caller's scroll offset. These regions describe word runs joined across inter-word spaces. The scene and GPU remain independent of DOM/HTML ownership; pointer activation and URL navigation belong to a future platform/navigation layer.

Inline `<img>` elements reserve a replaced-element rectangle using valid non-negative integer `width` and `height` attributes as logical pixels. Missing or invalid dimensions independently fall back to 300×150 when no intrinsic image data is available. Paint draws a neutral placeholder rectangle for that geometry; image fetching/decoding, intrinsic dimensions and ratio, object fitting, and `alt` text rendering are not implemented.

Embedded `<style>` contents support one compound type/class/id selector per selector-list entry, selector specificity and source order. The computed-style subset covers color, background color, display, font size/weight/style, margin, padding, width and height. `px` and unitless numeric lengths use logical CSS pixels. Block widths/heights use a content box plus padding, margins do not collapse, and width/height can override image attributes. Relative/percentage/`auto` values and inline box-model properties are ignored. CSS selector parsing, declaration parsing, matching/cascade, computed values and block layout live in separate code paths. Descendant/combinator/pseudo selectors, external sheets, `!important`, font families, line-height and full CSS tokenization are not supported.

The native macOS backend currently rasterizes codepoints from one system sans-serif family. It does not implement full text shaping, font fallback, bidi, advanced line breaking, selection or incremental scene updates. CPU traces prove layout/paint command generation; native captures establish rendering only for the checked-in fixtures and current platform.

## Known intentionally-small behavior
- HTML tokenization/tree construction is a growing subset, not yet WHATWG complete.
- Style combines initial user-agent defaults, basic link color/decoration and the limited embedded author-CSS subset described above.
- Layout supports basic block/inline text flow, `<br>`, and inline image reservation, not formatting contexts.
- Text measurement is abstract; the current macOS implementation maps codepoints through one system sans-serif family and a bounded glyph atlas. Full shaping, fallback, bidi, selection and advanced line breaking remain future work.
- Paint emits rectangles, underlined text, neutral image placeholders and scene-resolvable link hit regions; the Metal renderer presents the current fixture content and retains bounded glyph resources.
- Paint begins each display list with a canvas clear command. This fills the viewport through the frame contract and does not stretch the body layout box; CSS canvas-background propagation is not implemented.

These limitations extend existing contracts rather than requiring replacement architecture.
