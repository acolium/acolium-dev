# Acrolium implementation roadmap

Phases are capability gates, not deadlines or approval gates. Work may overlap when contracts are stable, but correctness/performance debt must not be hidden by adding features. Status labels describe implemented capability, not completion claims.

## Phase 0 — repository/core bootstrap — foundation established
Compact IDs, geometry, DOM ownership, local verification policy, architecture contracts and autonomous-agent/Git discipline are established. These foundations continue to evolve rather than being replaced.

## Phase 1 — minimal document renderer — active
The repository has a deterministic HTML→DOM→style→layout→paint CPU slice with structural recovery, author-style subsets, links, images, lists and limited sibling/parent-child/empty-block margin collapse. HTML byte classification is explicit and repeated foster insertion has a checked parser-local O(1) fast path after the first predecessor lookup. Deterministic malformed-table tests cover predecessor reuse, parent/table turnover, long table whitespace and repeated fostered text while preserving source order. The parser also has a bounded active-formatting reconstruction/marker subset with a three-equivalent-entry cap; the adoption agency algorithm, remaining insertion modes and full HTML conformance remain open. Continue toward representative basic-page correctness without turning current subsets into special-case dead ends.

## Phase 2 — native macOS graphics substrate — active baseline established
A macOS Winit + WGPU/Metal retained renderer, resize/device-scale handling, exact-pixel capture, transform-only scrolling, renderer resource accounting, memory trim/restore and bounded glyph/image resources exist. Broader window/input lifecycle verification, device/display transitions and production shell integration remain open. Native evidence is commit-specific; later platform-neutral rendering changes are not considered pixel-verified until a fresh capture succeeds.

## Phase 3 — text and images — active subset
HarfRust shaping, installed-font fallback, Unicode bidi run segmentation, backend-neutral ascent/descent metrics, shared mixed-font/image baselines, Unicode line-break opportunity discovery and layout consumption of a cluster-safe break planner, bounded shaping/glyph caches, PNG/JPEG decoding, intrinsic sizing and retained image textures exist. `PageResourceOwner` now provides a bounded per-navigation handoff for already-fetched image bytes, including request/encoded-byte/decode-lease limits, cancellation and immutable completion snapshots. URL resolution, network fetching, response scheduling, a production executor, CSS Text whitespace modes, grapheme/editing semantics, color glyphs, broader image formats and responsive loading remain open.

## Phase 4 — CSS syntax/cascade — active subset
Embedded author CSS supports type/class/id compounds joined by descendant and child combinators, specificity/source order, inline style, inheritance and a bounded property/value set including solid borders, definite width percentages and selected inline-formatting values. Large selective sheets can use a temporary measured id/class/tag rule index for one style pass. Activation counts element nodes during the existing stylesheet scan, selector bucket keys borrow from parsed rules, and overlapping candidate IDs are deduplicated before the density fallback. Small or genuinely dense sheets keep the direct scan path and every candidate still uses the original matcher/cascade. Full tokenizer/parser coverage, sibling combinators, pseudos, cascade origins/layers, variables and invalidation metadata remain open. Allocator/peak-memory effects of the temporary index are still unmeasured.

## Phase 5 — modern layout — active subset
Iterative normal flow includes inherited left/center/right line alignment, block-level relative positioning with pixel offsets, Unicode 15.0 cluster-safe line wrapping, shared-baseline inline text/image placement, selected wrapped inline box fragments, replaced-image `vertical-align: baseline|top|bottom`, solid borders, definite percentage widths, replaced images, lists, limited sibling/parent-child/empty-block margin collapse, min/max sizing, visible-overflow page extents and a bounded structured HTML table algorithm with sparse `colspan` placement. Intrinsic-ratio images honor supported min/max constraints; image dimensions explicitly set by CSS/HTML are constrained independently. Important correctness work remains in complex inline edge/whitespace cases, clipped/transformed interaction hit testing and selection geometry, broader vertical-align/inline-box rules, `rowspan`, intrinsic table sizing, overflow clipping/scroll containers, floats, absolute/fixed/sticky and inline positioning, flexbox, grid, complete CSS table formatting, fragmentation and broader sizing. The PR #10 decorated-inline-image fit double-count and box background/border ordering regressions are fixed by deterministic CPU tests, but complete CSS paint stacking remains future work.

## Phase 6 — networking/navigation — planned, with resource ownership substrate started
The opt-in fixture-only macOS demo can resolve and navigate two trusted compiled-in HTML routes with bounded in-memory Back history and fragment offsets. General URL navigation, HTTP semantics, TLS, streaming bodies, redirects, cookies, cache, downloads and network resource scheduling remain planned. The page image owner is a bounded handoff for already-obtained bytes, not networking. Preserve explicit memory/backpressure when transport and real navigation arrive.

## Phase 7 — JavaScript/WebIDL/Web APIs — planned
Own syntax/bytecode/VM architecture in Rust, garbage collection with measured heap behavior, event loop/tasks/microtasks, DOM bindings and staged Web APIs. Parser/VM/web bindings remain separate crates.

## Phase 8 — incremental rendering — planned, with early resource-reuse work already present
Mutation/version tracking, selector dependency maps, style invalidation, incremental layout/paint damage, scene diffs, GPU upload reuse and scroll fast paths. The current renderer already reuses selected GPU/text resources and supports transform-only scrolling, but document/style/layout invalidation is not incremental.

## Phase 9 — browser application — planned, with interaction and accounting substrates started
The `acro-interaction` controller and macOS event adapter support typed link requests, pointer hover/gesture handling, keyboard focus, text caret/selection/copy and atomic image/alt-text selection. A new persistent fixture-only demo exercises a two-page allowlisted navigator with a 16-entry in-memory history and Back, and caret keys use a generation-scoped Y-sorted region index. This is not production URL policy or navigation: external fetching, browser chrome, multi-tab/window ownership, address/search, persistent history, bookmarks, downloads, session restore, settings, permissions, site data and background-tab budgets remain application work. `acro-profile` already provides a deterministic lifecycle accounting policy for Active/Background/Suspended/Discarded page categories plus shared font CPU, caller-accounted non-font renderer CPU and renderer-accounted GPU totals, but it does not own tabs, release resources, persist sessions or respond to memory pressure. The current deterministic scenario leaves renderer CPU at zero because it does not instantiate or measure the native renderer; that is an unmeasured input, not a zero-memory claim.

## Phase 10 — security/process architecture — planned
Origin/site isolation policy, sandbox/process model, IPC schema, permissions, mixed content/CSP/CORS, certificate UI, crash containment and untrusted parser hardening.

## Phase 11 — accessibility/devtools — planned, with basic interaction semantics started
The basic keyboard/pointer link-focus and text-caret state are implemented as interaction contracts; complete keyboard focus behavior, accessibility tree/platform bridge and VoiceOver remain open, as do inspector, console, network panel, performance/memory tools and protocol design.

## Phase 12 — compatibility/performance hardening — continuous, final gate later
Compatibility, fuzzing and measurement begin before this phase. The repository has focused renderer accounting, style/layout microbenchmarks, bounded resource-owner tests and structural 1/10/50-tab lifecycle accounting. Production hardening still requires broad web-platform corpora, coverage-guided fuzz/property infrastructure, active-formatting adversarial-cost optimization and broader corpus measurements, allocator/RSS measurements, a complete renderer-CPU aggregate, actual tab/resource release under pressure, representative site suites, startup/scroll/input latency budgets and release packaging.

## Permanent rule

Do not replace an early layer merely because coverage is small. Extend the tokenizer, style system, layout algorithms, scene and future VM behind durable module contracts. Runtime/memory claims require representative measurements; macOS evidence does not imply Windows/Linux verification.
