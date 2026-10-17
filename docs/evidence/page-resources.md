# Page image resource ownership evidence

`acro-engine::PageResourceOwner` is the document/page owner above `acro-image`. Callers submit bytes already obtained from memory or another loader; the owner contains no URL policy, network access or thread creation.

## Bounds and ownership

| Resource | Bound | Owner / release point |
| --- | --- | --- |
| Accepted image requests | 64 per navigation; duplicate source keys reuse the first request ID | Page owner; count resets on navigation change |
| Encoded image payloads | 16 MiB per image and 32 MiB across queued plus active decode leases | RAII byte reservation; released on completion/drop, queued cancellation or owner drop |
| Concurrent decoder work | At most two outstanding decode leases, including completed-but-unpublished results | Page owner; each lease holds its permit until publish or drop |
| Decoded image payloads | 16 MiB per image and 32 MiB per immutable image collection | `ImageResourcesBuilder`; reset on navigation change |
| GPU image copies | 32 MiB of scene-referenced textures in the macOS WGPU renderer | Renderer; obsolete scene copies are evicted on scene replacement or trim |

`NavigationGeneration` combines an owner identity with a checked per-owner sequence. Enqueue rejects a generation from another page owner or an earlier navigation. Starting a new navigation marks active jobs cancelled, drops queued payloads, resets the decoded collection and rejects late completions. Decode jobs that already entered a decoder cannot be interrupted internally; their results are still discarded at publication if their generation is stale.

Jobs are leases for an external bounded executor. `take_decode_job` never issues more than two at once; the job carries encoded bytes, declared format, source and a cancellation token. Running the job produces a completion that still holds the concurrency and byte reservation until the owner publishes or the completion is dropped. Dropping an unrun job releases its lease. The repository has no worker pool or network loader, so this evidence establishes the scheduling boundary and state transitions, not actual background scheduling, throughput, cancellation latency or end-to-end fetching.

Decoded results enter the incrementally built collection only when their generation is current. The owner returns an update with intrinsic dimensions and separate layout/paint invalidation flags. `image_resources()` returns an immutable `Arc<ImageResources>` snapshot; later completions create a new snapshot while preserving existing collection-scoped IDs. External scenes can retain earlier snapshots, so the owner's current 32 MiB collection bound does not account for old snapshots retained elsewhere.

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
