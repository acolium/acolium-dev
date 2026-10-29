# Single-page memory and latency ownership

Date: 2026-10-29

Source snapshot: `26b50738` on `codex/product-readiness-css-js-2026-10-23`

## Scope

The current native path is the opt-in macOS `interactive_demo`: one window,
two compiled-in fixture routes, and a bounded static HTTPS path. External page
scripts are inert. The repository does not yet provide live multi-tab,
multi-window, frame, or background-tab lifecycle behavior. The `acro-profile`
tab ledger and generated tab scenarios are accounting and fixtures, not a
multi-tab runtime. See [the macOS implementation contract](../platform/macos.md)
and [tab lifecycle memory accounting](tab-lifecycle-memory.md).

## Existing measurements and ownership

| Source | What the value describes | Known omissions and verification path |
| --- | --- | --- |
| [`PageWorker`](../../crates/acro-browser/src/page_worker.rs) and [`BrowserTaskQueue`](../../crates/acro-browser/src/task_queue.rs) | A 2 MiB configured worker stack reservation, two fixed 64-slot task queues, a 64-slot dispatch-result channel, and task exit outcomes. | Stack reservation is not committed memory. Queue capacity is not total worker memory. No live stack, runtime heap, task-queue byte, or snapshot timing counter exists. Verify queue and worker behavior with `cargo test -p acro-browser --lib`. |
| [`LatestDocumentSnapshot`](../../crates/acro-browser/src/document_snapshot.rs) | Generation/revision checks, default admission limits of 65,536 nodes, 65,536 attributes, and 8 MiB aggregate string payload, one in-flight capture reservation, and a latest-only pending snapshot. Capture clones `Document` outside the mailbox lock; replacing a pending snapshot drops the old value after releasing the lock. | Those are logical limits, not allocated bytes. Clone count, duration, allocation peak, and duplicated bytes are not recorded. `DomMemoryStats` is a capacity/payload estimate, not allocator or process memory. Snapshot behavior is covered by `cargo test -p acro-browser --lib`. |
| [`RenderOutput`](../../crates/acro-engine/src/lib.rs) | `PipelineMetrics` records parse/style/layout/paint elapsed nanoseconds and output counts. `RenderOutputMemoryStats` reports selected retained CPU capacities/payloads plus selected peak layout scratch. Shared text and image resources are counted at their owner. | Phase timings omit task queueing, native input delivery, compositor/present completion, and process scheduling. Memory omits allocator metadata, uninstrumented scratch, process footprint, and GPU/driver allocations. Scratch is a selected subset, not total peak memory. Shared-allocation deduplication may allocate temporary pointer sets, so call memory diagnostics on a cold path. Verify with `cargo test -p acro-engine --lib` and the engine retention benches. |
| [`ProfileMemoryLedger`](../../crates/acro-profile/src/lib.rs) | Caller-supplied per-tab categories and profile-wide font/renderer inputs, folded according to an accounting lifecycle label. | It is not connected to live tab ownership, pressure policy, renderer trimming, or resource release. Its `1/10/50` example is synthetic and does not measure tabs or OS memory. See [`memory_scenarios.rs`](../../crates/acro-profile/examples/memory_scenarios.rs) and [`tab-lifecycle-memory.md`](tab-lifecycle-memory.md). |
| [`WgpuFrameMetrics`](../../crates/acro-gpu-wgpu/src/macos.rs) | Last-frame CPU timings, scene/resource counts, atlas and image accounting, reusable buffer capacities, frame-target bytes, and opacity-target preflight requirements. `gpu_capacity_bytes` sums selected API buffer sizes and texture payload estimates. | These values are renderer-owned estimates, not measured driver allocation or physical GPU bytes. Frame capture adds a transient readback buffer and retains a CPU pixel payload until taken; neither is in `gpu_capacity_bytes`. At this source snapshot opacity target bytes are preflight requirements; opacity groups are not composited into retained targets. Verify renderer behavior with `cargo test -p acro-gpu-wgpu --lib` and `scripts/native-render-smoke.sh`. |
| macOS process memory | [`sample_macos_process_tree.py`](../../scripts/sample_macos_process_tree.py) invokes `/usr/bin/footprint` for one explicitly selected root PID and its target children, then records per-process physical footprint plus separately labeled `ps` RSS and virtual size. It checks the root executable name against both tools and samples the root again with `vmmap` as a separate physical-footprint observation. | This is an opt-in external sampler; it adds no browser polling. Failure of the required footprint or root-identity checks produces `status: unavailable` and `value: null`; processes that exit before the `ps` read keep null resident/virtual fields. `vmmap` is a root-only cross-check and may be unavailable while the primary tree sample remains available. The harness does not observe memory-pressure notifications or account for all GPU/driver allocations. The platform meanings and safe comparison rules are in [the measurement methodology](../performance/01-multitab-memory-and-latency-methodology.md). `scripts/native-render-smoke.sh` validates renderer traces and pixels; it is not a process-footprint sampler. |

## Measurement boundary

The existing demo exposes event, redraw, and rebuild diagnostics, while the
engine and renderer expose selected phase timings. They do not currently
produce an end-to-end per-interaction input-to-present distribution. The
renderer smoke exercises deterministic scenes and native pixels, not a
measured interactive page workload. Existing synthetic retention and profile
examples remain useful for owned-capacity bounds, but they do not establish
production-page memory, multi-tab scaling, OS reclamation, or latency gains.

This macOS host has `/usr/bin/footprint` and `/usr/bin/vmmap`. The sampler's
end-to-end smoke against a temporary two-process Python tree returned an
available 13,552,448-byte process-tree footprint, two per-process rows, and a
root `vmmap` observation. The child retained its own footprint and `ps` row;
the sampler intentionally does not run `vmmap` for child processes. A separate
sandboxed `footprint` attempt against a task-owned process returned status 66
with `Operation not permitted`; the same read outside the command sandbox
succeeded. These checks validate the local tool interface and missing-
permission behavior, not Acrolium runtime memory or measurement stability.

For a single-page baseline, use the compiled-in fixture route first to avoid
network variance, then a controlled HTTPS fixture only if the same-page
resource path is under study. Record the source commit, build and machine
configuration, run IDs, idle/load/interaction/reload checkpoints, and raw
samples. Use at least five independent cold and warm runs; collect enough
individual interactions for tail percentiles. Keep CPU-owned capacities,
renderer API sizes, OS physical footprint, resident size, and virtual size as
separate fields. Do not infer a reclaimed-byte total from ledger changes or
sum resident sizes as private memory.

This note is an ownership inventory and describes one external OS sampler. It
adds no runtime probes and makes no Acrolium performance or memory-reclamation
claim.
