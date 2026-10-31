# CSS relative `line-height` evidence

## Supported behavior

The style parser accepts exact case-insensitive CSS-wide `initial`, `inherit` and `unset` values as well as `normal`, non-negative unitless numbers, CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels, percentages and `em` values for `line-height`. `initial` uses `LineHeight::Normal`; `inherit` and `unset` copy the parent computed line-height, falling back to `normal` at the root. CSS-wide keywords must be complete values; combinations and `revert|revert-layer` remain unsupported. Percentages and `em` resolve against the element's final computed font size, regardless of declaration order. Resolved values are stored as absolute `LineHeight::Length` values in the existing computed-style field. Descendants inherit that absolute length; unitless numbers remain multipliers and continue to use each descendant's font size.

Resolution uses finite `f64` arithmetic and stores results only when they are finite, non-negative and representable as `f32`. An unrepresentable relative candidate is omitted, allowing an earlier valid declaration or inherited value to remain in effect. Negative, non-finite and unsupported values are omitted by parsing.

This implements a bounded subset of the [CSS Inline Layout Level 3 `line-height` property](https://www.w3.org/TR/css-inline-3/#line-height-property). Relative length units, percentages inside `calc()`, other calc operators/grouping and broader inline-layout behavior remain unsupported.

## Deterministic coverage

`acro-style` tests cover exact CSS-wide parsing and rejection, root fallback, inheritance of normal, absolute lengths and unitless multipliers, percentage and `em` resolution with `font-size` declared both before and after `line-height`, absolute-length inheritance across a changed descendant font size, declaration source order, stylesheet and inline `!important` precedence, and overflow fallback to an earlier or inherited value. `acro-layout` verifies inherited and reset CSS-wide values reach line spacing, and that 150% line-height at 20px font size produces 30px between forced text lines.

Before the CSS-wide extension, the native renderer smoke passed with normal macOS GUI access: all nine tracked visual baselines, the zoomed overlay, and the block-scroll and single-axis clip probes matched, with tracked evidence unchanged. Those fixtures do not specifically target relative line-height. No parser/style latency benchmark, allocation/RSS measurement or external-browser comparison was completed. The existing computed-style record size and layout line-height representation are unchanged.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout line_height -- --nocapture` passed: 5 style/parser and 5 layout tests, including CSS-wide values, inheritance, cascade order and line spacing.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed, including workspace checks, tests, examples and strict Clippy; the live HTTPS test is ignored by design.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven tracked render traces matched their fixtures.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The current CSS-wide slice has not received a native pixel capture, physical keyboard/IME acceptance, external-browser comparison or parser/style performance and allocation measurement.
