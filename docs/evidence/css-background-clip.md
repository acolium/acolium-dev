# CSS `background-clip` evidence

## Supported behavior

Acrolium implements the non-inherited-by-default CSS Backgrounds and Borders Level 3 `background-clip` values `border-box`, `padding-box` and `content-box` for solid background colors. The initial value is `border-box`; exact case-insensitive `initial` and `unset` resolve to that value, while explicit `inherit` uses the parent's computed clip. The parser accepts one keyword and ignores unsupported values and multi-value lists. `revert`, background images, gradients and shorthand parsing remain outside this slice.

The painter clips rounded fills to the selected box edge while leaving border painting, hit geometry and the root/canvas background path unchanged. The root element's `background-clip` has no effect, as required by [CSS Backgrounds and Borders Level 3, section 2.7](https://www.w3.org/TR/css-backgrounds-3/#the-background-clip). Wrapped inline content-box fills apply horizontal padding only at fragment edges that carry the corresponding inline decoration edge.

## Deterministic coverage

- Style tests cover all supported keywords, default non-inheritance, explicit and nested parent-computed inheritance, source order, `!important`, independent `initial`/`unset` resets, invalid-value fallback and finite inset saturation.
- Layout tests cover border/padding/content edge selection, sparse content-padding storage, retained-capacity accounting and wrapped inline fragment edges.
- Paint tests cover alpha and rounded fills, `initial`/`unset` reaching border-box geometry, explicit inheritance reaching child content-box fills, unchanged border/hit geometry and the root canvas exception.
- `basic.html` and `author-css.html` exercise non-default computed styles. Render trace snapshots were regenerated for `basic`, `flex-gap-percent` and `textarea` because their debug output includes the new default style and box-fragment fields.

## Native pixels

The author-CSS frame uses `content-box` on its rounded translucent panel. The expected visible change is the background stopping at the content edge. The native smoke passed all nine baselines after updating this frame; a subsequent verification run matched all nine and left tracked captures unchanged.

The before image is [`before-author-css-500x520.png`](native-render/css-background-clip-diff/before-author-css-500x520.png), and the after image is [`author-css-500x520.png`](native-render/author-css-500x520.png). The full machine-readable report and visual artifacts are in [`css-background-clip-diff/`](native-render/css-background-clip-diff/).

The comparator decision is `different`, as expected for this behavior change. At 1000×1040 pixels, with strict size matching, white alpha compositing, no resizing and a per-channel difference threshold of 3, 26,544 pixels changed (2.552308%), MAE was 0.689123, SSIM was 0.993993, edge F1 was 0.976100, and changed-edge ratio was 0.272308%. The primary changed region was `[34,228,706,344]` in pixel coordinates; two changed-edge regions were reported. Object-like coordinates in the report are connected visual components, not semantic detections.

The native pixel capture validates rendering only. It does not establish native pointer, keyboard, clipboard or touchpad acceptance. Windows and Linux were not tested.

## Memory observation

On Apple arm64 with Rust 1.87.0, `ComputedStyle` remained 300 bytes and `BoxFragment` measured 120 bytes versus the recorded 116-byte before measurement. The inline style enum fit existing padding; the optional sparse-padding index adds four bytes per box-fragment capacity entry. Each `[f32; 4]` inset entry is 16 bytes. `LayoutMemoryStats` includes the sparse vector's retained capacity; vector spare capacity beyond that report and allocator metadata are not inferred from the one-entry test. These are target-specific record observations, not cross-platform ABI or process-RSS measurements.

## Layout benchmark

`crates/acro-layout/benches/background_clip.rs` compares 256 and 2,048 colored padded boxes with default `border-box` and `content-box`. Parsing and style computation happen before the timed layout loop. The parent commit does not recognize `background-clip`, so its content-box workload has the same box tree and layout styles as the border-box workload; this isolates layout cost from parsing and cascade. The command is `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-layout --bench background_clip --locked`.

An initial implementation added a second pass over all box fragments. The benchmark showed avoidable work, so padding assignment was folded into the existing border-radius pass. On macOS 14.7.1 arm64 with Rust 1.87.0, the final implementation's three runs measured (microseconds per layout): 256 boxes, border/content `27.044/27.981`, `27.894/27.772`, `27.710/27.549`; 2,048 boxes, border/content `205.922/206.824`, `206.351/210.964`, `202.491/210.890`. Two stable parent runs measured `26.531/27.168` and `28.146/27.038` at 256 boxes, then `206.893/204.939` and `205.182/209.427` at 2,048. One of three parent runs was substantially noisy at `27.545/87.244` and `751.662/309.520`. The spread is too large for a reliable latency estimate; these synthetic runs make no general performance claim. The final path reuses the existing box-fragment traversal, while the sparse content-padding vector still allocates only for painted content-box backgrounds.
