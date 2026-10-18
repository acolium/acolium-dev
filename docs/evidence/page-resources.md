# Page image resource ownership evidence

`acro-engine::PageResourceOwner` is the document/page owner above `acro-image`. Callers submit bytes already obtained from memory or another loader; the owner contains no URL policy, network access, worker pool or thread creation.

## Bounds and ownership

| Resource | Bound | Owner / release point |
| --- | --- | --- |
| Accepted image requests | 64 per navigation; duplicate source keys reuse the first request ID | Page owner; count resets on navigation change |
| Encoded image payloads | 16 MiB per image and 32 MiB across queued plus active decode leases | RAII byte reservation; released on completion/drop, queued cancellation or owner drop |
| Concurrent decoder work | At most two outstanding decode leases, including completed-but-unpublished results | Page owner; each lease holds its permit until publish or drop |
| Decoded image payloads | 16 MiB per image and 32 MiB per current immutable image collection | `ImageResourcesBuilder`; current builder resets on navigation change |
| GPU image copies | 32 MiB of scene-referenced textures in the macOS WGPU renderer | Renderer; obsolete scene copies are evicted on scene replacement or trim |

`NavigationGeneration` combines an owner identity with a checked per-owner sequence. Enqueue rejects a generation from another page owner or an earlier navigation. Starting a new navigation marks active jobs cancelled, drops queued payloads, resets the decoded collection and rejects late completions. Decode jobs that already entered a decoder cannot be interrupted internally; their results are still discarded at publication if their generation is stale. Active stale jobs continue to hold their shared owner byte/lease reservation until the external worker drops or publishes them, so navigation cannot evade the encoded-byte/concurrency bound.

Jobs are leases for an external bounded executor. `take_decode_job` never issues more than two at once; the job carries encoded bytes, declared format, source and a cancellation token. Running the job produces a completion that still holds the concurrency and byte reservation until the owner publishes or the completion is dropped. Dropping an unrun job releases its lease. The repository has no production executor or network loader, so this evidence establishes the handoff/state transitions, not actual background scheduling, throughput, cancellation latency or end-to-end fetching.

Decoded results enter the incrementally built collection only when their generation is current. The owner returns an update with intrinsic dimensions and separate layout/paint invalidation flags. `image_resources()` returns an immutable `Arc<ImageResources>` snapshot; later completions create a new snapshot while preserving existing collection-scoped IDs.

Snapshot storage has two different sharing properties that matter for memory claims. Existing decoded pixel buffers and source-name `Arc<str>` payloads are shared when a new snapshot is published, so publication does not intentionally duplicate image RGBA payloads or source-name bytes. Each immutable snapshot still clones its bounded source index and hash-table storage, while the key payloads point to the shared strings. Scenes retaining historical snapshots can therefore retain duplicate index/table metadata, but not a separate copy of each source name. The 64-resource navigation cap bounds each index's entry count, but old snapshots retained elsewhere are separate owners and are not covered by the current snapshot's 32 MiB decoded-pixel bound. Capacity accounting does not include allocator-exact hash-table overhead; summed source-name byte counters represent logical references, not unique retained payload.

The GPU backend remains the owner of texture copies. It keeps only resources used by the current scene, counts their decoded-byte-sized texture allocation and enforces its separate 32 MiB image-texture cap. CPU decoded bytes and renderer-accounted GPU bytes are distinct; neither includes allocator, driver or process RSS costs.

## Deterministic tests

`resources::tests` in `crates/acro-engine/src/resources.rs` verifies:

- the two-lease concurrency cap and release of encoded reservations when jobs are dropped;
- rejection at the aggregate encoded-byte bound and release of queued bytes on navigation change;
- generation cancellation, stale completion rejection and distinct owner identity;
- immutable snapshots with stable existing image IDs and decoded intrinsic dimensions;
- failed-format publication invalidates paint but not layout;
- dropping the page owner signals cancellation to outstanding jobs.

`decoded_images_publish_immutable_snapshots_with_stable_collection_ids` in `crates/acro-image/src/lib.rs` separately pins the incremental builder contract. Tests decode the checked-in 32×16 JPEG fixture and synthetic PNG data; no external resource or network is used.

## Review limits

A failed decode remains a resolved request for the current navigation rather than an automatic retry policy, and repeated enqueue/drop cycles can consume the per-navigation accepted-request count. Both behaviors remain bounded and deterministic, but retry semantics should be designed together with the future loader rather than inferred from this ownership substrate. Multi-navigation allocator/RSS effects and historical-snapshot retention need process-level measurement once real page/resource lifetimes exist.
