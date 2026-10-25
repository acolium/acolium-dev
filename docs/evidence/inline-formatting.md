# Inline formatting subset

## Supported behavior

The style parser accepts non-inherited `vertical-align` keywords `baseline`, `top`, and `bottom`. Replaced inline images use the bottom of their outer border box as the default baseline; `top` and `bottom` align the image's outer border box to the current line box. Horizontal image margins, padding and supported solid borders participate in inline geometry.

Styled non-replaced inline elements produce one `BoxFragment` per visible line when they have a background or supported solid border. Horizontal margins, padding and border edges affect line placement. The left margin/border/padding appears on the first fragment; the right margin/border/padding appears on the final fragment. Top/bottom borders and padding follow each line fragment while existing line-height calculation remains based on text and replaced inline metrics. This is a bounded slice of CSS inline-box behavior, not a complete inline formatting context.

The layout traversal remains iterative. Text fragments retain source ranges, shaped-cluster resources, bidi-selected visual order and the shared baseline contract. Inline contexts and pending image-alignment records use reusable vectors scoped to one layout pass. `LayoutOutput` reports those selected vector-buffer capacities separately from output fragment storage; they are not a complete transient-layout-memory measurement.

## Deliberate limits and review findings

This is not full CSS inline formatting. `vertical-align: top|bottom` applies to replaced inline images, not non-replaced inline wrappers. `middle`, `sub`, `super`, lengths and percentages are unsupported. Inline top/bottom margins, inline relative positioning, inline width/height, floats, inline-block layout, direction-dependent edge selection, empty decorated inline boxes and complete block-in-inline splitting remain unsupported. Inline boxes use the bounded border shorthand and per-side width longhands described in [CSS border shorthand evidence](css-border-shorthand.md); per-side styles and colors remain unsupported.

Text line planning reserves active non-replaced inline wrappers' combined right margin/padding/border on the terminal text line before choosing its final legal break. When an inline image is the last content before those wrappers close, image placement includes the same closing-edge budget. The planner keeps the first-line remaining width separate from the final-line width, including the case where one line is both first and final. Nested closing edges are summed once, trailing collapsible whitespace does not hide the close, and shaped-cluster/bidi source ranges remain the planner's break boundaries. An unbreakable final token still overflows intact when no legal opportunity can satisfy the edge budget.

The earlier PR #10 review found a separate arithmetic bug in decorated inline-image wrapping: the fit predicate counted left padding/border in both `left_advance` and `outer_width` even though placement advances those edges only once. Commit `37ef45cd3f2608a80ab985ce4d7c2500ae20950e` fixes the predicate to use the exact placement advance (`left_advance + width + right_advance`) and adds `decorated_inline_image_fit_counts_each_left_edge_once`. The 24px regression keeps 8px of preceding text plus a 2px left border, 4px left padding and 8px image content on one 22px line. That former merge blocker is resolved; it must not be reintroduced while fixing the broader closing-edge model.

The minimum-width first-word case deliberately allows an unbreakable word to overflow after moving the inline start edge to a fresh line. It does not split shaped clusters or invent an additional break opportunity.

## PR #11 reviewer correctness follow-up

The original terminal-line planner searched optional break opportunities without checking whether the entire final text segment already fitted the closing-edge budget. Thus an ordinary `aa bb` token sequence could be split even when the content plus closing padding fitted on one line. Commit `023208a` first checks that full final segment, while retaining mandatory earlier breaks; `ad2066f` adds a full layout regression and `ee98dc6` corrects its assertion to reflect collapsed interword spaces in text fragments.

The event-stack lookahead also encountered deferred direct text siblings: when a whitespace-only node was scheduled, its later sibling had not yet been added to the event stack. Treating that whitespace as terminal could reserve a wrapper edge too early and needlessly split preceding text. Commit `77b2739` checks future direct siblings before assuming closure, skips expensive closing-edge lookahead for whitespace-only text nodes, and covers comment-separated whitespace followed by visible text. These changes retain iterative traversal and add no persistent per-node state.

PR #11 source-reviewed changes and the nested whitespace-only subtree follow-up were verified on implementation commit `47cd62f`: the full local workspace gate and render trace passed. The current-head native-render smoke failed before launch with LaunchServices `NSOSStatusErrorDomain -10822`, so no current-head pixel acceptance is claimed. Fully general block-in-inline recovery remains outside this lookahead subset; these tests do not establish complete CSS inline conformance.

## Deterministic coverage

Tests cover bounded `vertical-align` parsing/non-inheritance, decorated inline-image geometry and baseline/top/bottom placement, exact decorated-image fit accounting, centered alignment, wrapped inline box fragments/start/end edges, first-word reflow after a left start edge, text-only and nested closing-edge reflow, trailing whitespace before close, mixed bidi/shaped text with a combining cluster, image placement near a close, zero-width unbreakable progress, and paint command generation. The synthetic workload is `crates/acro-layout/benches/inline_formatting.rs`.

`tests/fixtures/basic.trace` changed for the new computed-style fields; its historical geometry is not evidence for the focused closing-edge cases above.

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

For the closing-edge follow-up, the same inline benchmark was run at merged-main baseline `16c05d9` and after the change on the same machine and shared Cargo target. All runs reported 768 text fragments, 271 box fragments, 96 image fragments, and 352/160 bytes of selected inline scratch capacity. The baseline median was 654.078 microseconds per layout; two post-change runs measured 653.824 and 657.717 microseconds. That sub-percent spread is within single-workload run variability and supports no speed claim. The benchmark primarily provides a guard against an obvious workload regression; the correctness claims come from the focused deterministic tests.

After stable paint ordering and terminal-edge whitespace lookahead, implementation commit `47cd62f` reported 768 text fragments, 243 box fragments, 96 image fragments, 1,107 paint-order items, 17,712 bytes of paint-order capacity, and 6,980 bytes of selected node-order scratch. The median was 674.159 microseconds per layout. The earlier pre-ordering observation was 668.463 microseconds; other post-ordering samples ranged from 668.597 to 718.177 microseconds. The measured difference is within this one-host run spread and supports no performance claim. The scratch statistic excludes event/text-planning stacks, allocator metadata and RSS.

Reproduce the benchmark with:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
```

## Native evidence boundary

No native screenshot or pixel comparison is claimed for this follow-up. `scripts/native-render-smoke.sh` was attempted on implementation commit `47cd62f`, but LaunchServices returned `kLSServerCommunicationErr` (-10822) before capture; checked-in baselines were not updated. Platform-neutral layout/paint tests are the evidence for the covered slice.
