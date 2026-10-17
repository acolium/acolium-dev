# Next Agent Plan — Interaction-First Browser Foundation

Date: 2026-10-18

## PR state and authority

- Repository: `acolium/acolium-dev`; existing authorized PR: [#11 — Fix inline closing-edge line fitting](https://github.com/acolium/acolium-dev/pull/11).
- Base at review: merged PR #10 on `main`, `16c05d9b142a6b3c59241e9958f99d7eb3822da3`.
- Branch: `codex/next-agent-plan-2026-10-17-after-pr10`.
- Original review head: `4d6c7b0fd6394d802c93fa2a64cd68914403d073`.
- Reviewer commits: `023208a` (do not split fitting terminal text); `ad2066f` (layout regression); `ee98dc6` (assert collapsed interword text correctly); `77b2739` (inspect deferred siblings and skip whitespace-only scans); `e12777c` (documentation drift); `fec6a0d` (normalize reviewer test formatting). This handover is refreshed on the same PR after those changes.
- Human performs final local check and merge. Do not merge or create a different PR without explicit authorization. Hosted CI remains prohibited; keep `.github/workflows/` absent.
- Stages describe one continuous autonomous work program, **not** approval checkpoints. Ask the human only for an actual external/security/product-policy blocker, credentials or unavailable runtime essential to all remaining work, destructive change, PR authorization or merge.

## Review summary

PR #11 extends the Unicode cluster-safe line planner with terminal inline closing-edge widths and passes those widths to text and final inline-image placement. The author reported passing offline workspace checks, 21 `acro-text` and 72 `acro-layout` tests at the earlier implementation head, matching trace smoke, and paired inline timings of 654.078 µs baseline versus 653.824/657.717 µs after. These are one synthetic workload's historical measurements, not a performance claim. Native smoke failed before capture with LaunchServices `-10822`; canonical pixels were not changed.

Two additional source-reviewed issues were corrected on the PR:

1. Optional final breakpoints were searched without first checking whether the whole terminal segment fit. This needlessly split fitting text. `023208a` checks the intact final segment first, retaining earlier mandatory breaks. Text-planner cases cover both ordinary and hard-break input, and the layout test asserts fitting text occupies one line.
2. Inline-close lookahead could treat a scheduled whitespace text node as the end of a wrapper before its following sibling had entered the explicit event stack. `77b2739` checks deferred direct siblings, and does not repeatedly scan the event suffix for whitespace-only text. A comment-separated whitespace/visible-text case preserves the correct two-line result.

All reviewer source commits above were made through remote file edits and **have not been compiled, timed or run on macOS by the reviewer**. Do not promote earlier author checks to final-head evidence. General whitespace-only nested inline element subtrees, negative-margin edge interactions and full block-in-inline/CSS Text behavior need further semantic tests; this narrow correction is not a full inline formatting implementation.

## Immediate pre-merge evidence gate (on exact PR head)

Run in the normal local Rust environment:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-html -p acro-paint -p acro-scene
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Particularly verify `line_planner_does_not_split_a_terminal_segment_that_already_fits`, `inline_closing_edge_does_not_wrap_content_that_already_fits`, and `inline_closing_edge_lookahead_checks_siblings_not_yet_on_the_event_stack`. Explain any changed fragment counts/timings; do not rewrite fixtures to hide geometry changes. On a working **macOS** host also run `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`; a launcher failure does not block CPU-safe work but means no current-head native-pixel acceptance. No Windows/Linux runtime claims.

## Next implementation priority: real user interaction

The user explicitly prioritizes interactive browser capabilities over another long sequence of CSS-only features. Start with a narrow pointer/selection/event substrate that is backend-neutral and testable with deterministic CPU fixtures, then connect it to the existing macOS window. Deliver visible user behavior in coherent reversible commits; do not merely design abstractions without exercising them.

### Stage 1 — pointer hit testing and hyperlink activation

- Establish a single coordinate contract: OS physical pixels → window logical points → CSS page coordinates, with device scale, content inset, scroll offset, resizing and transforms applied exactly once. Test nonzero scroll, 2× scale, clipping/overlap, negative offsets, and scene replacement.
- Reuse `acro-scene::Scene::hit_test_link(point, scroll_offset)` and existing link hit regions as the first real interaction seam. Add a platform-neutral `PointerState`/activation controller above the scene; no DOM or URL policy inside the GPU backend.
- Primary-button press/release activates only a still-valid target under the same logical gesture; movement beyond a small platform-appropriate drag threshold cancels a click. Distinguish hover, drag, secondary-button context intent, and cancelled/hidden-tab gestures. Coalesce pointer motion where safe; pointer moves must not rebuild layout.
- Route activation through a typed browser/navigation callback. Normalize/resolve relative `href` only when a trustworthy page URL/base context is supplied, and enforce a conservative scheme policy (initially HTTP/HTTPS) at the navigation boundary. No silent external OS launch, `javascript:` execution, invented navigation or URL trust based on a scene string. A local fixture may route to an in-memory second page or an explicit recorded navigation request before networking exists.
- Add hover cursor feedback, mouse click, and keyboard focus/Enter activation for links. A link wrapping an image should resolve to the same hyperlink target; selection drags must not trigger navigation.
- Acceptance: deterministic scene-to-controller event fixtures plus actual click-visible behavior on macOS when the runtime is available. Record exact native coverage separately from CPU tests.

### Stage 2 — text hit testing, drag selection and copy

- Extend layout/paint hit data to associate logical DOM `NodeId`, source UTF-8 ranges, glyph clusters, line boxes, shared baselines and bidi visual runs. Keep the scene independent of DOM ownership, using compact handles and versioned scene/document identity; selection lives at page/controller scope.
- Implement caret-to-source offset mapping by grapheme/shaped-cluster boundaries (never split UTF-8, grapheme clusters or ligature-shaped clusters). Test RTL/LTR interleaving, Hebrew with Latin/numbers, combining marks, emoji ZWJ, CJK, fallback fonts, punctuation, wrapped text, leading/collapsed spaces and scroll transforms.
- Represent a selection as `(anchor, focus)` with node IDs and UTF-8 offsets plus document/scene generation; normalize only for painting/copy, not pointer direction. Preserve logical DOM order when copying text even when glyphs paint in visual bidi order.
- Support click caret placement, primary-button drag selection, Shift+click extension, escape/cancel and clearly visible selected-text highlight. Selection geometry should be a cheap overlay/damage update, not a full parse/style/layout rebuild on each pointer move.
- Provide plain-text Copy through a narrow macOS clipboard adapter after explicit user gesture. No clipboard writes on hover, no repeated substring copies while dragging, no unbounded per-move allocation. Test selection across multiple text nodes, inline wrappers, line breaks and hyperlink text.

### Stage 3 — image selection and image/link interaction

- Hit-test replaced-image rectangles as atomic selectable page content, with a DOM node/resource identity independent of retained GPU texture keys. Image selection should show a stable outline/overlay, survive scroll and demand-driven redraw, and clear or rebind safely on navigation/scene replacement.
- Define precedence explicitly: short primary click on linked image activates its link; dragging into selection mode or explicit selection gesture selects the image instead. Test broken images/alt text, nested links, image beside text, overlapping boxes and unavailable decoded resources.
- Copy selected image through a bounded clipboard representation only when the platform adapter supports it, with explicit format/size/memory caps. Otherwise expose accurate selected-image metadata or alt-text copy behavior without claiming that bitmap copy succeeded. Reuse decoded backing where possible and release clipboard staging when no longer needed.

### Stage 4 — keyboard, focus, accessibility and event robustness

- Add per-tab focus and selection state, Tab/Shift+Tab traversal, Enter activation, Escape cancellation, arrow/Home/End/Shift navigation and platform shortcut mapping, starting from supported links and text. Keep keyboard and pointer activation semantics consistent.
- Carry semantic hit/selection/focus information toward a future accessibility tree; expose testable labels/roles/focus state before claiming VoiceOver integration. Hook OS accessibility only when macOS verification is available.
- Cancel gestures and invalidate selections on DOM mutation, new navigation, discarded tab, focus loss or scene-generation mismatch. Never retain dangling node IDs or return stale targets from old scenes. Model event ordering and same-origin/navigation security at the application boundary rather than the scene.
- Keep hit metadata, selection highlights and event queues bounded; avoid per-character heap objects, per-pointer-motion reshaping, and tab-multiplied caches. Instrument worst-case pointer latency and selection retained bytes separately from allocator/RSS where available.

### Stage 5 — support accurate interaction with semantic paint ordering

- The current display list still paints box phases before image and text phases; relative overlaps may make hit and visible topmost content disagree. Introduce stable tree/paint ordering metadata, then interleave box, text and image painting without DOM dependency in GPU code. Add painted-order versus hit-order regressions before using z-index/stacking contexts. Do not use an O(N²) per-event scan when a reusable compact index is demonstrably needed.
- Support clipping and scroll containers incrementally because selection/click hit regions must respect visible bounds; every new geometry primitive gets screenshot/CPU test evidence.

### Stage 6 — broader page and application fidelity

Continue sparse table `rowspan` and intrinsic sizing, nontrivial inline whitespace/empty subtree cases, active-formatting adversarial parser costs, Arc-shared image source-name keys after retained-snapshot history measurement, bounded URL/image fetch above `PageResourceOwner`, and actual tab lifecycle cancellation/drop/renderer trim. Prioritize changes directly needed for reliable visible pages and interactions. Do not equate ledger arithmetic to process memory reclamation or old native pixels to new behavior.

## Execution defaults and handover discipline

- Work all feasible stages continuously without milestone confirmation questions. The repository policies and smallest standards-compatible extensible design decide routine API/algorithm choices.
- Use platform-neutral deterministic fixtures before native macOS interaction tests. An unavailable native host does not stop parser/layout/scene/interaction logic and benchmarks; record the exact missing runtime gate.
- Preserve safe Rust engine boundaries, compact IDs/arenas, bounded resources, demand-driven frames and low predictable memory. No GPUI/egui runtime dependencies or code copying.
- Each concern gets a small reviewable commit; document before/after evidence with hardware/OS or explicitly mark source review only. Run format/Clippy/local no-CI checks. Never add hosted CI without explicit human authorization.
- Do not create another PR or merge without authorization. For a future authorized PR, keep `docs/agents/NEXT_AGENT_PLAN.md` updated and committed before stopping; state the reason for stopping and the exact first next action.

## Stop and next action

This review stopped after platform-neutral source correction and repository documentation audit because the reviewer runtime has no Cargo/Rust compiler or macOS native renderer. The exact first action is the final-head offline gate above, performed before the human merges PR #11. Once merge is confirmed and a new work assignment is authorized, begin Stage 1 with a real clickable-link fixture and compact input-controller API, then continue directly through text and image selection without routine reviewer back-and-forth.
