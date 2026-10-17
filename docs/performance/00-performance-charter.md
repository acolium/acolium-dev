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

Author-rule matching remains a direct scan for small or dense workloads. The measured crossover and temporary-bucket behavior are documented in [style-matching evidence](../evidence/style-matching-baseline.md).

A change is not considered faster merely because it is algorithmically elegant; measure representative workloads before adopting complexity whose purpose is performance.
