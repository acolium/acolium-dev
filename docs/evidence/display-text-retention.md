# Display text retention evidence

Date: 2026-10-26
Branch: `codex/product-readiness-css-js-2026-10-23`
Measurement source: `crates/acro-engine/benches/display_text_retention.rs`

## Method

The optimized Rust 1.87.0 benchmark renders three trusted synthetic HTML inputs at a 320-pixel width and viewport heights of 120 and 20,000 CSS pixels. Each result is the median of seven render samples. It reports retained layout and display-list vector capacities, source payload length/capacity, fragment and hit-record counts, content height, and pipeline timing. The workload contains one 65,536-byte text node, 1,024 text nodes totaling 65,536 bytes, or one broken image with a 65,536-byte `alt` value.

`FixedMeasurer` estimates width as half the character count times font size and does not shape text. The `shaped_glyphs=0` result is therefore an unshaped layout/paint measurement, not a native font measurement. The combined retained byte count covers layout and display-list vector capacities. It excludes DOM and style buffers, text-source storage, allocator metadata, other uninstrumented temporary buffers, GPU allocations and process RSS. `peak_instrumented_scratch_bytes` covers only the scratch buffers currently reported by `LayoutOutput`; it is not total peak memory.

Command:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench \
  -p acro-engine --bench display_text_retention --locked
```

## Results

The workload counts and retained capacities were identical at both viewport heights. Timings below show small and large viewport medians respectively; they characterize this machine and workload only.

| Workload | Text fragments | Layout capacity | Text fragment capacity | Display command capacity | Text hit capacity | Hit-test capacity | Other display capacity | Layout + display | Total time, 120 / 20,000 px |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| One long text node | 12,288 | 1,901,136 B | 1,703,936 B | 2,951,640 B | 786,432 B | 983,360 B | 16 B | 6,622,584 B | 12,152.208 / 12,300.709 µs |
| 1,024 text nodes | 12,288 | 2,170,928 B | 1,703,936 B | 3,565,440 B | 786,432 B | 1,065,200 B | 16,384 B | 7,604,384 B | 8,648.167 / 8,787.708 µs |
| Broken image with long `alt` | 1 | 1,232 B | 416 B | 1,680 B | 64 B | 320 B | 80 B | 3,376 B | 54.541 / 54.583 µs |

The long paragraph stores all source bytes, but the layout and display data add roughly 6.6 MiB of accounted vector capacity, primarily text fragments, commands, text hit regions and hit-test items. Splitting the same payload across 1,024 nodes adds box/copy bookkeeping and raises that subtotal to about 7.6 MiB. A broken image's long `alt` source creates one image fragment and no text hit region; its source remains available as an atomic image fallback.

For these inputs, viewport height does not reduce layout or hit-test work. The pipeline materializes the full text output, including content below the small viewport, while preserving page extent. This observation supports investigating more compact retained text and interaction records; it does not establish that viewport-windowed layout is safe. Any reduction must preserve scroll reachability, paint order, exact source ranges, text selection and copy. Native shaping, allocator/RSS cost, real page workloads and physical interaction were not measured.
