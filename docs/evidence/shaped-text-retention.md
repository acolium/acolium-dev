# Shaped text retention evidence

Date: 2026-10-26

Branch: `codex/product-readiness-css-js-2026-10-23`

Measurement source: `crates/acro-gpu-wgpu/benches/shaped_text_retention.rs`

## Method

The optimized Rust 1.87.0 benchmark runs on macOS with `SystemFont::load_default()` and renders the same three 65,536-byte trusted HTML workloads as the fixed-measurer display-retention benchmark: one long text node, 1,024 text nodes and one broken image with a long `alt` value. It uses a 320-pixel width and viewport heights of 120 and 20,000 CSS pixels. Each timing is the median of seven samples. Cold samples clear the shaping and fallback caches before rendering; warm samples prime the workload once and report cache-hit and miss deltas over seven renders.

The benchmark reports shaped-text table and allocation capacities, unique shaped-run and glyph capacities, fragment/command/hit counts, render-owned retained capacities, scene-owned retained capacities and cache counters. Its total timing covers `render_html` (parse/style/layout/paint), not scene replacement or memory-stat collection. `RenderOutput::memory_stats()` and `Scene::memory_stats()` count disjoint command/hit buffers; the scene shares text resources, which are counted by the render output. Their byte totals can therefore be added. The shaping cache separately reports source and glyph payload bytes, some of which share `Arc` allocations with text resources; do not add cache payload to the render-plus-scene total. All reported capacities exclude allocator metadata, uninstrumented scratch, GPU allocations and process RSS.

Command:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench \
  -p acro-gpu-wgpu --bench shaped_text_retention --locked
```

## Results

Counts and retained capacities were identical at both viewport heights. The table gives the shared counts, render-plus-scene retained bytes and cache payload; timing ranges show the two viewport-height medians for cold and warm samples.

| Workload | Shaped glyphs | Text fragments / text hit regions | Render + scene retained | Cache payload | Cold total time | Warm total time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One long text node | 53,248 | 12,288 / 12,288 | 10,034,869 B | 783 B | 16,598–16,900 µs | 15,797–16,015 µs |
| 1,024 text nodes | 53,248 | 12,288 / 12,288 | 12,015,836 B | 783 B | 11,185–11,197 µs | 11,055–11,264 µs |
| Broken image with long `alt` | 65,536 | 1 / 0 | 1,907,271 B | 1,900,544 B | 3,233–3,247 µs | 77 µs |

The long-text workloads retain 98,304 bytes of shaped-text table capacity, 288 bytes of shaped-text allocation capacity, 240 bytes of shaped-run capacity and 728 bytes of shaped-glyph capacity. Their seven cached shaped runs cover repeated short runs; 12,288 fragment slots reference those runs. The long broken-image alternative produces one shaped text record with 65,536 glyphs and 1,835,008 bytes of glyph-vector capacity. It has no independent text hit region because paint treats image fallback text as part of the atomic image target, but shaping and painting still process the fallback text. Its cache entry retains 1,900,544 bytes of counted source and glyph payload. Cache payload is bounded by the current 4 MiB cache policy; the run is below that limit.

The warm cache sharply reduces total time for the long broken-image alternative in this synthetic workload, while the ordinary-text timings remain close because parsing, layout and display construction still process the full output. These measurements characterize one macOS machine and do not establish production-page latency, a general cache speedup, GPU rendering cost, allocator/RSS usage or full-page behavior. The 64 KiB alternative-text case shows that a single atomic image target can still retain shaped glyph data proportional to its complete source. Establish the required visual/source contract and test larger values against the document budget before proposing a rendering cap or truncation.
