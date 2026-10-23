# System overview

Acrolium grows one permanent rendering pipeline instead of replacing prototypes:

`bytes → HTML tokenizer/tree builder → DOM → computed style → layout fragments → display list → retained scene → GPU backend → surface`

Browser application state (tabs, history, bookmarks, navigation) sits above the document engine. Platform window/event integration and GPU backends sit below it. Text shaping, images, networking, JavaScript/Web APIs, accessibility, storage, and devtools attach through narrow contracts rather than cross-layer knowledge.

`acro-profile` provides a deterministic memory-accounting ledger for page lifecycle states. It consumes caller-measured per-tab resource snapshots and keeps shared font CPU, caller-accounted non-font renderer CPU, and renderer-accounted GPU bytes at profile scope. It does not own browser tabs or perform suspension/eviction; the application layer remains responsible for dropping the resources represented by a lifecycle transition. A zero renderer-CPU input means “not measured here,” not “the renderer owns no CPU memory.”

## Architectural rules

1. Engine crates must be platform-independent and deterministic.
2. DOM identity uses compact stable IDs rather than pointer graphs.
3. Style/layout/paint outputs are disposable derived data; the DOM remains authoritative.
4. Invalidation is explicit and becomes incremental over time; public contracts must not require full-tree recomputation.
5. Display lists contain semantic paint commands, not backend-specific GPU objects.
6. GPU resources are owned below the scene boundary and caches are bounded.
7. Browser chrome uses the same low-level graphics/platform substrate but not the web DOM.
8. macOS is the first verified backend. Windows/Linux implementations must satisfy the same contracts but are marked unverified until run there.

## Current vertical slice

The executable engine parses a deliberately bounded but growing HTML subset into the compact DOM, including table recovery and a limited active-formatting reconstruction/marker slice. It computes basic UA/author styles, performs iterative normal-flow layout, shapes text through an injected backend-neutral contract, emits rectangle/text/image/link paint commands, replaces a retained scene, and renders it through the macOS WGPU/Metal backend. The renderer supports exact-pixel capture, transform-only scrolling, reusable vertex storage, retained bounded glyph/image resources and explicit upload/capacity accounting.

The current text path uses HarfRust shaping, installed-font fallback and Unicode bidi run segmentation while preserving source-byte ranges. Shaped resources retain aggregate fallback-face and primary-face ascent/descent metrics. `acro-layout` consumes shared baseline/half-leading metrics for inline text and replaced images; paint and the macOS renderer carry the resulting baseline through every fallback run. `acro-text` exposes Unicode 15.0 line-break opportunities, and layout consumes its cluster-safe planner to select logical line ranges before applying bidi visual order within each line. The current whitespace-collapse behavior is limited to the five ASCII CSS-collapsible characters.

Layout/style now include bounded solid borders, definite width percentages, selected wrapped inline box fragments, replaced-image `vertical-align: baseline|top|bottom`, and sparse table `colspan` placement in addition to the earlier min/max, margin-collapse and relative-position subsets. These remain compatibility slices rather than full CSS inline/table/positioning algorithms; terminal inline text and final inline-image fitting reserve tracked closing edges, and terminal-edge lookahead skips whitespace-only nested inline subtrees. `rowspan`, intrinsic table sizing and broader formatting contexts remain open.

Layout supplies a compact DOM-preorder paint sequence that paint uses to interleave box, image and text commands. Scene hit references and box blockers retain that order so pointer selection follows the visible tree-order topmost item. This is not the full CSS paint model: `z-index`, stacking contexts, overflow clipping and nested scroll containers remain unsupported.

`acro-engine::PageResourceOwner` accepts already-fetched image bytes under bounded per-navigation request, encoded-byte, decode-lease and decoded-pixel limits; completed images are published as immutable CPU snapshots with stable resource IDs within a navigation. It does not fetch URLs or create worker threads. Decoded pixel backing and source-name `Arc<str>` payloads are shared between snapshots, while retained historical snapshots still own separate source-index/hash-table storage and are outside the current owner's single-snapshot decoded-byte bound. Renderer-owned GPU copies remain scene-scoped and separately bounded.

Large selective author stylesheets can use a temporary measured rule index for one style pass; matching and cascade semantics remain authoritative in the existing selector path. `RenderOutput::memory_stats()` and `acro-profile` expose cold-path owned-capacity accounting, but the transient layout field covers only the currently instrumented table-grid, inline-context, image-alignment, node-preorder and paint-order bucket buffers rather than total pass scratch. These are measurement contracts, not allocator/RSS claims.

Every layer remains independently testable. `acro-interaction` consumes viewport/scroll-aware scene hits for typed link requests, text caret/selection/copy, image selection and keyboard focus; its lazy generation-scoped Y-sorted caret-region index retains one `usize` per text-hit region, rather than per character. The persistent macOS fixture demo routes links through a bounded two-page offline navigator with Back and a text clipboard bridge; PR #14 added CPU replay and input/overlay diagnostics with refreshed click targets. The verification-only native pointer trace now reports the latest physical sample, its logical conversion and scale, the content viewport, topmost scene target and controller outcome alongside existing redraw/rebuild state. It retains no event history. PR #15 adds an on-demand fragment-level semantic snapshot of text/image labels, link nodes, focus and selection; its reviewer fix filters stale focus/selection across scene generations even if node IDs repeat. PR #16 adds `acro-browser::NavigationController` to own bounded one-tab history/load state and fixture Back/Forward/Reload. Reviewer follow-up makes its load tokens owner-scoped, protecting against cross-tab equal-sequence callbacks. PR #17 adds a tiny native Winit modifier-state owner and clears Shift/Command-Control flags on focus loss so subsequent keyboard input cannot inherit prior-window modifier state. These platform-neutral contracts and diagnostics do not establish touchpad/keyboard/clipboard interaction acceptance; the live native input path remains unverified.
