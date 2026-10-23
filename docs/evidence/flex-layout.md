# First single-line Flexbox layout evidence

## Implemented subset

The bounded subset supports one-line row containers with definite height and direct block or replaced-element items with definite main sizes. `justify-content` supports `start`/`flex-start`, `center`, `end`/`flex-end` and `space-between`; `align-items` supports the same start/center/end choices and default `stretch`. Items stay in document order and retain the existing block, image and text fragments consumed by paint and hit testing.

Negative main-axis free space keeps items at the start and overflows; there is no shrinking. Unsupported direct text items, tables/lists/line breaks, positioned or margined items, indefinite container height and auto-width block items fall back to normal block flow. Wrapping, columns, flex factors, gaps and complete intrinsic sizing remain unsupported. This is not full Flexbox conformance.

## Deterministic evidence

`CARGO_NET_OFFLINE=true cargo test --locked -p acro-style -p acro-layout` passed **43 style tests and 86 layout tests**. `CARGO_NET_OFFLINE=true cargo test --locked -p acro-scene flex_positioned_links_remain_clickable_in_their_painted_locations` passed; it checks both positioned link labels hit their `/first` and `/second` targets with the pointer cursor. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed after the expected trace was updated. The native renderer smoke passed all nine frames after the explained basic-fixture change was visually reviewed and its expected baseline was updated.

The fixture adds two flex-positioned links, `First` and `Second`. The 1600×1200 native capture comparison with the previous baseline reports `different`, as expected: **9,129/1,920,000 pixels changed (0.4755%)**, MAE **0.5842**, SSIM **0.988255**, and edge F1 **0.7347**. The changed regions are limited to the new link row and the existing following text shifted down by 36 CSS pixels. The comparison images were used for visual review; the checked-in evidence keeps these compact metrics and the canonical render baselines.

## Synthetic layout cost

Command: `CARGO_NET_OFFLINE=true cargo bench --locked -p acro-layout --bench flex_layout`.

Target: macOS 14.7.1 (23H222), Apple M1 Pro, arm64, Rust 1.95.0. The benchmark compares otherwise identical fixed-size child fixtures with block stacking and the new flex path in the same optimized build. Seven-sample median layout time, after two warmups:

| Direct items | Block flow (µs) | Flex row (µs) | Flex item capacity |
| ---: | ---: | ---: | ---: |
| 8 | 1.356 | 1.737 | 256 bytes |
| 32 | 3.109 | 4.364 | 1,024 bytes |
| 128 | 9.375 | 13.687 | 4,096 bytes |

This characterization shows additional work for the flex path, about 28–46% in this small synthetic workload. It is not a before/after optimization result or a broad page-performance claim. The counted flex-item buffer capacity is 32 bytes per item in these cases; allocator metadata and other pass scratch are excluded.

Adding `display`, `justify-content` and `align-items` raises `ComputedStyle` from 140 to 144 bytes on this target, or four inline bytes per styled node. This measurement is target-specific and excludes the `StyleTree` vector header and allocator overhead.

## Limits

Renderer pixels establish this fixture's native rendering on this macOS host. The scene test exercises deterministic link hit targets and cursor state; it does not establish a physical mouse/touchpad click. Live pointer/key/clipboard delivery remains unobserved because the UI bridge could not attach to the interactive demo window.
