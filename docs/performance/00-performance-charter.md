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

Author-rule matching remains a direct scan for small workloads and for workloads whose unique candidate set is genuinely dense. The temporary selective index activates from rule-by-element work rather than total DOM-node count, borrows selector-key strings from the parsed rules, and deduplicates overlapping bucket candidates before deciding whether to fall back. The measured crossover, text-heavy case, duplicate-candidate case, and unmeasured allocator limits are documented in [style-matching evidence](../evidence/style-matching-baseline.md). Selector ancestry matching reuses temporary vectors across a style pass and stores no ancestry on DOM nodes; its depth benchmark and retained-capacity boundary are recorded in [selector combinator evidence](../evidence/style-selector-combinators.md). Left-aligned text stays on the existing fragment-placement path; center/right alignment shifts completed line fragments in place without allocating scratch. `ComputedStyle` was 100 bytes at the text-alignment commit; block-relative-position offsets increase it to 108 bytes on the measured arm64 target (+8 bytes per stored style). The target observation is not a cross-platform Rust layout guarantee.

Layout now consumes the Unicode line planner with per-call scratch reused across lines/runs and discarded with the layout pass. `unicode_layout.rs` measures the integrated path on synthetic Latin/CJK/bidi/combining/emoji/URL cases at 4 KiB and 64 KiB, against the same benchmark harness at the preceding whitespace-only-layout commit. The latest corrected run ranges from 255–10,849 µs/layout versus 51–4,022 µs before integration; CJK and URL workloads produce more, shorter fragments because legal Unicode breaks are now selected. The original benchmark printer converted seconds to milliseconds but labeled the values microseconds; [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md) records the 1,000× correction, with ratios and fragment counts unchanged. These measurements use a synthetic unshaped measurer and report timing and fragment counts only. They do not measure real font shaping, allocation count, retained capacities, allocator overhead, RSS or variance. Planner scratch exposes vector capacity separately in `acro-text`'s benchmark; layout scratch is bounded by input clusters/fragments for each pass and is dropped at pass end.

Min/max sizing adds four scalar/optional fields to each stored `ComputedStyle`; on the current target this increased the type from 76 to 100 bytes (+24 bytes per element). Block-level relative positioning adds two output offsets, bringing the current measured size to 108 bytes. Visible-overflow width accounting performs one additional linear scan over emitted boxes, text fragments and image fragments and allocates no scratch storage. Relative output offsets accumulate in the active block stack and are applied once as fragments are finalized; the latest synthetic depth run showed 849.354 µs at 1,024 nested relative blocks versus 843.271 µs for static blocks. This does not measure allocator/RSS effects or establish a general performance threshold. Multi-document retained-memory effects remain unmeasured.

A change is not considered faster merely because it is algorithmically elegant; measure representative workloads before adopting complexity whose purpose is performance.
