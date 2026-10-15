# Initial render pipeline

The first CPU vertical slice is now represented in code:

`acro-html → acro-dom → acro-style → acro-layout → acro-paint → acro-engine`

This is deliberately backend-neutral. `TextMeasurer` is injected so platform text shaping can arrive without putting CoreText or another platform API into layout. Paint text commands retain compact DOM node/range references rather than cloning each word into the display list.

The `trace_html --dump` example exposes DOM nodes, computed styles, layout fragments, and paint commands. `scripts/render-smoke.sh` compares that deterministic trace with `tests/fixtures/basic.trace`.

Layout traversal is iterative rather than recursive. A malformed page with extreme nesting therefore grows an explicit heap work stack instead of risking the native thread stack.

## Known intentionally-small behavior
- HTML tokenization/tree construction is a growing subset, not yet WHATWG complete.
- Style contains only initial user-agent defaults; author CSS is not parsed yet.
- Layout supports basic block/inline text flow and `<br>`, not formatting contexts.
- Text measurement is abstract; shaping, bidi, fonts, glyph caches, selection and line breaking are future crates.
- Paint emits rectangles and text references; retained scene/GPU upload comes next.

These limitations extend existing contracts rather than requiring replacement architecture.
