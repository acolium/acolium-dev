# CSS-wide `align-self` evidence

The `align-self` property is non-inherited and has initial value `auto`. Exact case-insensitive CSS-wide `initial|unset` reuse the existing `AlignSelf::Auto` value. Explicit `inherit` copies the parent's finalized computed `align-self`, with `auto` root fallback; omitted declarations remain non-inherited. In flex items, the existing `auto` behavior continues to use the parent's computed `align-items` for placement.

CSS-wide values use the ordinary declaration order and `!important` cascade. Existing alignment keywords, layout eligibility and the `ComputedStyle` representation are unchanged. The inherited value is carried by the style-pass-local inherited-value basis, adding no retained per-node field or heap buffer.

CSS Box Alignment Level 3 defines the [initial and inheritance behavior for `align-self`](https://www.w3.org/TR/css-align-3/#align-self-property). Flexbox Level 1 describes [how cross-axis alignment uses `align-items` and `align-self`](https://www.w3.org/TR/css-flexbox-1/#align-items-property); CSS-wide defaulting follows [CSS Cascading and Inheritance Level 3](https://www.w3.org/TR/css-cascade-3/#defaulting).

Focused parser, cascade and direct-item geometry coverage is recorded in [the testing strategy](../testing/00-testing-strategy.md#css-align-self-css-wide-coverage). No parser/style benchmark, native CSS pixel capture or external-browser comparison was run for this slice.
