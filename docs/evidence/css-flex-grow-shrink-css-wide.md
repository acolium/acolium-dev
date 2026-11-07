# CSS-wide `flex-grow` and `flex-shrink` values

## Contract

The non-inherited `flex-grow` property has initial value `0`; non-inherited `flex-shrink` has initial value `1`. Exact case-insensitive `initial` and `unset` resolve to those respective initial factors. Exact case-insensitive `inherit` copies the parent computed factor and uses the initial factor when there is no element parent. Omitting either declaration remains non-inherited. Numeric factors, declaration priority/order and the `flex` shorthand retain their existing behavior.

The values are sourced from [CSS Flexible Box Layout Module Level 1, `flex-grow`](https://www.w3.org/TR/css-flexbox-1/#flex-grow-property), [`flex-shrink`](https://www.w3.org/TR/css-flexbox-1/#flex-shrink-property), and [CSS Cascading and Inheritance Level 3, defaulting](https://www.w3.org/TR/css-cascade-3/#defaulting).

## Implementation and cost

The parser emits the existing numeric computed-style representation for `initial`/`unset`, and explicit inherit markers for `inherit`. Parent computed factors are carried in the style pass's inherited-value basis. This adds two `f32` entries to that pass-local basis, without adding retained style-record fields or heap buffers. Parser/style latency and allocations were not measured.

## Deterministic coverage

- `parses_css_wide_flex_grow_and_shrink_values` checks case-insensitive keywords and rejection of keyword suffixes.
- `flex_grow_and_shrink_css_wide_values_cascade_without_default_inheritance` checks root fallback, inherited parent values, initial/unset resets, omitted declarations, source order, `!important`, and `flex` shorthand ordering.
- `inherited_and_reset_flex_factors_reach_flex_sizing` verifies the computed factors change row grow and shrink geometry.

## Verification

Focused commands passed before the documentation update:

```text
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex_grow_and_shrink -- --nocapture
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-layout inherited_and_reset_flex_factors -- --nocapture
```

The full local gate and render smoke are to be rerun for this commit and recorded in the handover.
