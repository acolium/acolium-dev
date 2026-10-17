# System overview

Acrolium grows one permanent rendering pipeline instead of replacing prototypes:

`bytes → HTML tokenizer/tree builder → DOM → computed style → layout fragments → display list → retained scene → GPU backend → surface`

Browser application state (tabs, history, bookmarks, navigation) sits above the document engine. Platform window/event integration and GPU backends sit below it. Text shaping, images, networking, JavaScript/Web APIs, accessibility, storage, and devtools attach through narrow contracts rather than cross-layer knowledge.

`acro-profile` provides a deterministic memory-accounting ledger for page lifecycle states. It consumes caller-measured per-tab resource snapshots and keeps shared font CPU bytes and renderer-accounted GPU bytes at profile scope. It does not own browser tabs or perform suspension/eviction; the application layer remains responsible for dropping the resources represented by a lifecycle transition.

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

The executable engine parses a deliberately bounded but growing HTML subset into the compact DOM, computes basic UA/author styles, performs iterative normal-flow layout, shapes text through an injected backend-neutral contract, emits rectangle/text/image/link paint commands, replaces a retained scene, and renders it through the macOS WGPU/Metal backend. The renderer supports exact-pixel capture, transform-only scrolling, reusable vertex storage, retained bounded glyph/image resources and explicit upload/capacity accounting.

The current text path uses HarfRust shaping, installed-font fallback and Unicode bidi run segmentation while preserving source-byte ranges. Shaped resources retain aggregate fallback-face and primary-face ascent/descent metrics. `acro-layout` consumes shared baseline/half-leading metrics for inline text and replaced images; paint and the macOS renderer carry the resulting baseline through every fallback run. `acro-text` exposes Unicode 15.0 line-break opportunities, and layout consumes its cluster-safe planner to select logical line ranges before applying bidi visual order within each line. The current whitespace-collapse behavior is limited to the five ASCII CSS-collapsible characters. `acro-engine::PageResourceOwner` accepts already-fetched image bytes under bounded per-navigation request, encoded-byte, decode-lease and decoded-pixel limits; completed images are published as immutable CPU snapshots with stable resource IDs within a navigation. It does not fetch URLs or create worker threads. The image path exposes decoded intrinsic dimensions to layout, while renderer-owned GPU copies remain scene-scoped and bounded. Author CSS includes pixel/zero min/max sizing for block content and replaced images, with intrinsic-ratio constraints and visible overflow extents; clipping and scroll containers remain unsupported. Large selective author stylesheets can use a temporary measured rule index for one style pass; matching and cascade semantics remain authoritative in the existing selector path. These are capability slices, not claims of complete HTML/CSS/text/image compatibility.

Every layer remains independently testable. Platform-neutral behavior is exercised through unit/trace fixtures; current native visual/runtime evidence is macOS-only and must be distinguished from verification of later unexecuted heads.
