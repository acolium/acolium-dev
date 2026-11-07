# CSS-wide `flex-flow` shorthand values

## Contract

The `flex-flow` shorthand sets `flex-direction` and `flex-wrap` together. Their initial values are `row` and `nowrap`, and neither longhand inherits by default. Exact case-insensitive `initial|unset` therefore set `row nowrap`; exact `inherit` copies both parent computed values and uses `row nowrap` when there is no element parent. Omitting the declaration remains non-inherited. Existing component grammar, source order and `!important` behavior are unchanged.

These values follow [CSS Flexible Box Layout Module Level 1, `flex-flow`](https://www.w3.org/TR/css-flexbox-1/#flex-flow-property) and [CSS Cascading and Inheritance Level 3, shorthand properties and defaulting](https://www.w3.org/TR/css-cascade-3/#shorthand-properties).

## Implementation and cost

The parser maps `initial|unset` to the existing `row` and `nowrap` computed values, and emits one inheritance marker for `inherit`. Cascade application updates both longhands atomically using the existing style-pass-local inherited-value basis. This adds no retained style-record field, per-node allocation or heap buffer. Parser/style latency was not measured.

## Deterministic coverage

- `parses_flex_flow_css_wide_values_as_exact_case_insensitive_keywords` checks exact keyword case and rejection of malformed combinations.
- `flex_flow_css_wide_values_follow_initial_unset_inherit_and_cascade` checks root fallback, inherited parent values, initial/unset, omitted defaults, source/declaration order, stylesheet and inline `!important`, and longhand ordering.
- `flex_flow_inherit_reaches_row_reverse_wrapping_layout` verifies inherited direction and wrapping affect row positions and line formation.

## Verification

Focused tests passed: 5 style tests and 1 layout test.

```text
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex_flow -- --nocapture
```

The first full-gate attempt found two old longhand test expectations that treated `flex-flow: inherit` as unsupported. Those expectations now assert the inherited parent direction and wrap; the cascade fixture places the root declaration on the actual `<html>` element. The 29 flex-related style tests passed. One subsequent full-gate run hit the unrelated `interactive_demo::external_get_forms_submit_through_implicit_enter_once` test; its exact isolated rerun passed. The next complete `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` run passed on Rust 1.95.0. This included 344 style tests, 245 layout tests, 291 interactive-demo tests and 2 native-render tests; one live HTTPS test remained ignored by its existing network requirement.

`CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh` passed with all traces matching fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No native pixel capture, browser-wide conformance run or parser/style performance measurement was performed.
