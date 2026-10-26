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
| One long text node (64 KiB) | 53,248 | 12,288 / 12,288 | 10,034,765 B | 675 B | 16,136–16,244 µs | 16,243–16,473 µs |
| 1,024 text nodes (64 KiB total) | 53,248 | 12,288 / 12,288 | 12,015,732 B | 675 B | 11,522–11,528 µs | 11,338–11,380 µs |
| Broken image `alt` (64 KiB) | 65,536 | 1 / 0 | 1,645,127 B | 1,638,400 B | 3,343–3,350 µs | 78 µs |
| Broken image `alt` (256 KiB) | 262,144 | 1 / 0 | 6,560,327 B | 0 B | 14,160–14,561 µs | 14,250–14,500 µs |
| Broken image `alt` (1 MiB) | 1,048,576 | 1 / 0 | 26,221,127 B | 0 B | 59,997–60,445 µs | 59,572–60,190 µs |

The long-text workloads retain 98,304 bytes of shaped-text table capacity, 288 bytes of shaped-text allocation capacity, 240 bytes of shaped-run capacity and 624 bytes of shaped-glyph capacity. Their seven cached shaped runs cover repeated short runs; 12,288 fragment slots reference those runs. Each broken-image `alt` produces one shaped text record, one text fragment and no independent text hit region because paint treats fallback text as part of the atomic image target. `ShapedGlyph` now occupies 24 bytes on the measured target, down from 28 bytes after removing the unused vertical advance. The glyph-vector capacities are 1,572,864 bytes (64 KiB), 6,291,456 bytes (256 KiB) and 25,165,824 bytes (1 MiB), saving 262,144, 1,048,576 and 4,194,304 bytes respectively. The 64 KiB cache entry retains 1,638,400 bytes of counted source and glyph payload. The 256 KiB and 1 MiB sources exceed the cache's 64 KiB source-size admission limit and are rejected before its independent 4 MiB payload check; their source-plus-glyph estimates would also exceed that payload limit. Thus warm samples report seven misses, zero cached runs and zero cache payload. The complete shaped runs remain owned by render text resources in each result. Offsets remain in the record for positioned glyphs; the current direction model is horizontal LTR/RTL and does not implement vertical writing.

These measurements characterize one macOS machine and synthetic inputs; the before/after benchmark is not paired under a controlled comparison, so it makes no latency claim. The 24-byte record reduces glyph-vector capacity by 14.3% while retaining full source text, source clusters, horizontal advances, offsets and interaction data. The 1 MiB `alt` still retains about 24.0 MiB of glyph-vector capacity in one atomic image fallback. The change removes a public `ShapedGlyph` field, so downstream code constructing the struct may need a source update; this repository has no published compatibility promise. The measurements do not establish production-page latency, GPU rendering cost, allocator/RSS usage or full-page behavior.
