# Performance and memory charter

Acrolium treats speed and memory usage as product features.

## Baseline rules
- No unbounded cache without an eviction/ownership policy.
- No hidden per-frame allocation in renderer hot paths when reuse is practical.
- Prefer IDs + contiguous vectors over reference-counted graph nodes in high-cardinality structures.
- Background tabs must have explicit suspension and cache-trimming paths.
- Parse/style/layout/paint stages expose counts and timing hooks without requiring logging allocations.
- Large buffers should be reusable and capacity growth should be observable.

## Measurement gates
Major data-structure, invalidation, scene, text, cache, networking, and tab-lifecycle changes should record before/after wall time, allocation/retained-memory observations, representative workload, and hardware/OS when local runtime measurement is available.

Author-rule matching remains a direct scan for small workloads and for workloads whose unique candidate set is genuinely dense. The temporary selective index activates from rule-by-element work rather than total DOM-node count, borrows selector-key strings from the parsed rules, and deduplicates overlapping bucket candidates before deciding whether to fall back. The measured crossover, text-heavy case, duplicate-candidate case, and unmeasured allocator limits are documented in [style-matching evidence](../evidence/style-matching-baseline.md).

The Unicode line planner is currently a platform-neutral, unconsumed helper rather than a layout hot path. The convenience call sorts cluster metrics and allocates compact prefix-width, cluster-boundary and output vectors; line-break opportunities are streamed. Caller-owned `TextLinePlanScratch` can reuse those buffers within a layout pass and reports retained vector-buffer capacity. The local benchmark records synthetic Latin/CJK/bidi/combining/emoji/URL cases and same-host before/after timings; it does not measure allocation counts, allocator overhead, RSS or font shaping. Use the scratch API only with an explicit short-lived owner and trim or drop it after large inputs.

A change is not considered faster merely because it is algorithmically elegant; measure representative workloads before adopting complexity whose purpose is performance.
