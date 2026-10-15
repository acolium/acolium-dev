# Acrolium implementation roadmap

Phases are capability gates, not deadlines. A later phase may start in parallel when its contracts are stable, but correctness/performance debt must not be hidden by adding features.

## Phase 0 — repository/core bootstrap (current)
Compact IDs, geometry, DOM ownership, local verification policy, architecture contracts.

## Phase 1 — minimal document renderer (started)
Grow HTML tokenizer/tree construction, UA style, normal-flow layout, text measurement contract, paint commands and deterministic fixtures until representative basic pages render correctly.

## Phase 2 — native macOS graphics substrate
Implement event loop/window lifecycle, Metal device/surface/command submission, retained scene, clipping/transforms, deterministic surface capture, resource lifetime accounting and resize/device-scale handling. Unsafe FFI must remain isolated here.

## Phase 3 — text and images
Font discovery/fallback, shaping, bidi, Unicode line breaking, glyph atlas/cache budgets, raster/vector image decoding, image cache and intrinsic sizing.

## Phase 4 — CSS syntax/cascade
Tokenizer/parser, selectors, specificity, inheritance, custom properties, units/colors, cascade origins/layers. Add style invalidation metadata from the start.

## Phase 5 — modern layout
Inline formatting, block formatting, margin collapsing, floats, positioning, overflow/scroll, flexbox, grid, tables, replaced elements, fragmentation foundations. Each algorithm gets isolated fixtures and benchmarks.

## Phase 6 — networking/navigation
URL, HTTP semantics, TLS strategy, streaming bodies, redirects, cookies, cache, navigation lifecycle, download boundaries and resource scheduling. Bound memory/backpressure explicitly.

## Phase 7 — JavaScript/WebIDL/Web APIs
Own syntax/bytecode/VM architecture in Rust, garbage collection with measured heap behavior, event loop/tasks/microtasks, DOM bindings and staged Web APIs. Parser/VM/web bindings remain separate crates.

## Phase 8 — incremental rendering
Mutation/version tracking, selector dependency maps, style invalidation, incremental layout/paint damage, scene diffs, GPU upload reuse and scroll fast paths.

## Phase 9 — browser application
Windows/tabs/vertical tabs, address/search, navigation controls, history, bookmarks, downloads, session restore, settings, permissions, site data and background-tab lifecycle budgets.

## Phase 10 — security/process architecture
Origin/site isolation policy, sandbox/process model, IPC schema, permissions, mixed content/CSP/CORS, certificate UI, crash containment and untrusted parser hardening.

## Phase 11 — accessibility/devtools
Accessibility tree/platform bridge, keyboard/focus semantics, inspector, console, network panel, performance/memory tools and protocol design.

## Phase 12 — compatibility/performance hardening
Web-platform corpus expansion, fuzzing, long-session memory tests, tab-scale tests, representative site suites, startup/scroll/input latency budgets and release packaging.

## Permanent rule
Do not replace an early layer merely because coverage is small. Extend the tokenizer, style system, layout algorithms, scene and VM behind durable module contracts.
