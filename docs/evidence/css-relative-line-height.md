# CSS relative `line-height` evidence

## Supported behavior

The style parser accepts `normal`, non-negative unitless numbers, CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels, percentages and `em` values for `line-height`. Percentages and `em` resolve against the element's final computed font size, regardless of declaration order. Resolved values are stored as absolute `LineHeight::Length` values in the existing computed-style field. Descendants inherit that absolute length; unitless numbers remain multipliers and continue to use each descendant's font size.

Resolution uses finite `f64` arithmetic and stores results only when they are finite, non-negative and representable as `f32`. An unrepresentable relative candidate is omitted, allowing an earlier valid declaration or inherited value to remain in effect. Negative, non-finite and unsupported values are omitted by parsing.

This implements a bounded subset of the [CSS Inline Layout Level 3 `line-height` property](https://www.w3.org/TR/css-inline-3/#line-height-property). Relative length units, percentages inside `calc()`, other calc operators/grouping, CSS-wide keywords and broader inline-layout behavior remain unsupported.

## Deterministic coverage

`acro-style` tests cover parser acceptance/rejection, percentage and `em` resolution with `font-size` declared both before and after `line-height`, absolute-length inheritance across a changed descendant font size, unitless multiplier inheritance, declaration source order, stylesheet and inline `!important` precedence, and overflow fallback to an earlier or inherited value. `acro-layout` verifies that 150% line-height at 20px font size produces 30px between forced text lines.

The native renderer smoke passed with normal macOS GUI access: all nine tracked visual baselines, the zoomed overlay, and the block-scroll and single-axis clip probes matched, with tracked evidence unchanged. Those fixtures do not specifically target relative line-height. No parser/style latency benchmark, allocation/RSS measurement or external-browser comparison was completed. The existing computed-style record size and layout line-height representation are unchanged.
