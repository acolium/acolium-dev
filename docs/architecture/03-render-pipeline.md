# Initial render pipeline

The first CPU vertical slice is now represented in code:

`acro-html → acro-dom → acro-style → acro-layout → acro-paint → acro-engine`

This is deliberately backend-neutral. `TextMeasurer` is injected so platform text shaping can arrive without putting CoreText or another platform API into layout. Paint text commands retain compact DOM node/range references rather than cloning each word into the display list.

The `trace_html --dump` example exposes DOM nodes, computed styles, layout fragments, and paint commands. `scripts/render-smoke.sh` compares that deterministic trace with `tests/fixtures/basic.trace`.

Layout traversal is iterative rather than recursive. A malformed page with extreme nesting therefore grows an explicit heap work stack instead of risking the native thread stack.

## Text rendering boundary that must be completed before native drawing

The current `DrawText` command is intentionally sufficient for CPU-pipeline inspection, but it is **not yet a self-contained GPU/native rendering resource**: it stores a DOM `NodeId` plus byte range while `GpuRenderer` receives only a retained `Scene`. A GPU backend therefore has no legitimate way to recover the source characters from the scene alone.

Do not solve this by passing the DOM into `acro-gpu`; GPU/platform code must remain independent of HTML/DOM ownership. The next rendering increment should introduce a text shaping/resource boundary above the GPU layer so the retained scene owns or references renderable text/glyph data with explicit lifetime and cache policy. Prefer sharing each source/shaped run rather than cloning word strings into every draw command. The design must support deterministic capture, bounded glyph/cache memory, font fallback, future bidi/line breaking, and later incremental scene updates.

Until that boundary exists, CPU paint traces prove layout/paint command generation only; they do not prove that text can be presented by a native renderer.

## Known intentionally-small behavior
- HTML tokenization/tree construction is a growing subset, not yet WHATWG complete.
- Style contains only initial user-agent defaults; author CSS is not parsed yet.
- Layout supports basic block/inline text flow and `<br>`, not formatting contexts.
- Text measurement is abstract; shaping, bidi, fonts, glyph caches, selection and line breaking are future crates.
- Paint emits rectangles and diagnostic text references; the native text-resource/shaping boundary and retained GPU upload still need implementation.

These limitations extend existing contracts rather than requiring replacement architecture.
