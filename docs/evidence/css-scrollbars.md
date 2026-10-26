# CSS scrollbar style evidence

## Contract

[CSS Scrollbars Styling Level 1](https://www.w3.org/TR/css-scrollbars-1/) defines `scrollbar-width: auto|thin|none` as non-inherited and `scrollbar-color: auto|<color> <color>` as inherited. The root element's values propagate to the viewport. [CSS Color 4](https://www.w3.org/TR/css-color-4/) keeps inherited `currentColor` as a keyword, while [CSS Cascade 5](https://www.w3.org/TR/css-cascade-5/) defines CSS-wide rollback keywords. The Scrollbars module specifies appearance properties; scrollability and layout effects belong to CSS Overflow.

## Acrolium implementation

`acro-style` parses the three width keywords and `auto` or two colors for `scrollbar-color`. The color pair accepts the existing supported CSS color syntax and preserves `currentColor` through inheritance, resolving it against the queried node's computed `color`. CSS-wide `initial`, `inherit`, `unset` and `revert` declarations are recognized for these properties; `revert` falls back to the initial value in the current author-only cascade. `revert-layer` remains unsupported because cascade layers and style-attribute rollback are not modeled. A malformed color pair is ignored atomically. Author declarations are retained in a sorted sparse sidecar, so documents without explicit scrollbar styles allocate no scrollbar sidecar and `ComputedStyle` gains no per-node fields; its prior 300-byte Apple arm64 measurement therefore remains applicable to that target. `StyleTree::scrollbar_style(document, node)` returns the node's non-inherited width and inherited color resolved for that node.

The accessor exposes computed values only. It does not create scroll containers, render scrollbar tracks or thumbs, reserve classic scrollbar space, or add pointer/keyboard interaction. Vendor scrollbar pseudo-elements and configurable browser/platform appearance profiles remain unsupported.

## Deterministic coverage

- CSS parsing checks case-insensitive width keywords, supported CSS-wide keywords, rejection of unsupported `revert-layer`, lengths and vendor properties, two-color pairs with functional color syntax, preserved `currentColor`, and atomic rejection of one/three-color forms.
- Computed-style checks verify inherited color and `currentColor` resolution on descendants, non-inherited width with explicit `inherit`, `initial`/`unset` resets, `revert` under the author-only cascade, invalid `revert-layer` declarations leaving an earlier valid value intact, cascade-order-independent values, the default value and zero sidecar capacity when no scrollbar property is present.
- Style memory accounting includes retained sparse override capacity.

`CARGO_NET_OFFLINE=true cargo test -p acro-style --locked` passed 222 tests. Strict Clippy passed with `CARGO_NET_OFFLINE=true cargo clippy -p acro-style --all-targets --locked -- -D warnings`; formatting passed with `cargo fmt -p acro-style -- --check`.

No renderer smoke, native screenshot, browser-profile comparison, benchmark or physical scrollbar input test was run. This commit establishes only the CSS computed-style contract.
