# Single-line Flexbox layout evidence

## Implemented subset

The bounded subset supports one-line row containers with direct block or replaced-element items with definite main sizes. Containers may have a definite height, or use auto height when each direct item's used cross size is known before child layout: blocks require an explicit height, and images require intrinsic or explicit height information. The auto row height is the tallest item's outer cross size, subject to the container's min/max height. `justify-content` supports `start`/`flex-start`, `center`, `end`/`flex-end`, `space-between`, `space-around` and `space-evenly`; `align-items` supports the same start/center/end choices and default `stretch`. Per-item `align-self` supports `auto`, start/flex-start, center, end/flex-end and stretch. `auto` uses the container's `align-items`; explicit values override it, and stretch applies the existing definite-height item sizing rule. `row-gap`, `column-gap` and `gap` support `normal`, unitless zero and nonnegative `px` lengths; the shorthand accepts one value or a row-gap/column-gap pair. The main-axis column gap separates adjacent items before remaining free space is distributed. `space-around` divides the remaining positive free space evenly and leaves half of one distributed share at each outer edge; `space-evenly` divides it into equal shares before, between and after items. Row gap does not change a single-line row. Items stay in document order and retain the existing block, image and text fragments consumed by paint and hit testing.

Negative main-axis free space, including fixed gaps, keeps items at the start and overflows; there is no shrinking. `justify-content` distributes only positive free space left after the fixed gaps; negative space keeps items at the start and overflows. Unsupported direct text items, tables/lists/line breaks, positioned or margined items, auto-height rows with indefinite item heights and auto-width block items fall back to normal block flow. Gap percentages are valid CSS values but unsupported by this subset; wrapping, columns, flex factors and content-measured auto-height block items remain unsupported. This is not full Flexbox conformance.

## Deterministic evidence

At the fixed-gap implementation head, `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style -p acro-layout -p acro-scene` passed **45 style, 92 layout and 12 scene tests**. The style tests cover shorthand/longhand parsing, invalid values and cascade order; layout tests cover all supported justification values, one-item behavior, overflow and row-gap behavior; the scene test verifies both gapped link targets hit at their painted positions. The full local gate and render/native smokes are recorded in the current handover plan.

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

The `align-self` field raises the current `ComputedStyle` size from the previously recorded 152 bytes to 160 bytes in this arm64 build, or eight more inline bytes per styled node. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-layout --bench flex_layout` reported that size and median block/definite-flex/auto-flex/gap-flex times of 1.512/1.895/1.920/1.914 µs for 8 items, 3.458/4.770/4.890/4.838 µs for 32, and 10.271/15.000/16.895/15.812 µs for 128 on macOS 14.7.1 (23H222), arm64, Rust 1.87.0. These fixtures do not set `align-self`, so their timings do not isolate the per-item alignment resolution; they support no speedup claim.

## `justify-content: space-around`

This bounded extension applies to the existing single-line row subset. After fixed column gaps and item outer widths are removed from the container's content width, each item receives an equal share of positive free space; half of a share is placed before the first item and after the last. A single item is centered when free space is positive. Negative free space keeps items at the start and overflows, consistent with the current subset. No per-layout scratch storage was added.

Deterministic cases verify two 20px items at x=15px and x=65px in a 100px row; with a 10px column gap they start at x=12.5px and x=67.5px. A single 20px item is centered at x=40px. Two 20px items in a 30px row start at x=0px and x=20px and overflow. A scene test confirms gapped links remain hit-testable at the new painted positions. The behavior follows the [`justify-content` definition in CSS Flexible Box Layout Level 1](https://www.w3.org/TR/css-flexbox-1/#propdef-justify-content).

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout flex` passed 2 style and 14 layout tests; the focused `space_around` run passed 1 layout and 1 scene hit-test regression. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace tests, strict Clippy, formatting and no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the existing deterministic trace matches its fixture. No native pixel comparison or performance benchmark was run.

## `justify-content: space-evenly`

This bounded extension applies to the existing single-line row subset. After fixed column gaps and item outer widths are removed from the container's content width, positive free space is divided by `n + 1`, where `n` is the number of items. Each edge space and each between-item space receives that share. A single item is centered; empty rows create no item positions. Negative free space keeps items at the start and overflows, consistent with the current subset. No per-layout scratch storage was added. The distribution follows [CSS Box Alignment Module Level 3](https://www.w3.org/TR/css-align-3/#distribution-values); overflow behavior follows the existing safe-start policy for this supported subset.

Deterministic cases verify two 20px items at x=20px and x=60px in a 100px row; with a 10px column gap they start at x=16⅔px and x=63⅓px. A single 20px item is centered at x=40px, an empty row produces no item, and two 20px items in a 30px row start at x=0px and x=20px and overflow. A scene test confirms gapped links remain hit-testable at their new painted positions.

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout -p acro-scene flex` passed 18 focused tests (2 style, 15 layout and 1 scene). `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the deterministic render trace matches its fixture. No native pixel comparison or performance benchmark was run.

## Limits

Renderer pixels establish this fixture's native rendering on this macOS host. The scene test exercises deterministic link hit targets and cursor state; it does not establish a physical mouse/touchpad click. Live pointer/key/clipboard delivery remains unobserved because the UI bridge could not attach to the interactive demo window.
