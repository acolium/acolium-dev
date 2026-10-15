# System overview

Acrolium grows one permanent rendering pipeline instead of replacing prototypes:

`bytes → HTML tokenizer/tree builder → DOM → computed style → layout fragments → display list → retained scene → GPU backend → surface`

Browser application state (tabs, history, bookmarks, navigation) sits above the document engine. Platform window/event integration and GPU backends sit below it. Text shaping, images, networking, JavaScript/Web APIs, accessibility, storage, and devtools attach through narrow contracts rather than cross-layer knowledge.

## Architectural rules

1. Engine crates must be platform-independent and deterministic.
2. DOM identity uses compact stable IDs rather than pointer graphs.
3. Style/layout/paint outputs are disposable derived data; the DOM remains authoritative.
4. Invalidation is explicit and becomes incremental over time; public contracts must not require full-tree recomputation.
5. Display lists contain semantic paint commands, not backend-specific GPU objects.
6. GPU resources are owned below the scene boundary and caches are bounded.
7. Browser chrome uses the same low-level graphics/platform substrate but not the web DOM.
8. macOS is the first verified backend. Windows/Linux implementations must satisfy the same contracts but are marked unverified until run there.

## Initial vertical slice

The first executable engine parses a deliberately small HTML subset, constructs a compact DOM, derives basic UA style, lays out block/text fragments using an injected text measurer, and emits backend-neutral paint commands. Each layer is independently testable.
