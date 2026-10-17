# Tab lifecycle memory accounting

Date: 2026-10-17

## Scope and ownership

Before this change, the repository exposed selected component capacities but had no single page snapshot or profile ledger for active/background/suspended/discarded tabs. This slice adds cold-path capacity snapshots and an `acro-profile` accounting model. It does not add browser tab ownership, memory-pressure notifications, or resource eviction.

`RenderOutput::memory_stats()` accounts DOM node/attribute buffer capacities and string payload lengths; style record capacity; layout box/text/image fragment vector capacities; text source tables and string capacities; unique shaped-text/run/glyph allocations; display-list command/link buffers; and image record, source-map lower-bound, source-key and decoded-pixel storage. A retained `Scene` contributes its independent command/link buffers. Text and image resource tables shared between layout, paint and scene are counted once from `RenderOutput`. Callers supply pending encoded bytes, page-resource-owner storage not represented by the render output (such as request tables or additional retained snapshots), and session storage separately. Text and image snapshots may allocate temporary pointer sets to deduplicate shared shaped-text or pixel-buffer allocations; call these diagnostics rather than from a render hot path.

All values are accounted CPU bytes, not allocator totals. `Box`/`Arc` headers, allocator size-class waste, hash-map bucket/control overhead, shared link-target payloads, process RSS and unreported GPU/driver allocations are excluded. The image source-map entry term is a lower-bound estimate based on entry capacity and key payload; it excludes hash bucket/control storage. Layout peak scratch is reported separately because the buffers are pass-scoped and are not retained in `RenderOutput`.

## Lifecycle policy

| State | Retained per-tab categories | Categories excluded after pressure transition |
| --- | --- | --- |
| Active | DOM, style, layout, text, display-list, scene buffers, image resources, pending encoded bytes, page-owner storage, session data | None |
| Background | Same categories as active during normal retention | Suspend the background tab first under pressure |
| Suspended | DOM and session data | Style, layout, text, display-list, scene buffers, decoded images, and pending encoded work |
| Discarded | Session metadata | DOM and all derived/page resources |

Shared font-cache CPU bytes and renderer-accounted GPU bytes are set once on the profile report, never multiplied by tab count. Renderer memory trimming currently releases CPU atlas backing, glyph entries, shaping-cache runs and loaded optional fallback-face bytes while retaining the fixed GPU atlas texture. The ledger does not invoke that trim path or enact tab transitions. Application code must drop the excluded objects and refresh global renderer/font measurements after trimming.

## Reproducible scenario

Command:

```sh
CARGO_NET_OFFLINE=true cargo run -p acro-profile --example memory_scenarios
```

The example renders `tests/fixtures/basic.html` at 800×600 with a deterministic fixed measurer, creates a retained scene, and scales the measured snapshot. On macOS 14.7.1 arm64 with Rust 1.95.0 in the default development profile, the output was:

```text
fixture_categories_bytes dom=1967 style=3360 layout=2688 text=414 display_list=2400 scene=720 decoded_images=0
fixture_lifecycle_cpu_bytes active=11549 suspended=1967 discarded=0 peak_layout_scratch_bytes=0
tabs=1 active_cpu_bytes=11549 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
tabs=10 active_cpu_bytes=115490 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
tabs=50 active_cpu_bytes=577450 shared_font_cpu_bytes=65536 renderer_gpu_accounted_bytes=8388608
```

The 64 KiB shared-font and 8 MiB renderer-GPU values are illustrative scenario inputs; the example does not instantiate the native renderer. The 1/10/50-tab values verify that page CPU accounting scales linearly for identical snapshots and shared values remain constant. They are not measurements of actual multi-tab runtime, RSS, allocator overhead, GPU driver memory, or memory-pressure eviction.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-profile -p acro-engine -p acro-image -p acro-text -p acro-layout -p acro-paint -p acro-scene -p acro-dom -p acro-style` passed after the accounting implementation.
- The profile tests cover Active→Suspended→Discarded retention, state changes/removal, and 1/10/50 tab totals with global resources counted once.
- Component tests cover DOM/style/layout/text/image/display/scene capacity snapshots and shared shaped-text de-duplication.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` did not complete: `/usr/bin/open` returned macOS LaunchServices error `-10822` (`kLSServerCommunicationErr`). Direct execution of `target/debug/examples/native_render` then logged a failed `com.apple.hiservices-xpcservice` connection and did not complete the nine-capture loop; it was interrupted. No current-head native-pixel result is claimed.
- No RSS, allocator, or real tab-lifecycle eviction measurement was performed.
