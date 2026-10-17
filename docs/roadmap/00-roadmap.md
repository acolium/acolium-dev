# Acrolium implementation roadmap

Phases are capability gates, not deadlines or approval gates. Work may overlap when contracts are stable, but correctness/performance debt must not be hidden by adding features. Status labels describe implemented capability, not completion claims.

## Phase 0 — repository/core bootstrap — foundation established
Compact IDs, geometry, DOM ownership, local verification policy, architecture contracts and autonomous-agent/Git discipline are established. These foundations continue to evolve rather than being replaced.

## Phase 1 — minimal document renderer — active
The repository has a deterministic HTML→DOM→style→layout→paint CPU slice with structural recovery, author-style subsets, links, images, lists and limited sibling/parent-child/empty-block margin collapse. HTML byte classification is explicit and repeated foster insertion has a checked parser-local O(1) fast path after the first predecessor lookup. Deterministic malformed-table tests now cover predecessor reuse, parent/table turnover, long table whitespace and repeated fostered text while preserving source order. Continue toward representative basic-page correctness without turning current subsets into special-case dead ends.

## Phase 2 — native macOS graphics substrate — active baseline established
A macOS Winit + WGPU/Metal retained renderer, resize/device-scale handling, exact-pixel capture, transform-only scrolling, renderer resource accounting, memory trim/restore and bounded glyph/image resources exist. Broader window/input lifecycle verification, device/display transitions and production shell integration remain open.

## Phase 3 — text and images — active subset
HarfRust shaping, installed-font fallback, Unicode bidi run segmentation, backend-neutral ascent/descent metrics, shared mixed-font/image baselines, Unicode line-break opportunity discovery and layout consumption of a cluster-safe break planner, bounded shaping/glyph caches, PNG/JPEG decoding, intrinsic sizing and retained image textures exist. CSS Text whitespace modes, grapheme/editing semantics, color glyphs, broader image formats and asynchronous resource loading remain open.

## Phase 4 — CSS syntax/cascade — active subset
Embedded author CSS supports type/class/id compounds joined by descendant and child combinators, specificity/source order, inline style, inheritance and a bounded property/value set. Large selective sheets can use a temporary measured id/class/tag rule index for one style pass. Activation now counts element nodes during the existing stylesheet scan rather than total DOM nodes, selector bucket keys borrow from parsed rules, and overlapping candidate IDs are deduplicated before the density fallback. Small or genuinely dense sheets keep the direct scan path and every candidate still uses the original matcher/cascade. Full tokenizer/parser coverage, sibling combinators, pseudos, cascade origins/layers, variables and invalidation metadata remain open. Allocator/peak-memory effects of the temporary index are still unmeasured.

## Phase 5 — modern layout — started
Iterative normal flow with inherited left/center/right line alignment, block-level relative positioning with pixel offsets, Unicode 15.0 cluster-safe line wrapping, shared-baseline inline text/image placement, replaced images, lists, limited sibling/parent-child/empty-block margin collapse, pixel min/max sizing, visible-overflow page extents and a bounded structured HTML table row/column subset exist. Intrinsic-ratio images honor min/max constraints; image dimensions explicitly set by CSS/HTML are constrained independently. Full inline formatting, floats, absolute/fixed/sticky and inline positioning, overflow clipping/scroll containers, flexbox, grid, complete CSS table formatting, fragmentation and broader sizing remain open.

## Phase 6 — networking/navigation — planned
URL, HTTP semantics, TLS strategy, streaming bodies, redirects, cookies, cache, navigation lifecycle, download boundaries and resource scheduling. Bound memory/backpressure explicitly.

## Phase 7 — JavaScript/WebIDL/Web APIs — planned
Own syntax/bytecode/VM architecture in Rust, garbage collection with measured heap behavior, event loop/tasks/microtasks, DOM bindings and staged Web APIs. Parser/VM/web bindings remain separate crates.

## Phase 8 — incremental rendering — planned, with early resource-reuse work already present
Mutation/version tracking, selector dependency maps, style invalidation, incremental layout/paint damage, scene diffs, GPU upload reuse and scroll fast paths. The current renderer already reuses selected GPU/text resources and supports transform-only scrolling, but document/style/layout invalidation is not incremental.

## Phase 9 — browser application — planned
Windows/tabs/vertical tabs, address/search, navigation controls, history, bookmarks, downloads, session restore, settings, permissions, site data and background-tab lifecycle budgets.

## Phase 10 — security/process architecture — planned
Origin/site isolation policy, sandbox/process model, IPC schema, permissions, mixed content/CSP/CORS, certificate UI, crash containment and untrusted parser hardening.

## Phase 11 — accessibility/devtools — planned
Accessibility tree/platform bridge, keyboard/focus semantics, inspector, console, network panel, performance/memory tools and protocol design.

## Phase 12 — compatibility/performance hardening — continuous, final gate later
Compatibility, fuzzing and measurement begin before this phase. The repository already has focused renderer accounting and an author-rule matching microbenchmark covering sparse, dense, text-heavy and overlapping-candidate workloads, but production hardening still requires broad web-platform corpora, fuzz/property infrastructure, long-session memory tests, allocator/RSS measurements, multi-tab scale tests, representative site suites, startup/scroll/input latency budgets and release packaging.

## Permanent rule

Do not replace an early layer merely because coverage is small. Extend the tokenizer, style system, layout algorithms, scene and future VM behind durable module contracts. Runtime/memory claims require representative measurements; macOS evidence does not imply Windows/Linux verification.
