# Shaped text retention evidence

Date: 2026-10-26

Branch: `codex/product-readiness-css-js-2026-10-23`

Measurement source: `crates/acro-gpu-wgpu/benches/shaped_text_retention.rs`
Environment: macOS 14.7.1 arm64, Rust 1.87.0, system default sans-serif font.

## Method

The optimized Rust 1.87.0 benchmark runs on macOS with `SystemFont::load_default()` and renders two 65,536-byte trusted HTML workloads (one long text node and 1,024 text nodes), plus broken-image `alt` values of 65,536 bytes, 262,144 bytes and 1,048,576 bytes. It uses a 320-pixel width and viewport heights of 120 and 20,000 CSS pixels. Each timing is the median of seven samples. Cold samples clear the shaping and fallback caches before rendering; warm samples prime the workload once and report cache-hit and miss deltas over seven renders.

The benchmark reports shaped-text table and allocation capacities, unique shaped-run and glyph capacities, fragment/command/hit counts, render-owned retained capacities, scene-owned retained capacities and cache counters. Its total timing covers `render_html` (parse/style/layout/paint), not scene replacement or memory-stat collection. `RenderOutput::memory_stats()` and `Scene::memory_stats()` count disjoint command/hit buffers; the scene shares text resources, which are counted by the render output. Their byte totals can therefore be added. The shaping cache separately reports source and glyph payload bytes, some of which share `Arc` allocations with text resources; do not add cache payload to the render-plus-scene total. All reported capacities exclude allocator metadata, uninstrumented scratch, GPU allocations and process RSS.

Command:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench \
  -p acro-gpu-wgpu --bench shaped_text_retention --locked
```

## Results

Counts and retained capacities were identical at both viewport heights. The table gives shaped-glyph count, text fragments and text-hit regions, render-plus-scene retained bytes, cache payload, and timing ranges across the two viewport heights for cold and warm samples.

| Workload | Shaped glyphs | Text fragments / text-hit regions | Render + scene retained | Cache payload | Cold total time | Warm total time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One long text node (64 KiB) | 53,248 | 12,288 / 12,288 | 10,034,869 B | 783 B | 16,095–16,100 µs | 15,841–16,150 µs |
| 1,024 text nodes (64 KiB total) | 53,248 | 12,288 / 12,288 | 12,015,836 B | 783 B | 11,361–11,379 µs | 11,078–11,230 µs |
| Broken image `alt` (64 KiB) | 65,536 | 1 / 0 | 1,907,271 B | 1,900,544 B | 3,203–3,206 µs | 77–79 µs |
| Broken image `alt` (256 KiB) | 262,144 | 1 / 0 | 7,608,903 B | 0 B | 13,793–14,228 µs | 14,140–14,250 µs |
| Broken image `alt` (1 MiB) | 1,048,576 | 1 / 0 | 30,415,431 B | 0 B | 60,399–63,063 µs | 59,732–61,204 µs |

The long-text workloads retain 98,304 bytes of shaped-text table capacity, 288 bytes of shaped-text allocation capacity, 240 bytes of shaped-run capacity and 728 bytes of shaped-glyph capacity. Their seven cached shaped runs cover repeated short runs; 12,288 fragment slots reference those runs. Each broken-image `alt` produces one shaped text record, one text fragment and no independent text hit region because paint treats fallback text as part of the atomic image target. The glyph-vector capacities are 1,835,008 bytes (64 KiB), 7,340,032 bytes (256 KiB) and 29,360,128 bytes (1 MiB), or 28 bytes per shaped glyph in this run. The 64 KiB cache entry retains 1,900,544 bytes of counted source and glyph payload. The 256 KiB and 1 MiB sources exceed the cache's 64 KiB source-size admission limit and are rejected before shaped-payload accounting; their counted payloads would also exceed the separate 4 MiB cache limit. Thus warm samples report seven misses, zero cached runs and zero cache payload. The complete shaped runs remain owned by render text resources in each result.

The cache sharply reduces measured render time for the 64 KiB `alt` workload. For 256 KiB and 1 MiB, warm timing stays close to cold timing because the cache rejects each source above its 64 KiB admission limit and the full pipeline reshapes it. Ordinary-text timings also stay close between cache states because parsing, layout and display construction still process the full output. These measurements characterize one macOS machine and synthetic inputs; they do not establish production-page latency, a general cache speedup, GPU rendering cost, allocator/RSS usage or full-page behavior. The 1 MiB `alt` case retains about 29.4 MiB of glyph-vector capacity in one atomic image fallback. Keep the full source and interaction contract intact while investigating any memory reduction.
