# CSS scrollbar style evidence

## Contract

[CSS Scrollbars Styling Level 1](https://www.w3.org/TR/css-scrollbars-1/) defines `scrollbar-width: auto|thin|none` as non-inherited and `scrollbar-color: auto|<color> <color>` as inherited. The root element's values propagate to the viewport. The module specifies scrollbar appearance properties; scrollability and layout effects belong to CSS Overflow.

## Acrolium implementation

`acro-style` parses the three width keywords and `auto` or two colors for `scrollbar-color`. The color pair accepts the existing supported CSS color syntax, including `currentColor`, which resolves after the element color cascade. A malformed color pair is ignored atomically. Author declarations are retained in a sorted sparse sidecar, so documents without explicit scrollbar styles allocate no scrollbar sidecar and `ComputedStyle` gains no per-node fields; its prior 300-byte Apple arm64 measurement therefore remains applicable to that target. `StyleTree::scrollbar_style(document, node)` returns the node's non-inherited width and nearest explicit inherited color.

The accessor exposes computed values only. It does not create scroll containers, render scrollbar tracks or thumbs, reserve classic scrollbar space, or add pointer/keyboard interaction. Vendor scrollbar pseudo-elements and configurable browser/platform appearance profiles remain unsupported.

## Deterministic coverage

- CSS parsing checks case-insensitive width keywords, rejection of lengths and vendor properties, two-color pairs with functional color syntax, `currentColor`, and atomic rejection of one/three-color forms.
- Computed-style checks verify inherited color, non-inherited width, explicit `auto` reset, cascade-order-independent `currentColor`, the default value and zero sidecar capacity when no scrollbar property is present.
- Style memory accounting includes retained sparse override capacity.

`CARGO_NET_OFFLINE=true cargo test -p acro-style --locked` passed 222 tests. Strict Clippy passed with `CARGO_NET_OFFLINE=true cargo clippy -p acro-style --all-targets --locked -- -D warnings`; formatting passed with `cargo fmt -p acro-style -- --check`.

No renderer smoke, native screenshot, browser-profile comparison, benchmark or physical scrollbar input test was run. This commit establishes only the CSS computed-style contract.
