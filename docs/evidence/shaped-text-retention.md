# Shaped text retention evidence

Date: 2026-10-26

Branch: `codex/product-readiness-css-js-2026-10-23`

Measurement source: `crates/acro-gpu-wgpu/benches/shaped_text_retention.rs`
Environment: macOS 14.7.1 arm64, Rust 1.87.0, system default sans-serif font.

## Method

The optimized Rust 1.87.0 benchmark runs on macOS with `SystemFont::load_default()` and renders two 65,536-byte trusted HTML workloads (one long text node and 1,024 text nodes), plus broken-image `alt` values of 65,536 bytes, 262,144 bytes and 1,048,576 bytes. It uses a 320-pixel width and viewport heights of 120 and 20,000 CSS pixels. Each routine timing is the median of seven samples. Setting `ACRO_SHAPED_TEXT_INCLUDE_NEAR_LIMIT_ALT=1` adds a broken-image `alt` with 8,386,560 bytes, uses three samples per mode, and asserts that the full source is retained while total DOM string payload remains within 2,048 bytes of the 8 MiB limit. Cold samples clear the shaping and fallback caches before rendering; warm samples prime the workload once and report cache-hit and miss deltas over the workload's sample count.

The benchmark reports shaped-text table and allocation capacities, unique shaped-run and glyph capacities, fragment/command/hit counts, render-owned retained capacities, scene-owned retained capacities and cache counters. Its total timing covers `render_html` (parse/style/layout/paint), not scene replacement or memory-stat collection. `RenderOutput::memory_stats()` and `Scene::memory_stats()` count disjoint command/hit buffers; the scene shares text resources, which are counted by the render output. Their byte totals can therefore be added. The shaping cache separately reports source and glyph payload bytes, some of which share `Arc` allocations with text resources; do not add cache payload to the render-plus-scene total. All reported capacities exclude allocator metadata, uninstrumented scratch, GPU allocations and process RSS.

Command:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench \
  -p acro-gpu-wgpu --bench shaped_text_retention --locked
```

The opt-in run was also executed directly under native macOS resource reporting, without the Cargo wrapper:

```sh
/usr/bin/time -l env ACRO_SHAPED_TEXT_INCLUDE_NEAR_LIMIT_ALT=1 \
  ./target/release/deps/shaped_text_retention-478e0940aee0881f
```

Cargo-generated executable names include a build-specific suffix; the command above records the executable used for this measurement.

## Results

Counts and retained capacities were identical at both viewport heights. The table gives DOM string payload, shaped-glyph count, text fragments and text-hit regions, glyph-vector capacity, render-plus-scene retained bytes, cache payload, and timing ranges across the two viewport heights for cold and warm samples.

| Workload | DOM string payload | Shaped glyphs | Text fragments / text-hit regions | Glyph-vector capacity | Render + scene retained | Cache payload | Cold total time | Warm total time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| One long text node (64 KiB) | 65,553 B | 53,248 | 12,288 / 12,288 | 624 B | 10,034,765 B | 675 B | 16,425–16,678 µs | 16,186–16,476 µs |
| 1,024 text nodes (64 KiB total) | 66,576 B | 53,248 | 12,288 / 12,288 | 624 B | 12,015,732 B | 675 B | 11,483–11,500 µs | 11,148–11,256 µs |
| Broken image `alt` (64 KiB) | 65,571 B | 65,536 | 1 / 0 | 1,572,864 B | 1,645,127 B | 1,638,400 B | 3,235–3,237 µs | 76–78 µs |
| Broken image `alt` (256 KiB) | 262,179 B | 262,144 | 1 / 0 | 6,291,456 B | 6,560,327 B | 0 B | 13,871–14,509 µs | 14,267–14,300 µs |
| Broken image `alt` (1 MiB) | 1,048,611 B | 1,048,576 | 1 / 0 | 25,165,824 B | 26,221,127 B | 0 B | 60,181–61,101 µs | 60,637–61,345 µs |
| Broken image `alt` near DOM limit (8 MiB) | 8,386,595 B | 8,386,560 | 1 / 0 | 201,277,440 B | 209,670,727 B | 0 B | 558,774–561,160 µs | 562,882–574,367 µs |

The long-text workloads retain 98,304 bytes of shaped-text table capacity, 288 bytes of shaped-text allocation capacity, 240 bytes of shaped-run capacity and 624 bytes of shaped-glyph capacity. Their seven cached shaped runs cover repeated short runs; 12,288 fragment slots reference those runs. Each broken-image `alt` produces one shaped text record, one text fragment and no independent text hit region because paint treats fallback text as part of the atomic image target. `ShapedGlyph` occupies 24 bytes on the measured target, down from 28 bytes after removing the unused vertical advance. The glyph-vector capacities for the 64 KiB, 256 KiB, 1 MiB and near-limit alternatives are 1,572,864, 6,291,456, 25,165,824 and 201,277,440 bytes respectively. The near-limit source reaches the full 8,386,560 bytes in shaped resources; its DOM payload is 8,386,595 bytes, 2,013 bytes under the 8 MiB aggregate limit. The 64 KiB cache entry retains 1,638,400 bytes of counted source and glyph payload. Larger sources exceed the cache's 64 KiB source-size admission limit and are rejected before its independent 4 MiB payload check; their source-plus-glyph estimates also exceed that payload limit, so warm samples report misses, zero cached runs and zero cache payload. The complete shaped runs remain owned by render text resources in each result. Offsets remain in the record for positioned glyphs; the current direction model is horizontal LTR/RTL and does not implement vertical writing.

With the opt-in workload enabled, a direct run of the benchmark executable under `/usr/bin/time -l` reported a maximum resident set size of 657,326,080 bytes. That figure covers the whole benchmark process across routine and near-limit workloads and is not attributable to one render; it is an environment-specific process observation, not a per-document memory bound. The near-limit workload therefore remains opt-in so routine benchmark runs retain their existing size and duration.

These measurements characterize one macOS machine and synthetic inputs; the before/after benchmark is not paired under a controlled comparison, so it makes no latency claim. The 24-byte record reduces glyph-vector capacity by 14.3% while retaining full source text, source clusters, horizontal advances, offsets and interaction data. The 1 MiB `alt` retains about 24.0 MiB of glyph-vector capacity, and a single near-limit `alt` retains about 192.0 MiB. The change removes a public `ShapedGlyph` field, so downstream code constructing the struct may need a source update; this repository has no published compatibility promise. These measurements do not establish production-page latency, GPU rendering cost, per-render peak allocator use or full-page behavior.
