# Inline formatting subset

## Supported behavior

The style parser accepts non-inherited `vertical-align` keywords `baseline`, `top`, and `bottom`. Replaced inline images use the bottom of their outer border box as the default baseline; `top` and `bottom` align the image's outer border box to the current line box. Horizontal image margins, padding and supported solid borders participate in inline geometry.

Styled non-replaced inline elements produce one `BoxFragment` per visible line when they have a background or supported solid border. Horizontal margins, padding and border edges affect line placement. The left margin/border/padding appears on the first fragment; the right margin/border/padding appears on the final fragment. Top/bottom borders and padding follow each line fragment while existing line-height calculation remains based on text and replaced inline metrics. This is a bounded slice of CSS inline-box behavior, not a complete inline formatting context.

The layout traversal remains iterative. Text fragments retain source ranges, shaped-cluster resources, bidi-selected visual order and the shared baseline contract. Inline contexts and pending image-alignment records use reusable vectors scoped to one layout pass. `LayoutOutput` reports those selected vector-buffer capacities separately from output fragment storage; they are not a complete transient-layout-memory measurement.

## Deliberate limits and review findings

This is not full CSS inline formatting. `vertical-align: top|bottom` applies to replaced inline images, not non-replaced inline wrappers. `middle`, `sub`, `super`, lengths and percentages are unsupported. Inline top/bottom margins, inline relative positioning, inline width/height, floats, inline-block layout, direction-dependent edge selection, empty decorated inline boxes and complete block-in-inline splitting remain unsupported. The CSS parser does not add border shorthands or per-side border declarations.

The line-fitting model also remains incomplete at non-replaced inline closing edges. A wrapper's final right margin/padding/border is appended by `finish_inline` after its child content has already been selected for the line. The preceding text planner therefore does not reserve that closing edge; the final edge can overflow a line that would otherwise have broken before the last word. Correct closing-edge participation in line fitting is the next inline-layout correctness target and must preserve shaped-cluster and bidi source boundaries.

The earlier PR #10 review found a separate arithmetic bug in decorated inline-image wrapping: the fit predicate counted left padding/border in both `left_advance` and `outer_width` even though placement advances those edges only once. Commit `37ef45cd3f2608a80ab985ce4d7c2500ae20950e` fixes the predicate to use the exact placement advance (`left_advance + width + right_advance`) and adds `decorated_inline_image_fit_counts_each_left_edge_once`. The 24px regression keeps 8px of preceding text plus a 2px left border, 4px left padding and 8px image content on one 22px line. That former merge blocker is resolved; it must not be reintroduced while fixing the broader closing-edge model.

The minimum-width first-word case deliberately allows an unbreakable word to overflow after moving the inline start edge to a fresh line. It does not split shaped clusters or invent an additional break opportunity.

## Deterministic coverage

Existing tests cover bounded `vertical-align` parsing/non-inheritance, decorated inline-image geometry and baseline/top/bottom placement, exact decorated-image fit accounting, centered alignment, wrapped inline box fragments/start/end edges, first-word reflow after a left start edge, and paint command generation. The synthetic workload is `crates/acro-layout/benches/inline_formatting.rs`.

`tests/fixtures/basic.trace` changed for the new computed-style fields but its historical geometry must not be used to imply the remaining closing-edge case is covered.

## Mixed inline workload measurement

The recorded benchmark parses/styles a 35,854-byte synthetic document before timing. Repeated content mixes multiple font sizes, Hebrew/Japanese, combining and emoji-ZWJ text, decorated spans and 96 padded/bordered 8×8 images. A fixed character-count measurer avoids system-font variability. The paired implementation observation was:

| Observation | Stage 2 before | Inline formatting after |
| --- | ---: | ---: |
| Text fragments | 768 | 768 |
| Box fragments | 3 | 271 |
| Image fragments | 96 | 96 |
| Peak inline-context vector buffer | not instrumented | 352 bytes |
| Peak image-alignment vector buffer | not instrumented | 160 bytes |
| Median microseconds per layout | 648.343 | 659.923 |

The run added 268 box fragments, reported 512 bytes across the two measured scratch buffers and was 1.79% slower in that single paired synthetic run. It does not measure real shaping, allocation counts, total transient layout memory, allocator overhead, RSS, native pixels or the untested closing-edge geometry cases.

After the decorated-image fit correction, the author reran the same benchmark on commit `37ef45cd3f2608a80ab985ce4d7c2500ae20950e`; it still reported 768 text fragments, 271 box fragments, 96 image fragments, 352/160 bytes in the selected inline scratch capacities, and 648.737 microseconds per layout. That is a separate single-run observation, not evidence that the arithmetic fix causes a speedup. Later reviewer paint/profile commits do not change layout code but have not been executed in this reviewer environment.

Reproduce the benchmark with:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
```

## Native evidence boundary

No native screenshot or pixel comparison is claimed for the PR #10 inline-formatting implementation. The development host's native launch/capture path failed before a full capture completed. Platform-neutral layout/paint tests are the evidence for the covered slice. The resolved image-fit defect and remaining closing-edge gap are CPU-layout concerns independent of a device/emulator.
