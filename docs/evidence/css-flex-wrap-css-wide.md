# CSS Flexbox `flex-wrap` CSS-wide values evidence

## Supported behavior

The existing `flex-wrap` subset accepts `nowrap`, `wrap` and `wrap-reverse`. CSS Flexible Box Layout Level 1 defines initial `nowrap`, marks the property non-inherited and lists those three values ([`flex-wrap`](https://www.w3.org/TR/css-flexbox-1/#flex-wrap-property)). CSS Cascading and Inheritance Level 3 makes `unset` equivalent to `initial` for this non-inherited property and defines explicit `inherit` as the parent's computed value, with initial fallback when no parent element exists ([CSS-wide defaulting](https://www.w3.org/TR/css3-cascade/#defaulting)).

Exact case-insensitive `initial|unset` therefore set `nowrap`; exact `inherit` copies the parent element's computed wrap mode and uses `nowrap` on the root element. The property remains non-inherited by default. Mixed/unsupported values, `revert` and `revert-layer` remain ignored. The `flex-flow` shorthand continues to reject CSS-wide keywords atomically.

The existing bounded horizontal row layout behavior is unchanged. In its eligible fixed-size rows, inherited `wrap` forms additional lines and reset `nowrap` keeps items on one line, with existing shrink and overflow behavior. No other flex layout modes are added.

## Deterministic coverage

The parser test `parses_flex_wrap_css_wide_values_as_exact_case_insensitive_keywords` covers keyword case, existing values and rejection of malformed/unsupported combinations. The cascade test `flex_wrap_css_wide_values_follow_initial_unset_inherit_and_cascade` covers root fallback, parent-computed inheritance, initial/unset, non-inherited defaults, source order, stylesheet and inline `!important`, invalid-declaration omission and the unchanged shorthand limit. The layout test `flex_wrap_css_wide_values_reach_wrapped_and_nowrap_layout` confirms inherited wrapping and reset nowrap reach item positions.

## Performance and limits

The existing `ComputedStyle.flex_wrap` value is reused. Together, the display, flex-direction and flex-wrap CSS-wide extensions carry three existing style values through a style-pass-local inherited-value basis; they add no retained per-node field, cache or heap buffer. No parser/style latency or allocation measurement was run. Other CSS Flexbox conformance remains bounded as described in [Flexbox layout evidence](flex-layout.md).

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout flex_wrap_css_wide -- --nocapture` passed: 2 parser/cascade tests and 1 layout test.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed on the second run, including workspace checks, unit/doc/example tests and strict Clippy; one live HTTPS test was ignored by design. The first run had one asynchronous interactive-demo worker test fail to publish its snapshot; that test passed in isolation, and all 291 interactive-demo tests passed on the repeat full run.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven tracked traces matched their fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No native pixel capture, external-browser comparison or style-latency/allocation measurement was run for this slice.
