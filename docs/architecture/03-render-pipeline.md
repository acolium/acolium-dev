# Initial render pipeline

The first CPU vertical slice is now represented in code:

`acro-html → acro-dom → acro-style → acro-layout → acro-paint → acro-engine`

This is deliberately backend-neutral. `TextMeasurer` is injected so platform text shaping can arrive without putting CoreText or another platform API into layout. Paint text commands retain compact text-resource/range references rather than cloning each word into the display list.

The `trace_html --dump` example exposes DOM nodes, computed styles, layout fragments, and paint commands. `scripts/render-smoke.sh` compares that deterministic trace with `tests/fixtures/basic.trace`.

Layout traversal is iterative rather than recursive. A malformed page with extreme nesting therefore grows an explicit heap work stack instead of risking the native thread stack.

## Text rendering boundary that must be completed before native drawing

Text paint now references compact `TextResourceId` slots. Layout creates one owned source resource per DOM text node, and multiple word fragments reference that same resource with byte ranges. `DisplayList` and retained `Scene` share immutable source storage, so a GPU backend can resolve the characters without a `Document` and the DOM can be dropped after scene creation. IDs are scoped to their resource table; a renderer that caches derived glyphs across scene replacement must include the scene generation in its cache key.

This establishes source-resource ownership, but not text shaping or glyph resources: native drawing is still blocked until a backend-neutral shaped-run contract and platform font implementation exist. Keep `acro-gpu` independent of DOM/HTML/CSS ownership. Extend the retained resource boundary with explicit shaping/cache lifetime, bounded glyph memory, font fallback, future bidi/line breaking, and later incremental scene updates. Do not clone source strings per word fragment.

Until shaping and native presentation exist, CPU paint traces prove layout/paint command generation only; they do not prove that text can be presented by a native renderer.

## Known intentionally-small behavior
- HTML tokenization/tree construction is a growing subset, not yet WHATWG complete.
- Style contains only initial user-agent defaults; author CSS is not parsed yet.
- Layout supports basic block/inline text flow and `<br>`, not formatting contexts.
- Text measurement is abstract; shaping, bidi, fonts, glyph caches, selection and line breaking are future crates.
- Paint emits rectangles and scene-resolvable source text references; native shaping, glyph resources, Metal drawing and retained GPU upload still need implementation.
- Paint begins each display list with a canvas clear command. This fills the viewport through the frame contract and does not stretch the body layout box; CSS canvas-background propagation is not implemented.

These limitations extend existing contracts rather than requiring replacement architecture.
