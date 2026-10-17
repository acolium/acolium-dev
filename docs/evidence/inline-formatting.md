# Inline formatting subset

## Supported behavior

The style parser accepts non-inherited `vertical-align` keywords `baseline`, `top`, and `bottom`. Replaced inline images use the bottom of their outer border box as the default baseline; `top` and `bottom` align the image's outer border box to the current line box. Horizontal image margins, padding and supported solid borders participate in inline geometry.

Styled non-replaced inline elements produce one `BoxFragment` per visible line when they have a background or supported solid border. Horizontal margins, padding and border edges affect line placement. The left margin/border/padding appears on the first fragment; the right margin/border/padding appears on the final fragment. Top/bottom borders and padding follow each line fragment while existing line-height calculation remains based on text and replaced inline metrics. This is a bounded slice of CSS inline-box behavior, not a complete inline formatting context.

The layout traversal remains iterative. Text fragments retain source ranges, shaped-cluster resources, bidi-selected visual order and the shared baseline contract. Inline contexts and pending image-alignment records use reusable vectors scoped to one layout pass. `LayoutOutput` reports those selected vector-buffer capacities separately from output fragment storage; they are not a complete transient-layout-memory measurement.

## Deliberate limits and review findings

This is not full CSS inline formatting. `vertical-align: top|bottom` applies to replaced inline images, not non-replaced inline wrappers. `middle`, `sub`, `super`, lengths and percentages are unsupported. Inline top/bottom margins, inline relative positioning, inline width/height, floats, inline-block layout, direction-dependent edge selection, empty decorated inline boxes and complete block-in-inline splitting remain unsupported. The CSS parser does not add border shorthands or per-side border declarations.

The line-fitting model also remains incomplete at inline edges. A non-replaced inline wrapper's final right margin/padding/border is appended by `finish_inline` after its child content has already been selected for the line. The preceding text planner therefore does not reserve that closing edge; the final edge can overflow a line that would otherwise have broken before the last word. Correct closing-edge participation in line fitting is a priority before further performance tuning of this path.

Reviewer source inspection also found that the current decorated inline-image wrap predicate counts left padding/border once in `left_advance` and again inside `outer_width`, while actual placement advances those edges only once. That can force an image to a new line even when its true margin-box width fits. This is a platform-neutral layout defect and should be corrected with a focused regression before treating PR #10 inline image wrapping as merge-ready. Do not regenerate native baselines to absorb such a geometry error.

The minimum-width first-word case deliberately allows an unbreakable word to overflow after moving the inline start edge to a fresh line. It does not split shaped clusters or invent an additional break opportunity.

## Deterministic coverage

Existing tests cover bounded `vertical-align` parsing/non-inheritance, decorated inline-image geometry and baseline/top/bottom placement, centered alignment, wrapped inline box fragments/start/end edges, first-word reflow after a left start edge, and paint command generation. The synthetic workload is `crates/acro-layout/benches/inline_formatting.rs`.

`tests/fixtures/basic.trace` changed for the new computed-style fields but its historical geometry must not be used to imply the edge cases above are covered.

## Mixed inline workload measurement

The recorded benchmark parses/styles a 35,854-byte synthetic document before timing. Repeated content mixes multiple font sizes, Hebrew/Japanese, combining and emoji-ZWJ text, decorated spans and 96 padded/bordered 8×8 images. A fixed character-count measurer avoids system-font variability. The paired recorded observation was:

| Observation | Stage 2 before | Inline formatting after |
| --- | ---: | ---: |
| Text fragments | 768 | 768 |
| Box fragments | 3 | 271 |
| Image fragments | 96 | 96 |
| Peak inline-context vector buffer | not instrumented | 352 bytes |
| Peak image-alignment vector buffer | not instrumented | 160 bytes |
| Median microseconds per layout | 648.343 | 659.923 |

The run added 268 box fragments, reported 512 bytes across the two measured scratch buffers and was 1.79% slower in that single paired synthetic run. It does not measure real shaping, allocation counts, total transient layout memory, allocator overhead, RSS, native pixels or the untested closing-edge geometry cases.

Reproduce the benchmark with:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
```

## Native evidence boundary

No native screenshot or pixel comparison is claimed for the PR #10 inline-formatting implementation. The current work session's native launch/capture path failed before a full capture completed. Platform-neutral layout/paint tests are the evidence for the covered slice, and the review defects above remain CPU-layout issues independent of a device/emulator.
