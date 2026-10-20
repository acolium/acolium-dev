# Tab lifecycle memory accounting

Date: 2026-10-17

## Scope and ownership

Before this change, the repository exposed selected component capacities but had no single page snapshot or profile ledger for active/background/suspended/discarded tabs. This slice adds cold-path capacity snapshots and an `acro-profile` accounting model. It does not add browser tab ownership, memory-pressure notifications, resource eviction, session persistence or process-level measurement.

`RenderOutput::memory_stats()` accounts DOM node/attribute buffer capacities and string payload lengths; style record capacity; layout box/text/image fragment vector capacities; text source tables and string capacities; unique shaped-text/run/glyph allocations; display-list command/link buffers; and image record, source-map lower-bound, source-key and decoded-pixel storage. A retained `Scene` contributes its independent command/link buffers. Text and image resource tables shared between layout, paint and scene are counted once from `RenderOutput`. Callers supply pending encoded bytes, page-resource-owner storage not represented by the render output (such as request tables or additional retained snapshots), and session storage separately. Text and image diagnostics may allocate temporary pointer sets to deduplicate shared shaped-text or pixel-buffer allocations; call them from cold paths rather than a render hot path.

All values are accounted CPU bytes, not allocator totals. `Box`/`Arc` headers, allocator size-class waste, hash-map bucket/control overhead, shared link-target payloads, process RSS and unreported GPU/driver allocations are excluded. The image source-map term is a lower-bound estimate based on entry capacity and logical key payload references. Historical immutable image snapshots retain separate source-index/hash-table storage, while decoded pixels and source-name `Arc<str>` payloads are shared. Summed key bytes therefore do not represent unique retained source-name allocations.

`peak_layout_scratch_bytes` is **not** total transient layout memory. It is the sum of the pass-scoped scratch vectors currently instrumented by `LayoutOutput`: active table-grid row/cell capacity, active inline-box-context capacity, pending inline-image-alignment capacity, the temporary node-preorder map and paint-order bucket offsets. Unicode/text-planning scratch, the layout event vector, block/table traversal stacks, allocator metadata and other uninstrumented temporary storage are excluded. The value is reported separately because these selected buffers are not retained by `RenderOutput`.

## Profile-level shared resources

The profile report stores shared font CPU, caller-accounted non-font renderer CPU, and renderer-accounted GPU bytes once at profile scope rather than multiplying them by tab count. `renderer_cpu_accounted_bytes` is intentionally separate from `shared_font_cpu_bytes`: callers should place measurable renderer-owned CPU storage such as atlas backing or reusable geometry/cache capacity there only when they can do so without double-counting page or font ownership. `ProfileMemoryReport::owned_cpu_bytes()` includes tab CPU, shared font CPU and supplied renderer CPU; GPU bytes remain separate.

The profile crate does not currently derive a complete renderer-CPU total automatically. The native renderer exposes several component capacities, but allocator metadata and some CPU owners are still outside a single aggregate metric. Therefore zero is a valid “not measured here” renderer-CPU input; it must not be read as proof that the renderer owns no CPU memory.

## Lifecycle policy

| State | Retained per-tab categories | Categories excluded after pressure transition |
| --- | --- | --- |
| Active | DOM, style, layout, text, display-list, scene buffers, image resources, pending encoded bytes, page-owner storage, session data | None |
| Background | Same categories as active during normal retention | Suspend the background tab first under pressure |
| Suspended | DOM and session data | Style, layout, text, display-list, scene buffers, decoded images, and pending encoded work |
| Discarded | Session metadata | DOM and all derived/page resources |

Renderer memory trimming currently releases CPU atlas backing, glyph entries, shaping-cache runs and loaded optional fallback-face bytes while retaining the fixed GPU atlas texture. The ledger does not invoke trim or enact transitions. Application code must actually cancel/drop page work and derived objects, release renderer resources as policy requires, and refresh global renderer/font measurements after trimming. Until that wiring exists, a lifecycle-state change proves ledger arithmetic only—not reclaimed memory.

## Reproducible scenario

Command:

```sh
CARGO_NET_OFFLINE=true cargo run -p acro-profile --example memory_scenarios
```

At the implementation head before the renderer-CPU follow-up, the fixed fixture recorded:

```text
fixture_categories_bytes dom=1967 style=3360 layout=2688 text=414 display_list=2400 scene=720 decoded_images=0
fixture_lifecycle_cpu_bytes active=11549 suspended=1967 discarded=0 peak_layout_scratch_bytes=0
tabs=1 active_cpu_bytes=11549 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
tabs=10 active_cpu_bytes=115490 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
tabs=50 active_cpu_bytes=577450 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
```

The fixture happens not to exercise any of the currently instrumented table/inline scratch buffers, hence the zero selected-scratch value; it does **not** mean layout used no temporary memory. The 64 KiB shared-font and 8 MiB renderer-GPU values are illustrative scenario inputs; the example does not instantiate the native renderer. The 1/10/50-tab values verify that page CPU accounting scales linearly for identical snapshots and shared values remain constant. They are not measurements of actual multi-tab runtime, RSS, allocator overhead, GPU driver memory, memory-pressure eviction or tab restoration.

Reviewer follow-up commits `5a43c97e3de61028c5b2097f25005bed0a4d98c0` and `0d7035ad8faba1d3ccc4bf05a541bb64fc4f1342` add the separate renderer-CPU field. The example now supplies `renderer_cpu_accounted_bytes=0` because it still does not instantiate or measure the native renderer; its tab/font/GPU inputs are otherwise unchanged. Those reviewer commits were source-reviewed but were not executed in the reviewer environment, so the historical output above is not relabeled as final-head execution evidence.

## Verification history

- `CARGO_NET_OFFLINE=true cargo test -p acro-profile -p acro-engine -p acro-image -p acro-text -p acro-layout -p acro-paint -p acro-scene -p acro-dom -p acro-style` passed at the implementation head recorded by the author.
- Profile tests cover Active→Suspended→Discarded retention arithmetic, state changes/removal, and 1/10/50 tab totals with global resources counted once. All three profile tests passed in `check-local.sh` on merged `main` at `774aab3`; the all-target workspace check also compiled the memory-scenarios example. The historical printed scenario was not rerun, so its numbers remain illustrative inputs rather than final-head runtime evidence.
- Component tests cover DOM/style/layout/text/image/display/scene capacity snapshots and shared shaped-text de-duplication.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` did not complete for the PR #10 work: `/usr/bin/open` returned LaunchServices error `-10822`; direct execution then logged a failed HIServices connection and did not finish the nine-capture loop. No current-head native-pixel result is claimed.
- No RSS, allocator, real tab-lifecycle eviction or process-level release measurement was performed.

Historical implementation-head test results are not silently promoted to later reviewer commits. The final handover records the exact local gate required before merge.
