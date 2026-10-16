# Next Agent Plan — PR #5 Review Handover

## Current repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #5 — Advance renderer, parser, and layout fidelity**.
- Base branch: `main`, based on merge commit `ea1d758151f5564abe757d80050a6f60b0eaa6b9` when this review began.
- PR branch: `codex/renderer-cache-memory`.
- PR #5 review-start head: `049f267f9094f465aff54ccb7b9939db3293cc57`.
- Review commit `da2a66ac1a00a0b5c2ae10ca7b58ba00d1c9e3c5` — `layout: make mixed-sign margin collapse order independent`.
- Review commit `cc0780c4cc997ed137891277419cc26b8d4613fc` — `docs: align project status and evidence with current implementation`.
- This document is the final review handover commit for the same PR branch.
- Hosted CI remains intentionally disabled. Keep `.github/workflows/` absent unless a human explicitly authorizes hosted CI.
- Do not create another pull request unless the user explicitly asks for one. Continue on the assigned branch/PR when instructed, or after PR #5 merges start the next development branch from freshly fetched `main`.

This plan supersedes the stale pre-PR handover that described the branch as local, PR #5 as not yet created, and code work as forbidden while the PR was open. Those statements are no longer true.

---

## Review target

The PR #5 review covered:

- correctness and standards-facing behavior;
- robustness on malformed or adversarial inputs;
- renderer/runtime efficiency;
- CPU and GPU retained-memory effectiveness;
- cache/resource ownership and lifetime;
- deterministic verification and evidence provenance;
- architecture/roadmap/testing/platform documentation drift.

The assigned review was continuous: make safe corrections directly on the existing PR, complete all platform-neutral work that could be justified without a device/emulator, then leave the next agent enough context and exit criteria to continue without normal design back-and-forth.

---

## Review outcome

The PR is directionally sound and should continue from its present architecture rather than being redesigned.

### Renderer/resource work that re-read coherently

- Decoded image IDs remain scoped to immutable resource collections, preventing same-slot cross-collection GPU texture aliasing while preserving correct reuse for the same collection.
- GPU image textures are pruned to resources referenced by the current scene instead of growing monotonically across scene replacement.
- Optional fallback font faces can release loaded font bytes on memory trim while retaining stable fallback identity for lazy restoration.
- HarfRust shaping reads from the raster font backing instead of retaining an intentionally duplicated raw font-byte copy for the same face.
- Shaping/fallback caches remain explicitly bounded.
- The CPU glyph-atlas backing and glyph map can be released; the fixed 2048×2048 R8 GPU atlas remains intentionally reserved after trim and must continue to be described as bounded reserved GPU capacity, not zero-memory trim.
- New glyphs are uploaded as bounded dirty atlas row spans with sampling gutters instead of retransferring the whole used atlas rectangle.
- Normal frames render directly to the presentation surface; a full-size offscreen target is capture-only rather than a permanent normal-frame memory/draw tax.
- GPU scene vertex storage remains grow-on-demand and reusable rather than routinely recreated or shrunk.
- Renderer counters distinguish explicit Acrolium-owned capacities/transfer bytes from process RSS, allocator totals, driver memory, and GPU execution time.

No additional blocking renderer cache/lifetime defect was established during this source review.

### Correctness defect fixed during review

The first adjacent-sibling margin-collapse implementation handled mixed signs asymmetrically. `collapse_margins(20, -5)` returned 15 pixels, but `collapse_margins(-5, 20)` returned 0 because the formula assumed the first argument supplied the positive contribution.

CSS mixed-sign adjoining margins are order-independent: take the greatest positive margin and add the most negative margin. Review commit `da2a66a` changes the mixed-sign branch to select positive/negative values independent of argument order and adds the reverse-order regression `(-5, 20) -> 15`.

This is a deterministic layout correctness fix. Existing positive-first canonical fixtures should remain visually unchanged unless a fixture contains the newly corrected negative-first mixed-sign pair.

### Documentation drift fixed during review

Review commit `cc0780c` aligned eleven project/evidence documents with the implementation. It corrected stale claims that Acrolium still had only a CPU bootstrap, that native GPU/capture work was future work, that text was codepoint/single-face or whitespace-word-only bidi, that current images were placeholders-only, that a full-size offscreen target was permanently retained, and that historical verification automatically described later heads.

The updated documentation also records the current parser/table complexity limits and makes evidence commit-scoped: a successful run at an earlier commit is not verification of later review commits.

---

## Verification boundary

### Verification performed before the review commits

The PR author recorded successful checks at the implementation head preceding this review, including:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`;
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`;
- targeted crate tests;
- a macOS/Metal native run producing nine exact-pixel captures;
- renderer reload/scroll/trim/resource assertions;
- no hosted CI configuration.

Those results are valuable historical evidence for the code that produced them.

### Verification not performed by this reviewer

This review environment does **not** provide a Rust/Cargo toolchain or macOS/Metal native runtime. Therefore review commits `da2a66a`, `cc0780c`, and this handover commit were source/diff-reviewed but were not compiled or executed here.

Do not represent the older successful Cargo/native evidence as verification of the final PR #5 head. The final checker must run the final head.

---

## Required final pre-merge verification

Run from the final PR #5 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-image
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Expected final-head properties:

- the reverse-order mixed-sign margin test passes;
- ordinary native smoke leaves checked-in evidence unchanged;
- all nine canonical native captures match their decoded RGB baselines;
- unchanged redraw performs no scene rebuild/upload work;
- scroll remains transform-only;
- warmed repeated rebuilds do not upload unchanged glyph atlas data;
- memory trim remains idempotent and subsequent restore reproduces the same pixels;
- no hosted workflow appears;
- working tree is clean after ordinary verification.

If the generated `.app` still fails through LaunchServices with `NSOSStatusErrorDomain -10822`, use the direct native example executable path already documented by the evidence, but preserve the distinction between direct-binary success and `.app` launcher failure.

Do not update visual baselines simply to make the final head pass. If an unexpected pixel changes, find the first incorrect layer before accepting the change.

---

# Continuous next-agent execution plan

After PR #5 is merged and `main` is freshly fetched, execute the reachable stages below continuously. Do not ask the user/reviewer to choose ordinary implementation details. Use one coherent commit per concern, run the strongest available checks after each concern, update related documentation with the behavior, and continue until a genuine blocker or the bounded target requires unavailable platform evidence.

## Stage 1 — make HTML whitespace classification exact

### Problem

Several tokenizer/tag/attribute/end-tag helpers currently use Rust's `is_ascii_whitespace`. Rust includes vertical tab U+000B in that predicate. HTML's ASCII whitespace set is exactly TAB, LF, FF, CR and SPACE. A vertical tab following an RCDATA/script closing name can therefore be accepted as an appropriate end-tag delimiter even though HTML does not classify it as whitespace.

### Required implementation

- introduce one small shared byte predicate representing exactly HTML ASCII whitespace;
- replace tokenizer uses where the HTML algorithm calls for ASCII whitespace, including appropriate-end-tag delimiters, tag/attribute scanning and related parser whitespace decisions;
- do not globally replace general Rust string whitespace behavior in layout/CSS unless the relevant specification requires the same set;
- add deterministic RCDATA/script regressions where `</title\u{000B}>`, `</textarea\u{000B}>`, and `</script\u{000B}>` do not prematurely close the text mode;
- add malformed start-tag/attribute cases if the same classification affected token boundaries;
- keep valid TAB/LF/FF/CR/SPACE behavior unchanged.

### Exit evidence

- targeted `acro-html` tests pass;
- generated named-entity table remains byte-stable;
- `cargo fmt`, Clippy/local checks and `git diff --check` pass;
- HTML architecture/evidence notes no longer list this gap.

## Stage 2 — bound foster-parent insertion complexity

### Problem

The DOM intentionally stores singly linked child/sibling relations. `Document::insert_before` finds the predecessor of its reference by scanning from `first_child`. Repeated foster-parent insertion before a table can therefore repeat a long predecessor scan and degrade toward O(N²) on adversarial malformed input.

### Required approach

1. Add a deterministic large malformed-table case and a measurable operation-count/benchmark or equivalent before-state.
2. Preserve the compact DOM layout; do **not** add a permanent `previous_sibling` field to every node unless measurement demonstrates that the global memory cost is justified.
3. Prefer a parser-local predecessor/cursor hint, a narrowly useful O(1)/amortized insertion primitive, or another design that preserves DOM ownership and sibling order without repeated full scans.
4. Preserve nested-table scope, fostered source order, parent/first/last/next links and cycle/parenting validation.
5. Keep traversal bounded/iterative.

### Exit evidence

- existing table/DOM recovery tests still pass;
- large malformed-table work is linear or otherwise demonstrably bounded enough for the chosen design;
- no per-node memory expansion is introduced without measured justification;
- parser/DOM docs describe the new complexity contract.

## Stage 3 — establish a real inline text baseline contract

The next layout/text target should be baseline correctness rather than adding more CSS surface area.

- add deterministic same-line cases mixing font sizes, weights/styles and fallback runs;
- expose the minimum backend-neutral ascent/descent/baseline metrics required by layout instead of importing platform font types;
- align fragments to a shared line baseline instead of merely vertically centering glyph bounding boxes in line height;
- preserve shaped byte clusters/source ranges for future hit testing/selection;
- measure retained metadata before adding per-fragment fields broadly;
- update native baselines only if the changed geometry is intentional, explained and individually inspected.

## Stage 4 — Unicode line breaking and grapheme-safe editing foundations

- introduce a standards-oriented line-break boundary independent from shaping runs;
- do not split HarfRust clusters or UTF-8 code points;
- preserve bidi source/visual mappings;
- add CJK/no-space, punctuation, combining-mark, emoji/ZWJ and mixed-direction fixtures;
- separate line-breaking opportunities from future caret/grapheme semantics where the standards differ.

## Stage 5 — image/resource loading lifecycle

Do not bolt networking onto `acro-image` directly. First establish an owner for URL/resource requests and asynchronous completion.

Required architecture:

`URL/request → bounded network body → MIME/signature validation → bounded decode job → immutable ImageResources/page resource table → style/layout invalidation → paint/scene → GPU texture`

Include cancellation on navigation/tab discard, per-resource and aggregate encoded/decoded budgets, decode concurrency/backpressure, failed/unsupported result state, and release policy for decoded CPU/GPU copies. Keep synchronous local decode usable for deterministic tests.

## Stage 6 — browser/global memory budgets

Per-renderer bounds multiply with tab count. Before strong browser-RAM claims:

- add a browser/profile resource accountant that can aggregate retained decoded images, shaping/font caches, renderer vertex/atlas/image storage and other tab resources;
- define lifecycle states such as active, visible background, hidden warm, suspended and discarded;
- construct deterministic 1/10/50-tab model scenarios even before every resource type exists;
- measure/release cold resources according to pressure without destroying restorable session state;
- distinguish owned-accounted bytes from allocator/RSS/driver observations.

## Stage 7 — measure style matching before indexing

Current element × author-rule scanning is acceptable for the small selector subset but will not scale indefinitely.

- build representative rule/DOM-size measurements first;
- identify the crossover before adding indexing complexity;
- introduce id/class/tag/universal buckets only if evidence justifies them;
- preserve specificity/source-order behavior and bounded memory growth.

## Stage 8 — grow layout by formatting-context invariants

Continue parent/child/empty-block margin collapse, inline boxes/baselines, min/max sizing, overflow and positioning as independent tested contracts. Add flex/grid only after the underlying size/formatting-context model can support them without rewriting earlier geometry ownership.

## Stage 9 — portability only with real runtime evidence

Keep platform contracts portable in design, but do not claim Windows/Linux support from source resemblance. Implement/test native backends only when those environments are actually available. Preserve the macOS evidence as platform-specific rather than treating it as generic GPU proof.

---

## Permanent invariants for the next agent

- Preserve DOM/style/layout/paint/scene/GPU/platform ownership boundaries.
- Safe Rust by default; unsafe only in tightly scoped platform/FFI/GPU boundary code with documented safety invariants.
- Keep caches/queues/resources bounded and observable.
- Do not equate explicit renderer accounting with process RSS or driver memory.
- Do not trade correctness for reuse: resource cache identity must match the actual reusable lifetime.
- Demand-driven frames only; do not introduce unconditional redraw/background loops.
- Preserve exact-pixel capture and structural render diagnostics.
- For standards behavior, prefer WHATWG/CSS/Unicode specifications over ad-hoc compatibility rules.
- For performance/memory changes, establish before/after evidence and seek Pareto improvements rather than speculative micro-optimizations.
- Keep hosted CI disabled unless explicitly authorized.
- Do not create a new PR without explicit user instruction.

## Documentation rule

Documentation is part of the implementation contract. With every stage:

1. inspect README, relevant architecture, testing/performance docs, roadmap, evidence and handover text for stale claims;
2. update behavior/limits and verification provenance in the same bounded work;
3. distinguish historical evidence from current-head verification;
4. distinguish implemented subset from intended responsibility;
5. do not claim cross-platform, standards, memory or performance properties beyond the measured/tested boundary.

Avoid accumulating obsolete stage descriptions in the live handover. Preserve historical context only when it explains a current invariant or evidence artifact.

---

## Why this reviewer stopped

The assigned PR #5 review target is complete to the strongest level available in this environment: the implementation and evidence paths were source-reviewed, one deterministic layout correctness bug was corrected, broad documentation drift was corrected, and the remaining device-free parser/performance concerns are specified with concrete tests and exit criteria.

The reviewer cannot compile or execute the new commits because this environment has no Rust/Cargo toolchain and no macOS/Metal runtime. The user will perform the final check and merge. The next agent should not ask the user to restate these targets; after merge, begin with Stage 1 and continue through all reachable stages autonomously.
