# CSS-wide `align-content` evidence

The `align-content` property remains non-inherited by default. CSS Box Alignment Level 3 defines its initial value as `normal`; in a flex container, `normal` behaves as `stretch`. Acrolium's computed-style initial value is already `AlignContent::Stretch`, so exact case-insensitive `initial` and `unset` reuse that value. Explicit `inherit` copies the parent's finalized computed alignment and falls back to `stretch` when there is no parent element. Omitted declarations remain non-inherited.

The CSS-wide values participate in the existing declaration ordering and `!important` cascade. The supported alignment-value grammar and the existing eligible definite-height wrapped-row layout path are unchanged. The inherited value is carried in the style-pass-local inherited-value basis; no retained per-node state or allocation was added.

The CSS Box Alignment Level 3 defaulting and flex behavior are specified in [the `align-content` property definition](https://www.w3.org/TR/css-align-3/#align-content-property); CSS-wide keyword handling follows [CSS Cascading and Inheritance Level 3](https://www.w3.org/TR/css-cascade-3/#defaulting).

Focused parser, cascade and wrapped-row geometry coverage is recorded in [the testing strategy](../testing/00-testing-strategy.md#css-align-content-css-wide-coverage). No parser/style benchmark, native CSS pixel capture or external-browser comparison was run for this slice.
