# Flexbox layout evidence

## Implemented subset

The bounded subset supports row containers with direct block or replaced-element items with definite main sizes. `flex-wrap` is non-inherited and supports `nowrap` (the initial value), `wrap` and `wrap-reverse`. Wrapping is limited to auto-height containers with no positive min-height or max-height and known used cross sizes for every direct item. Items form source-order lines when the next item plus its fixed column gap would exceed the content width; an oversized first item stays on its own overflowing line. `wrap-reverse` swaps cross-start and cross-end: it stacks lines from cross-end to cross-start and reverses per-item `flex-start`/`flex-end` alignment, while preserving source order and each line’s horizontal item order. Flow-relative `start`/`end` remain tied to the writing mode; center and stretch alignment are unchanged. Each line applies the existing `justify-content` and per-item `align-self`/container `align-items` behavior. A line's height is its tallest item, and fixed row gaps separate lines without adding a trailing gap. The container height is the sum of line heights and intervening row gaps. Definite-height or min/max-height wrapping requests use the existing block-flow fallback. `align-content`, the `flex` shorthand, columns, and full intrinsic sizing remain unsupported; the bounded `flex-basis` and `flex-shrink` support is limited to nowrap rows below.

For `nowrap`, containers may have a definite height, or use auto height when each direct item's used cross size is known before child layout: blocks require an explicit height, and images require intrinsic or explicit height information. The auto row height is the tallest item's outer cross size, subject to the container's min/max height. `justify-content` supports `start`/`flex-start`, `center`, `end`/`flex-end`, `space-between`, `space-around` and `space-evenly`; `align-items` supports `start`, `flex-start`, `center`, `end`, `flex-end` and default `stretch`. Per-item `align-self` supports `auto`, `start`, `flex-start`, `center`, `end`, `flex-end` and `stretch`. In the supported horizontal writing mode, flow-relative `start`/`end` align to the top/bottom and remain unchanged by `wrap-reverse`; `flex-start`/`flex-end` follow the flex cross-start/cross-end and swap when wrapping is reversed. `auto` uses the container's `align-items`; explicit values override it, and stretch applies the existing definite-height item sizing rule. `row-gap`, `column-gap` and `gap` support `normal`, unitless zero and nonnegative `px` lengths; the shorthand accepts one value or a row-gap/column-gap pair. The main-axis column gap separates adjacent items before remaining free space is distributed. `space-around` divides the remaining positive free space evenly and leaves half of one distributed share at each outer edge; `space-evenly` divides it into equal shares before, between and after items. Items stay in document order and retain the existing block, image and text fragments consumed by paint and hit testing.

Negative main-axis free space, including fixed gaps, is handled by the bounded `flex-shrink` subset in eligible nowrap rows; wrapped rows retain their prior no-shrink behavior and may overflow. `justify-content` distributes only positive free space left after fixed gaps; any remaining negative space keeps items at the start and overflows. Unsupported direct text items, tables/lists/line breaks, positioned or margined items, auto-height rows with indefinite item heights and auto-width block items fall back to normal block flow. Gap percentages are valid CSS values but unsupported by this subset. This is not full Flexbox conformance.

`flex-grow` accepts finite nonnegative `f32` numbers and is non-inherited, with an initial value of zero. In `nowrap` rows it grows direct block items with definite widths and replaced images with explicit widths and heights. Growing items with min/max width constraints are unsupported; growing images with min/max height constraints are unsupported. A row with any growing item and `flex-wrap: wrap` uses the existing block-flow fallback. Positive free space is first reduced by fixed gaps, then distributed by grow factors: factors whose sum is below one receive their requested fraction of that space, while factors whose sum is at least one are normalized to fill it. Any remainder is passed to the existing `justify-content` behavior. Negative free space does not grow items; shrink behavior is described below. The allocated border-box width is used to lay out the item and its descendants, and fixed-size image height is preserved. The distribution follows [CSS Flexible Box Layout Module Level 1, sections 7.2.1 and 9.7](https://www.w3.org/TR/css-flexbox-1/).

`flex-basis` is non-inherited and accepts `auto` (initial), finite nonnegative `px` lengths and unitless zero. In eligible `nowrap` rows, `auto` uses the existing main-size width, while an explicit length replaces that width as the flex base size before grow/shrink distribution. The value is converted through the item's `box-sizing`; direct blocks still require a definite width, and replaced images require explicit width and height. Explicit bases reflow descendants and preserve image height. Rows with wrapping, main-size min/max constraints, or images without explicit dimensions use block-flow fallback. Percentages, `content`, intrinsic sizing and auto-width items are unsupported. The behavior follows [CSS Flexible Box Layout Module Level 1, sections 7.2.3 and 9.7](https://www.w3.org/TR/css-flexbox-1/).

`flex-shrink` accepts finite nonnegative `f32` numbers and is non-inherited, with an initial value of one. In `nowrap` rows with negative free space, direct blocks with definite widths and replaced images with explicit widths and heights shrink in proportion to their scaled factors (`flex-shrink` multiplied by the inner flex base size). Fixed gaps are included in the deficit before it is distributed. When the raw shrink factors sum below one, only that fraction of the deficit is removed and the remainder overflows; otherwise, the full deficit is distributed. Explicit zero keeps an item at its base width, allowing other items to absorb the deficit. Shrinkable blocks with main-size min/max constraints, shrinkable images with main- or cross-size min/max constraints, and shrinkable images without explicit dimensions use block-flow fallback when shrinking is needed. If distribution would require a negative content width, the entire row falls back instead of partially freezing items. Resulting widths reflow descendants and preserve explicit image heights. Wrapped rows keep the previous no-shrink behavior. Automatic min-content sizing, min/max freezing and percentage/content/intrinsic flex-basis values are unsupported. The subset follows [CSS Flexible Box Layout Module Level 1, sections 7.2.3 and 9.7](https://www.w3.org/TR/css-flexbox-1/).

## Deterministic evidence

At the fixed-gap implementation head, `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style -p acro-layout -p acro-scene` passed **45 style, 92 layout and 12 scene tests**. The style tests cover shorthand/longhand parsing, invalid values and cascade order; layout tests cover all supported justification values, one-item behavior, overflow and row-gap behavior; the scene test verifies both gapped link targets hit at their painted positions. At the current flex-basis implementation head, focused flex tests passed **9 style and 36 layout tests**, and the full style/layout suites passed **171 style and 156 layout tests**. Coverage includes basis parsing/cascade, width override, zero and pixel bases, box sizing, grow and scaled shrink, fixed gaps, descendant reflow, image height and conservative fallbacks. The full local gate and render/native smokes are recorded in the current handover plan.

The fixture adds two flex-positioned links, `First` and `Second`. The 1600×1200 native capture comparison with the previous baseline reports `different`, as expected: **9,129/1,920,000 pixels changed (0.4755%)**, MAE **0.5842**, SSIM **0.988255**, and edge F1 **0.7347**. The changed regions are limited to the new link row and the existing following text shifted down by 36 CSS pixels. The comparison images were used for visual review; the checked-in evidence keeps these compact metrics and the canonical render baselines. The auto-height tests use in-memory layouts and do not modify this captured fixture.

## Synthetic layout cost

Command: `CARGO_NET_OFFLINE=true cargo bench --locked -p acro-layout --bench flex_layout`.

Target: macOS 14.7.1 (23H222), Apple M1 Pro, arm64, Rust 1.95.0. The benchmark compares otherwise identical fixed-size child fixtures using block flow, definite-height flex rows and auto-height flex rows in the same optimized build. Seven-sample median layout time, after two warmups:

| Direct items | Block flow (µs) | Definite-height flex (µs) | Auto-height flex (µs) | Flex item capacity |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 1.356 | 1.781 | 1.847 | 256 bytes |
| 32 | 3.088 | 4.453 | 4.848 | 1,024 bytes |
| 128 | 9.396 | 14.125 | 15.187 | 4,096 bytes |

In this run the auto-height cases took about 3.7–8.9% longer than the matching definite-height flex cases. Flex rows also took longer than the block cases. These are small synthetic workload observations, not optimization results or broad page-performance claims. The counted flex-item buffer capacity is 32 bytes per item in these cases; allocator metadata and other pass scratch are excluded.

After adding fixed gaps, the benchmark also measures `gap:8px` rows. Two optimized runs on the same target produced these seven-sample medians (µs/layout):

| Direct items | Block flow | Definite flex | Auto-height flex | Flex with 8px gap | Flex item capacity |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 1.356 / 1.356 | 1.785 / 1.756 | 1.877 / 1.872 | 1.772 / 1.758 | 256 bytes |
| 32 | 3.135 / 3.125 | 4.526 / 4.484 | 4.937 / 4.901 | 4.526 / 4.489 | 1,024 bytes |
| 128 | 9.479 / 9.458 | 14.208 / 14.000 | 15.437 / 15.458 | 14.041 / 14.062 | 4,096 bytes |

The fixed-gap cases do not show a consistent timing penalty relative to the definite-height cases in this synthetic workload; differences are small and no speedup or broad page-performance claim is made. The tests establish the intended geometry. The extra gap state is two `f32` fields per `ComputedStyle`: measured size is 152 bytes on this target, eight bytes more than the 144-byte pre-gap record. The benchmark does not measure allocator metadata, RSS or real-page behavior.

Adding `display`, `justify-content` and `align-items` raised `ComputedStyle` from 140 to 144 bytes on this target. Gap state raises it to 152 bytes, or eight additional inline bytes per styled node; the measurement excludes the `StyleTree` vector header and allocator overhead.

The `flex-grow` field raises `ComputedStyle` from 244 to 248 bytes in the current arm64 build, adding four inline bytes per styled node. The fixed-size `FlexItem` record and its per-item buffer capacity did not change. Since `ComputedStyle` is public, downstream struct literals must include the new field or use `..Default::default()`. The synthetic benchmark's latest seven-sample medians after two warmups were:

| Direct items | Fixed flex row (µs/layout) | Flex-grow row (µs/layout) | Flex-grow overhead |
| ---: | ---: | ---: | ---: |
| 8 | 2.141 | 2.160 | 0.9% |
| 32 | 5.458 | 5.458 | 0.0% |
| 128 | 16.854 | 17.187 | 2.0% |

These are seven-sample medians after two warmups on the same optimized build and target. The grow rows use item-count-scaled container widths of 328, 712 and 2,248 CSS px for 8, 32 and 128 items, respectively, to ensure positive free space; they are not otherwise identical to the fixed flex rows. This is not a broad latency or real-page performance claim. The grow case distributes positive free space among fixed-size block items; it does not cover wrapping, constraints, images, or page-level workload costs.

The `flex-shrink` field raises `ComputedStyle` from 248 to 252 bytes in this arm64 build, adding four more inline bytes per styled node. The fixed-size `FlexItem` record and 32-byte-per-item capacity remained unchanged. The optimized benchmark measured matched negative-free-space rows with 8, 32 and 128 direct items; the row widths were 76, 364 and 1,516 CSS px, leaving a 20px deficit in each case. The command was `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-layout --bench flex_layout`; seven-sample medians after two warmups were:

| Direct items | Explicit-zero overflow (µs/layout) | Flex-shrink (µs/layout) | Difference |
| ---: | ---: | ---: | ---: |
| 8 | 2.156 | 2.212 | +2.6% |
| 32 | 5.437 | 5.703 | +4.9% |
| 128 | 16.812 | 18.125 | +7.8% |

The shrink case distributes a fixed 20px deficit across definite-width blocks; its comparison only describes this synthetic workload. It is not a broad latency claim. The benchmark excludes allocator metadata, RSS and real-page behavior.

The `flex-basis` field raises `ComputedStyle` from 252 to 260 bytes in this arm64 build; the fixed `FlexItem` record and 32-byte-per-item capacity remain unchanged. A paired optimized case uses the same widths and positive free space as the grow case, with `flex-basis:16px` overriding each item's `width:12px`. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-layout --bench flex_layout` reported these seven-sample medians after two warmups:

| Direct items | Grow row (µs/layout) | Grow with flex-basis (µs/layout) | Difference |
| ---: | ---: | ---: | ---: |
| 8 | 2.204 | 2.210 | +0.3% |
| 32 | 5.572 | 5.682 | +2.0% |
| 128 | 17.604 | 17.666 | +0.4% |

The cases use row widths of 328, 712 and 2,248 CSS px for 8, 32 and 128 items. The basis case exercises explicit length lookup with grow distribution; it is a synthetic comparison, not a broad latency claim. Allocator metadata, RSS and real-page behavior remain unmeasured.

## CSS `flex` shorthand

The bounded parser accepts `initial` (`0 1 auto`), `none` (`0 0 auto`), `auto` (`1 1 auto`), finite nonnegative grow/shrink factors and an `auto`, pixel or zero basis. An omitted grow or shrink factor defaults to one; an omitted basis defaults to zero. Unitless zero is a factor unless it appears as the third component after two factors, where CSS permits it as a zero basis. A basis can appear before or between factors. Percentages, `content`, intrinsic basis values, negative factors, malformed component counts and unsupported units are ignored atomically. Each valid shorthand becomes one compact cascade declaration that sets all three computed longhands together, preserving importance and source order. The subset follows the [`flex` property definition in CSS Flexible Box Layout Level 1](https://www.w3.org/TR/css-flexbox-1/#flex-property).

Parser and cascade tests cover keyword and component forms, basis/factor ordering, shorthand resets, `!important`, source order, non-inheritance and atomic invalid-value omission. Layout tests show `flex:1` replacing width with a zero basis before growth, `flex:auto` using width before growth, `flex:0 1 <length>` feeding scaled shrink after a fixed gap, and wrapped `flex:1` falling back to block flow. The shorthand uses the existing computed fields and adds no layout-item or scratch storage. Focused `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex_shorthand` passed 4 tests (3 style and 1 layout); the separate `flex_basis_with_wrapping_or_min_width_constraints_falls_back` regression passed.

The `align-self` field raises the current `ComputedStyle` size from the previously recorded 152 bytes to 160 bytes in this arm64 build, or eight more inline bytes per styled node. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-layout --bench flex_layout` reported that size and median block/definite-flex/auto-flex/gap-flex times of 1.512/1.895/1.920/1.914 µs for 8 items, 3.458/4.770/4.890/4.838 µs for 32, and 10.271/15.000/16.895/15.812 µs for 128 on macOS 14.7.1 (23H222), arm64, Rust 1.87.0. These fixtures do not set `align-self`, so their timings do not isolate the per-item alignment resolution; they support no speedup claim.

The `flex-wrap` field increases `ComputedStyle` from 160 to 164 bytes in this arm64 build. The benchmark now includes auto-height wrapped rows at 120px content width, with and without `gap:8px`, at 8, 32 and 128 items. On macOS 14.7.1, arm64, Rust 1.87.0, one optimized run reported median wrapped / wrapped-with-gap times of 1.906/1.902 µs for 8 items, 4.807/4.843 µs for 32, and 14.958/14.854 µs for 128. Each case retained 32 bytes of flex-item capacity per item (256, 1,024 and 4,096 bytes respectively). These synthetic figures include multiple lines at the selected width, do not isolate wrapping overhead from line count or width, and support no broad performance claim; allocator metadata and real-page behavior remain unmeasured.

## `justify-content: space-around`

This bounded extension applies to the existing single-line row subset. After fixed column gaps and item outer widths are removed from the container's content width, each item receives an equal share of positive free space; half of a share is placed before the first item and after the last. A single item is centered when free space is positive. Negative free space keeps items at the start and overflows, consistent with the current subset. No per-layout scratch storage was added.

Deterministic cases verify two 20px items at x=15px and x=65px in a 100px row; with a 10px column gap they start at x=12.5px and x=67.5px. A single 20px item is centered at x=40px. Two 20px items in a 30px row start at x=0px and x=20px and overflow. A scene test confirms gapped links remain hit-testable at the new painted positions. The behavior follows the [`justify-content` definition in CSS Flexible Box Layout Level 1](https://www.w3.org/TR/css-flexbox-1/#propdef-justify-content).

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex` passed 2 style and 14 layout tests; the focused `space_around` run passed 1 layout and 1 scene hit-test regression. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace tests, strict Clippy, formatting and no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the existing deterministic trace matches its fixture. No native pixel comparison or performance benchmark was run.

## `justify-content: space-evenly`

This bounded extension applies to the existing single-line row subset. After fixed column gaps and item outer widths are removed from the container's content width, positive free space is divided by `n + 1`, where `n` is the number of items. Each edge space and each between-item space receives that share. A single item is centered; empty rows create no item positions. Negative free space keeps items at the start and overflows, consistent with the current subset. No per-layout scratch storage was added. The distribution follows [CSS Box Alignment Module Level 3](https://www.w3.org/TR/css-align-3/#distribution-values); overflow behavior follows the existing safe-start policy for this supported subset.

Deterministic cases verify two 20px items at x=20px and x=60px in a 100px row; with a 10px column gap they start at x=16⅔px and x=63⅓px. A single 20px item is centered at x=40px, an empty row produces no item, and two 20px items in a 30px row start at x=0px and x=20px and overflow. A scene test confirms gapped links remain hit-testable at their new painted positions.

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout -p acro-scene flex` passed 18 focused tests (2 style, 15 layout and 1 scene). `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the deterministic render trace matches its fixture. No native pixel comparison or performance benchmark was run.

## `flex-wrap: wrap`

Parser and cascade tests cover the supported keywords, the non-inherited initial value and ignored unsupported values. Layout tests cover exact column-gap width fits, source-order line formation, per-line justification and item alignment, row-gap spacing without a trailing gap, oversized first items, hidden children, replaced images, following block placement and block-flow fallback for definite or min/max-height containers. A scene test verifies that links on each wrapped line hit at their painted locations. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout -p acro-scene flex` passed 20 layout, 2 scene and 5 style tests. The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate passed workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed after updating the deterministic trace with the new default `flex_wrap: NoWrap` debug field; removing just that field from generated output produced a byte-identical comparison against the prior trace. This is CPU trace evidence, not a native pixel capture.

## Limits

Renderer pixels establish this fixture's native rendering on this macOS host. The scene test exercises deterministic link hit targets and cursor state; it does not establish a physical mouse/touchpad click. Live pointer/key/clipboard delivery remains unobserved because the UI bridge could not attach to the interactive demo window.
