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
Major data-structure, invalidation, scene, text, cache, networking, parser-state and tab-lifecycle changes should record before/after wall time, allocation/retained-memory observations, representative workload, and hardware/OS when local runtime measurement is available.

Author-rule matching remains a direct scan for small workloads and for workloads whose unique candidate set is genuinely dense. The temporary selective index activates from rule-by-element work rather than total DOM-node count, borrows selector-key strings from parsed rules, and deduplicates overlapping bucket candidates before deciding whether to fall back. Selector ancestry matching reuses temporary vectors across a style pass and stores no ancestry on DOM nodes; existing evidence records the synthetic crossover/depth boundaries. Allocator/peak-memory effects remain separately unmeasured.

`ComputedStyle` target-size observations must stay target-specific: min/max fields raised the measured arm64 record to 100 bytes, relative-position offsets to 108, solid-border state to 132, and later width-percentage/explicit-auto state to 140. `vertical-align` fit existing padding at the measured commit. These are not cross-platform Rust layout guarantees and do not include the `StyleTree` vector header or allocator overhead.

Layout consumes the Unicode line planner with reusable pass scratch and uses pass-scoped inline/table vectors for the newer formatting slices. `unicode_layout.rs`, `inline_formatting.rs` and `table_layout.rs` are synthetic measurements with deterministic measurers. They do not measure real system shaping, allocation count, allocator metadata, RSS or broad site behavior. The inline-formatting paired workload added box fragments and reported 512 bytes across the two newly instrumented inline scratch buffers with a 1.79% timing increase in that one run; treat that as workload evidence, not a universal regression coefficient.

The current layout memory diagnostic reports retained output-fragment vector capacity separately from a **selected** transient-scratch value. `peak_layout_scratch_bytes` currently sums table-grid, inline-box-context and inline-image-alignment vector buffers only. It excludes `LayoutTextScratch`/line-planner buffers, the layout event vector, block/table traversal stacks, allocator metadata and other temporary state. Never label that field “total peak layout memory.” Complete transient instrumentation should be added only if it can stay cold-path and low-overhead.

Min/max sizing, relative output offsets, visible-overflow scanning and definite width percentages retain the previously documented bounded behavior. Percentage resolution adds no scratch allocation. The current inline formatter has a known correctness/performance boundary that should be resolved before optimizing it further: non-replaced inline right margin/padding/border is appended when the wrapper closes rather than reserved by the preceding text planner, so a closing edge can overflow a line after content was selected. Fix semantic line fitting first, then benchmark; do not optimize around the wrong geometry.

Structured HTML table layout builds sparse row/cell placements and represents a cell span as one interval rather than a dense per-column array. `colspan` is capped at 1,000 and peak active row/cell vector capacity is instrumented. `table_layout.rs` covers ordinary and span-heavy synthetic inputs. This does not measure intrinsic table sizing, real shaping, allocator calls, RSS or broad sites. `rowspan` remains unimplemented.

`acro-engine::PageResourceOwner` caps one navigation at 64 accepted image requests, 32 MiB of queued plus in-flight encoded bytes, and two decode leases. Each image retains the decoder's per-image/dimension/decoded bounds and the current immutable collection retains a 32 MiB aggregate decoded-pixel limit. These are payload bounds, not heap estimates. Request keys/maps, allocator metadata, old snapshots and renderer GPU copies are separate owners. Immutable snapshot publication shares decoded pixel `Arc`s, but currently clones the source-name index/key map; a history of retained snapshots can therefore duplicate bounded metadata even when pixels are shared. Measure that history before claiming publication is allocation-free or negligible.

`acro-profile` reports retained Rust capacities/payloads across page and profile scopes. Its policy keeps every page category while active/background, retains DOM plus session data while suspended, and retains session metadata only after discard. Shared font CPU and renderer-accounted GPU bytes are added once. The recorded basic-fixture scenario reports 11,549 page CPU bytes for one active tab, 115,490 for ten and 577,450 for fifty, with illustrative shared 64 KiB font and 8 MiB GPU values constant. These are structural accounting results, not actual multi-tab runtime, allocator/RSS, driver-memory or eviction measurements. Changing a ledger state does not free memory by itself; browser/application code must enact cancellation/drop/trim and refresh measurements.

The HTML active-formatting list is another performance-hardening target. The three-equivalent-entry Noah's Ark rule caps one duplication class, but distinct entries can accumulate within a marker scope; insertion scans that scope and attribute-equivalence work depends on attribute sets. Add an adversarial benchmark/capacity corpus before broadening the algorithm substantially, and prefer an optimization only when it preserves parser semantics and does not add unbounded permanent per-node state.

A change is not considered faster merely because it is algorithmically elegant. Correctness and ownership bounds come first; measure representative workloads before adopting complexity whose purpose is performance.
