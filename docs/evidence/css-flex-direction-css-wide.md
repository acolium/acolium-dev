# CSS Flexbox `flex-direction` CSS-wide values evidence

## Supported behavior

The `flex-direction` subset accepts the existing `row`, `row-reverse`, `column` and `column-reverse` values. CSS Flexible Box Layout Level 1 defines initial `row`, marks the property non-inherited, and lists those four values ([`flex-direction`](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property)). CSS Cascading and Inheritance Level 3 makes `unset` equivalent to `initial` for this non-inherited property and defines explicit `inherit` as the parent's computed value, with initial fallback when no parent element exists ([CSS-wide defaulting](https://www.w3.org/TR/css3-cascade/#defaulting)).

Exact case-insensitive `initial|unset` therefore set `row`; exact `inherit` copies the parent element's computed direction and uses `row` on the root element. The property remains non-inherited by default. Mixed/unsupported values, `revert` and `revert-layer` remain ignored. The `flex-flow` shorthand continues to reject CSS-wide keywords atomically.

Only the current horizontal `row|row-reverse` layout behavior changes positions. `column|column-reverse` retain the existing block-flow fallback; the CSS-wide values do not add any flex layout modes.

## Deterministic coverage

The parser test `parses_flex_direction_css_wide_values_as_exact_case_insensitive_keywords` covers keyword case, existing values and rejection of malformed/unsupported combinations. The cascade test `flex_direction_css_wide_values_follow_initial_unset_inherit_and_cascade` covers root fallback, parent-computed inheritance, initial/unset, non-inherited defaults, source order, stylesheet and inline `!important`, invalid-declaration omission and the unchanged shorthand limit. The layout test `flex_direction_css_wide_values_reach_row_reverse_layout` confirms inherited `row-reverse` and reset `row` reach item positions.

## Performance and limits

The existing `ComputedStyle.flex_direction` value is reused. Together, the display and flex-direction CSS-wide extensions carry two existing style values through a style-pass-local inherited-value basis; they add no retained per-node field, cache or heap buffer. No parser/style latency or allocation measurement was run. Other CSS Flexbox conformance remains bounded as described in [Flexbox layout evidence](flex-layout.md).

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout flex_direction_css_wide -- --nocapture` passed: 2 parser/cascade tests and 1 layout test.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace checks, unit/doc/example tests and strict Clippy; the live HTTPS test was ignored by design.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven tracked traces matched their fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No native pixel capture, external-browser comparison or style-latency/allocation measurement was run for this slice.
