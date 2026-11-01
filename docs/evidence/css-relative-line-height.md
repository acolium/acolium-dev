# CSS relative `line-height` evidence

## Supported behavior

The style parser accepts exact case-insensitive CSS-wide `initial`, `inherit` and `unset` values as well as `normal`, non-negative unitless numbers, CSS absolute lengths, percentages, `em` and `rem` values for `line-height`. Its bounded `calc()` subset combines one to 20 absolute-length, percentage, `em` or `rem` terms with `+` or `-` and CSS whitespace around each operator. It rejects unitless terms, unsupported units/operators, nested/grouped expressions and expressions beyond 20 terms. `initial` uses `LineHeight::Normal`; `inherit` and `unset` copy the parent computed line-height, falling back to `normal` at the root. CSS-wide keywords must be complete values; combinations and `revert|revert-layer` remain unsupported. Percentages and `em` resolve against the element's final computed font size, while `rem` resolves against the computed font size of the document element, including when `line-height` is declared there. Relative values resolve regardless of declaration order and are stored as absolute `LineHeight::Length` values in the existing computed-style field. Descendants inherit that absolute length; unitless numbers remain multipliers and continue to use each descendant's font size.

Resolution uses finite `f64` arithmetic and stores results only when they are finite, non-negative and representable as `f32`. An unrepresentable relative candidate is omitted, allowing an earlier valid declaration or inherited value to remain in effect. Negative, non-finite and unsupported values are omitted by parsing.

This implements a bounded subset of the [CSS Inline Layout Level 3 `line-height` property](https://www.w3.org/TR/css-inline-3/#line-height-property) and [CSS Values and Units Level 3 `calc()`](https://www.w3.org/TR/css-values-3/#calc-notation). Other relative length units, multiplication/division, nested or grouped calculations, and broader inline-layout behavior remain unsupported.

## Deterministic coverage

`acro-style` tests cover exact CSS-wide parsing and rejection, root fallback, inheritance of normal, absolute lengths and unitless multipliers, percentage/`em`/`rem` resolution with `font-size` declared before and after `line-height`, root-relative values on the document element and descendants, mixed-unit relative `calc()` terms, the one-to-20-term grammar, malformed-operator rejection, source order, stylesheet `!important`, and negative or overflowing computed-value fallback. `acro-layout` verifies CSS-wide inheritance reaches line spacing, 150% line-height at 20px font size produces 30px between forced text lines, `1.5rem` at a 20px root produces the same spacing, and a mixed `calc(1rem + 5px)` produces 25px spacing.

Before the CSS-wide extension, the native renderer smoke passed with normal macOS GUI access: all nine tracked visual baselines, the zoomed overlay, and the block-scroll and single-axis clip probes matched, with tracked evidence unchanged. Those native fixtures do not target relative line-height; the `font-relative-line-height` and `font-relative-line-height-calc` fixtures are deterministic CPU traces, not native pixel evidence. No parser/style latency benchmark, allocation/RSS measurement or external-browser comparison was completed. The existing computed-style record size and layout line-height representation are unchanged.

## Verification

- `CARGO_NET_OFFLINE=true RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout line_height -- --nocapture` passed after the relative `calc()` change: 9 style/parser and 7 layout tests, including mixed-unit calculation coverage.
- `CARGO_NET_OFFLINE=true RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout relative_line_height_calculation -- --nocapture` passed: 2 style/parser and 1 layout tests for mixed relative `calc()` terms and spacing.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed after both changes, including workspace checks, tests, examples and strict Clippy; the live HTTPS test is ignored by design.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed after both line-height changes, including the standalone and mixed-`calc()` fixtures; all tracked render traces matched their fixtures.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The documented line-height subset has not received a native pixel capture, physical keyboard/IME acceptance, external-browser comparison or parser/style performance and allocation measurement.
