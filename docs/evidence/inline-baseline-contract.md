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

`InlineMetrics`, `LineBoxMetrics` and `line_box_metrics` now drive layout placement. Normal
line-height uses aggregate shaped-face extents; explicit line-height uses primary-face extents.
Natural ascent/descent remain separate from preferred line-height, with the difference distributed
as half-leading. The active line accumulates maxima and finalizes baseline positions in one pass
when it closes, avoiding repeated shifts when later inline items increase the ascent. Replaced
inline images align their outer border-box bottom edge to the line baseline by default.
Horizontal margins, padding and supported solid borders contribute to image placement; `vertical-align`
supports `baseline`, `top` and `bottom` for images. Top/bottom margins, other alignment values, and
top/bottom alignment on non-replaced inline wrappers remain unsupported. These rules build on the
baseline, line-height and atomic-inline metric model in
[CSS Inline Layout Level 3](https://drafts.csswg.org/css-inline-3/).

The later inline fragment and replaced-image alignment subset is detailed in
[inline formatting evidence](inline-formatting.md).

`TextFragment` carries an absolute baseline. Paint copies it into `DrawText`, and the macOS WGPU
renderer uses it for both shaped fallback runs and unshaped text. Missing-image alternate text keeps
its own content baseline inside the placeholder rather than inheriting the image's baseline.

Numerical layout tests cover 12px, 16px and 24px text; bold and italic runs; bidi runs; a combining
cluster; aggregate fallback metrics for `normal`; primary-face metrics for explicit line-height;
positive and negative half-leading; mixed-size text beside a 36px inline image; one shared baseline
for text/image/text; invalid shaping metrics falling back to finite geometry; and image
baseline/top/bottom placement with box edges. Paint tests verify baseline propagation and wrapped inline
background/border fragments in display commands. These tests establish numerical placement before
native pixels are considered.

## Native pixel comparison

The pre-change captures came from `a946a23` (latest `main` after PR #8); the after captures use the
shared-baseline implementation on this branch. The nine frames were compared at their original
dimensions with `visual-diff-skill` 0.2.0, strict size matching, default thresholds and no
resizing/padding. Full JSON reports and generated overlays/heatmaps are retained locally under
`/private/tmp/acolium-stage3-diffs/final-*`; the exact comparison can be reproduced from the
before/after revisions with the command below.

```sh
python3 /Users/cyfung/.codex/skills/visual-diff-skill/visual_diff.py before.png after.png \
  --output-dir /private/tmp/acolium-stage3-diffs --json-out report.json
```

| Frame | Decision | Changed pixels | SSIM | Edge F1 | Review |
| --- | --- | ---: | ---: | ---: | --- |
| `author-css-500x520` | similar | 1.583% | 0.993362 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-1000x600` | similar | 0.382% | 0.998644 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-320x480` | similar | 1.493% | 0.994624 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-800x600` | similar | 0.478% | 0.998305 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `images-440x540` | different | 4.688% | 0.920199 | 0.3261 | Text beside replaced images now shares the image bottom-edge baseline; fallback alt text remains at the image content top. |
| `links-420x520` | similar | 0.657% | 0.997639 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `lists-400x500` | similar | 1.014% | 0.996052 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `tall-scrolled-320x480` | different | 11.041% | 0.962219 | 1.0000 | Repeated mixed-style line baselines change glyph pixels; all edges match within 1 physical pixel. |
| `tall-top-320x480` | different | 10.808% | 0.962028 | 1.0000 | Repeated mixed-style line baselines change glyph pixels; all edges match within 1 physical pixel. |

All changed regions were inspected. The larger image-frame diff is expected: preceding and following
text now aligns to the replaced image's bottom edge, while the image's own alternate text remains
anchored within its content box. The image fixture's recorded content height changes from 327.4056
to 337.2133 logical pixels. No unmatched edges remained in either tall-page frame under the
one-pixel edge tolerance. These are intentional baseline/line-box changes, not a claim of complete
CSS inline formatting.

The explicit native evidence update mode refreshed the canonical captures after visual inspection.
An ordinary `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` then passed all nine pixel
baselines and renderer resource invariants, leaving tracked evidence unchanged.

Verification performed for this contract:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

The original command passed all 50 unit tests on its implementation commit. On the current branch,
`CARGO_NET_OFFLINE=true cargo test -p acro-layout -p acro-paint -p acro-gpu-wgpu` passed 55 unit
tests after integration (33 layout, 3 paint and 19 GPU tests). `CARGO_NET_OFFLINE=true
./scripts/native-render-smoke.sh` passed with the refreshed baselines and tracked evidence unchanged.
