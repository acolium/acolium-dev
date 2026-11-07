# CSS-wide `flex` shorthand values

## Contract

The non-inherited `flex` shorthand sets `flex-grow`, `flex-shrink` and `flex-basis` atomically. Exact case-insensitive `initial` and `unset` resolve those longhands to `0 1 auto`; exact case-insensitive `inherit` copies the parent’s computed grow factor, shrink factor and basis, with the tuple `0 1 auto` at the root. Omitting `flex` remains non-inherited. Existing `none`, `auto`, numeric-factor and basis forms, source order and `!important` behavior remain unchanged. Malformed combined CSS-wide values are ignored.

The shorthand contract is defined by [CSS Flexible Box Layout Module Level 1, `flex`](https://www.w3.org/TR/css-flexbox-1/#flex-property). CSS-wide shorthand expansion is defined by [CSS Cascading and Inheritance Level 3, shorthand properties](https://www.w3.org/TR/css-cascade-3/#shorthand-properties), and explicit defaulting is defined by [CSS Cascading and Inheritance Level 3, defaulting](https://www.w3.org/TR/css-cascade-3/#defaulting).

## Implementation and cost

The parser maps `unset` to the existing numeric/computed-style tuple and emits an explicit inherit marker for `inherit`; the existing `initial` mapping already produces `0 1 auto`. Inherited values use the factors and basis already carried in the style-pass-local inherited-value basis. This change adds no retained style fields, per-node storage or heap buffers. Parser/style latency and allocations were not measured.

## Deterministic coverage

- `parses_css_wide_flex_shorthand_values` checks case-insensitive exact keywords and maps `initial` and `unset` to `0 1 auto`.
- `rejects_invalid_flex_shorthands_atomically` checks malformed CSS-wide combinations and values remain ignored.
- `flex_shorthand_css_wide_values_cascade_atomically` checks root fallback, inherited tuples, resets, omitted-value defaults, source order, `!important` and longhand ordering.
- `inherited_and_reset_flex_shorthand_values_reach_flex_sizing` verifies the shorthand's inherited tuple affects grow and shrink geometry and `unset` restores initial factors.

## Verification

The focused command passed, selecting five style tests and two layout tests:

```text
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex_shorthand -- --nocapture
```

The first full-gate attempt hit a transient `Contended` result in the unrelated `demo::tests::snapshot_consumer_rejects_stale_revisions_and_generations_before_rendering` worker helper. That test passed on an exact rerun, and a complete second gate run passed. The helper's immediate queue assertion can observe the documented non-blocking contention outcome; it was not changed in this slice.

```text
RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh
CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh
```

The full local gate passed workspace check, unit/doc tests, examples and warnings-as-errors Clippy on the configured Rust 1.95.0 toolchain. Render smoke matched all seven traces. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
