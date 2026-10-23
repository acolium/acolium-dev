# Single-line Flexbox layout evidence

## Implemented subset

The bounded subset supports one-line row containers with direct block or replaced-element items with definite main sizes. Containers may have a definite height, or use auto height when each direct item's used cross size is known before child layout: blocks require an explicit height, and images require intrinsic or explicit height information. The auto row height is the tallest item's outer cross size, subject to the container's min/max height. `justify-content` supports `start`/`flex-start`, `center`, `end`/`flex-end` and `space-between`; `align-items` supports the same start/center/end choices and default `stretch`. Items stay in document order and retain the existing block, image and text fragments consumed by paint and hit testing.

Negative main-axis free space keeps items at the start and overflows; there is no shrinking. Unsupported direct text items, tables/lists/line breaks, positioned or margined items, auto-height rows with indefinite item heights and auto-width block items fall back to normal block flow. Wrapping, columns, flex factors, gaps and content-measured auto-height block items remain unsupported. This is not full Flexbox conformance.

## Deterministic evidence

`CARGO_NET_OFFLINE=true cargo test --locked -p acro-style -p acro-layout` passed **43 style tests and 90 layout tests**. `CARGO_NET_OFFLINE=true cargo test --locked -p acro-scene auto_height_flex_links_remain_clickable_in_their_painted_locations` passed; it checks both link labels hit their `/first` and `/second` targets with the pointer cursor after the row height is derived from the links. Layout tests cover a row height derived from constrained block items and from an intrinsic image, parent min/max height, box edges, downstream placement, item overflow, and fallback for auto-height items without known heights. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and the native renderer smoke passed at the new implementation head; all nine native frames matched tracked evidence.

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

Adding `display`, `justify-content` and `align-items` raises `ComputedStyle` from 140 to 144 bytes on this target, or four inline bytes per styled node. This measurement is target-specific and excludes the `StyleTree` vector header and allocator overhead.

## Limits

Renderer pixels establish this fixture's native rendering on this macOS host. The scene test exercises deterministic link hit targets and cursor state; it does not establish a physical mouse/touchpad click. Live pointer/key/clipboard delivery remains unobserved because the UI bridge could not attach to the interactive demo window.
