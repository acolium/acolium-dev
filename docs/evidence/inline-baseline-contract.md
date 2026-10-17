# Inline baseline metrics contract

`ShapedText` retains backend-neutral CSS-pixel ascent/descent for the greatest extents across its
shaped faces and separately retains the selected primary face's ascent/descent. The native shaper
measures both. This distinction supports the CSS Inline Layout metric rule: `normal` line-height
can include all glyph faces, while a specified line-height uses the first available face's metrics.
The existing natural line-height calculation is unchanged.

The retained record is 48 bytes on the measured 64-bit target at the baseline implementation: a
24-byte `Vec` header and six `f32` values. Retaining the two primary-face metrics adds 8 bytes per
record (32 KiB across 4,096 cache records); together with the earlier ascent/descent addition, the
total is 16 bytes per record (64 KiB across 4,096 records) over the original 32-byte record. The
shaping-cache `retained_bytes` statistic continues to count source and glyph payload only, so it
excludes this metadata and other record/vector allocation overhead. Scenes can also retain shaped
records after cache eviction; the cache limit is not a page-wide text-memory limit.

Layout tests retain metrics for same-line fragments with different font sizes, weight and style.
The fallback shaping test mixes a primary-font glyph with an installed fallback glyph and checks
that the aggregate metrics remain finite and positive. Source byte clusters remain available in
the same shaped records.

`InlineMetrics`, `LineBoxMetrics` and `line_box_metrics` drive layout placement. Normal line-height
uses aggregate shaped-face extents; explicit line-height uses primary-face extents. Natural
ascent/descent remain separate from preferred line-height, with the difference distributed as
half-leading. The active line accumulates maxima and finalizes baseline positions in one pass when
it closes, avoiding repeated shifts when later inline items increase the ascent. Replaced inline
images align their outer border-box bottom edge to the line baseline by default.

PR #10 extends the later platform-neutral inline subset: horizontal image margins, padding and
supported solid borders contribute to image placement, and `vertical-align` supports `baseline`,
`top` and `bottom` for images. Top/bottom margins, other alignment values, and top/bottom alignment
on non-replaced inline wrappers remain unsupported. These rules build on the baseline, line-height
and atomic-inline metric model in [CSS Inline Layout Level 3](https://drafts.csswg.org/css-inline-3/).
The later inline fragment and replaced-image alignment subset, including its current line-fitting
limits, is detailed in [inline formatting evidence](inline-formatting.md).

`TextFragment` carries an absolute baseline. Paint copies it into `DrawText`, and the macOS WGPU
renderer uses it for both shaped fallback runs and unshaped text. Missing-image alternate text keeps
its own content baseline inside the placeholder rather than inheriting the image's baseline.

Numerical layout tests cover text at multiple sizes; bold and italic runs; bidi runs; combining
clusters; aggregate fallback metrics for `normal`; primary-face metrics for explicit line-height;
positive and negative half-leading; mixed-size text beside inline images; one shared baseline for
text/image/text; invalid shaping metrics falling back to finite geometry; and the later
baseline/top/bottom image-placement cases. Paint tests verify baseline propagation and, in PR #10,
wrapped inline background/border fragments in display commands. These deterministic tests establish
the covered numerical placement independently from native pixels.

## Historical native pixel comparison

The pre-change captures came from `a946a23` (latest `main` after PR #8); the after captures use the
shared-baseline implementation from that historical branch. The nine frames were compared at their
original dimensions with `visual-diff-skill` 0.2.0, strict size matching, default thresholds and no
resizing/padding. Generated overlays/heatmaps were retained locally during that work.

| Frame | Decision | Changed pixels | SSIM | Edge F1 | Review |
| --- | --- | ---: | ---: | ---: | --- |
| `author-css-500x520` | similar | 1.583% | 0.993362 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-1000x600` | similar | 0.382% | 0.998644 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-320x480` | similar | 1.493% | 0.994624 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `basic-800x600` | similar | 0.478% | 0.998305 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `images-440x540` | different | 4.688% | 0.920199 | 0.3261 | Text beside replaced images now shares the image bottom-edge baseline; fallback alt text remains at the image content top. |
| `links-420x520` | similar | 0.657% | 0.997639 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `lists-400x500` | similar | 1.014% | 0.996052 | 1.0000 | Text glyph edges shifted within 1 physical pixel. |
| `tall-scrolled-320x480` | different | 11.041% | 0.962219 | 1.0000 | Repeated mixed-style line baselines change glyph pixels; all edges matched within 1 physical pixel. |
| `tall-top-320x480` | different | 10.808% | 0.962028 | 1.0000 | Repeated mixed-style line baselines change glyph pixels; all edges matched within 1 physical pixel. |

Those changed regions were inspected at the baseline integration head. The larger image-frame diff
was expected because surrounding text began sharing the replaced image's bottom-edge baseline while
alternate text stayed inside the image content box. The image fixture's recorded content height
changed from 327.4056 to 337.2133 logical pixels. No unmatched edges remained in either tall-page
frame under the one-pixel edge tolerance at that time.

The explicit native-evidence update mode refreshed the canonical captures after that historical
visual inspection. An ordinary `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` then
passed all nine pixel baselines and renderer resource invariants at the baseline integration head.
The associated platform-neutral integration command also passed 55 unit tests across layout, paint
and GPU at that historical head.

These are **historical, commit-scoped results**, not verification of PR #10's final review head.
PR #10 later adds borders, percentage sizing, expanded inline formatting, resource ownership and
profile accounting. Its development-session native capture did not complete because the local
LaunchServices/HIServices path failed. Therefore the checked-in baseline images prove the earlier
shared-baseline transition only; PR #10's newer visual behavior requires a fresh successful native
run before merge-time pixel claims are made.
