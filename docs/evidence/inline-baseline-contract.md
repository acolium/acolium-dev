# Inline baseline metrics contract

`ShapedText` retains backend-neutral CSS-pixel ascent/descent for the greatest extents across its
shaped faces and separately retains the selected primary face's ascent/descent. The native shaper
measures both. This distinction supports the CSS Inline Layout metric rule: `normal` line-height
can include all glyph faces, while a specified line-height uses the first available face's metrics.
The existing natural line-height calculation is unchanged.

The retained record is 48 bytes on the current 64-bit target: a 24-byte `Vec` header and six
`f32` values. Retaining the two primary-face metrics adds 8 bytes per record (32 KiB across 4,096
cache records); together with the earlier ascent/descent addition, the total is 16 bytes per
record (64 KiB across 4,096 records) over the original 32-byte record. The shaping-cache
`retained_bytes` statistic continues to count source and glyph payload only, so it excludes this
metadata and other record/vector allocation overhead. Scenes can also retain shaped records after
cache eviction; the cache limit is not a page-wide text-memory limit.

Layout tests retain metrics for same-line fragments with different font sizes, weight and style.
The fallback shaping test mixes a primary-font glyph with an installed fallback glyph and checks
that the aggregate metrics remain finite and positive. Source byte clusters remain available in
the same shaped records.

The follow-up adds `InlineMetrics`, `LineBoxMetrics` and `line_box_metrics` in `acro-layout` as a
backend-neutral contract. `InlineMetrics::normal_text` uses aggregate shaped-face metrics, while
`InlineMetrics::specified_text` uses primary-face metrics. Both keep natural ascent/descent separate
from preferred `line-height`, distribute the difference as half-leading, and return one shared
alphabetic baseline extent.
`InlineMetrics::replaced_inline` represents a current-subset image whose baseline is its bottom
margin edge; inline image margins are not currently modeled. These rules follow the baseline,
line-height and atomic-inline metric model in [CSS Inline Layout Level 3](https://drafts.csswg.org/css-inline-3/).

Numeric tests cover 12px, 16px and 24px font metrics, explicit 18px/32px line heights, an
aggregated fallback-font metric, and a 32px image beside 16px text. They prove each computed
fragment top resolves to the same baseline. This helper is not yet consumed by the layout flow:
layout still vertically centers glyph bounds, and the macOS renderer still computes a baseline
per font run. No rendered geometry changed in this follow-up.

The native smoke was attempted at the fresh-main baseline before edits and again on this branch.
Both attempts stopped before producing captures because LaunchServices returned
`NSOSStatusErrorDomain -10822`; no baseline was updated. Since the follow-up changes only add
unconsumed metric data/helpers and leave the render trace unchanged, no native pixel comparison is
claimed. GPU consumption of the shared baseline remains gated on a working native capture path.

Verification performed for this contract:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

The original command passed all 50 unit tests on its implementation commit. On the current branch,
`CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu` passed 63 unit
tests, including the primary/fallback metric checks. The baseline `render-smoke.sh` still matches
its fixture.
`native-render-smoke.sh` did not produce a fresh capture because LaunchServices returned
`NSOSStatusErrorDomain -10822` on both the fresh-main and current-branch attempts.
