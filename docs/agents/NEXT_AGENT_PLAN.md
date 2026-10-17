# Next Agent Plan — Final PR #10 Review Handover

Date: 2026-10-17

## Repository / PR state

- Repository: `acolium/acolium-dev`.
- Existing authorized pull request: **PR #10 — Extend static rendering, parser recovery, and bounded resources**.
- Base: `main` at `d88bf97cb762a25e61393c8535906b871d230efa`.
- Branch: `codex/next-agent-plan-2026-10-17-after-pr9`.
- Review-start implementation head: `6b989175fc496d0c5557d386b10ed76936708f96`.
- Earlier review handover head: `dfb82ee7b7b5233d7b03724f1f3f9ea397436118`.
- Author blocker-fix commit: `37ef45cd3f2608a80ab985ce4d7c2500ae20950e` — `layout: count inline image edges once when fitting`.
- Author evidence refresh: `e5d5c5fdb53b6ec43dc1a9a5ab812da498925a67` — `docs: record PR 10 review fix evidence`.
- Second-pass reviewer paint fix: `e5e5c8bcbb5fc7b31f6fbe5fb2d1cc2114bdaaa5` — `paint: preserve box background border tree order`.
- Reviewer profile accounting commits:
  - `5a43c97e3de61028c5b2097f25005bed0a4d98c0` — `profile: account shared renderer cpu capacity`;
  - `0d7035ad8faba1d3ccc4bf05a541bb64fc4f1342` — `profile: update shared resource scenario inputs`.
- Reviewer documentation commits after the second pass:
  - `a040985c5964eeba024984fae86c7d05fbf6e58b` — `docs: align PR 10 review evidence`;
  - `53e56bf6ab8d5925c287e121425d2a7aa89f509f` — `docs: refresh architecture and roadmap accounting`.
- This handover commit becomes the new PR head.
- Immediately before this handover, `main...branch` was `ahead 26, behind 0` with the expected 39-file aggregate diff. GitHub's simple `mergeable` field had just flipped to false after pushes; treat that as needing a live recheck, not proof of a conflict, because the compare merge base was still exactly `d88bf97`.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless the human explicitly authorizes it.
- Do **not** merge PR #10. The human performs the final check and merge. Do not create another PR without explicit authorization.

## Review conclusion

The PR #10 architecture is acceptable for its explicitly bounded subsets. The review covered correctness, malformed/adversarial behavior, layout/paint semantics, parser cost, resource ownership, retained/transient memory, profile accounting, performance evidence and documentation drift.

Two concrete device-independent regressions were found during review and are now fixed in the branch:

1. Decorated inline-image line fitting double-counted the left border/padding. `37ef45c` now uses the exact placement advance and pins the 22px-in-24px regression.
2. The new border paint path emitted all box backgrounds globally before all box borders, allowing an ancestor border to paint after a descendant background. `e5e5c8b` emits each box background and border together in layout/tree order and pins an overlapping relatively-positioned descendant case.

The review also fixed a profile-level CPU accounting omission. `ProfileMemoryReport::owned_cpu_bytes()` previously had no way to include renderer-owned CPU capacity other than font storage. `5a43c97` adds separate caller-accounted non-font renderer CPU bytes; the deterministic example passes zero because it does not instantiate/measure the native renderer rather than inventing a value.

No further small review fix was found that is both clearly correct and low-collateral without broader design/measurement. The remaining items below are real follow-up work, not reasons to hide or rewrite this PR's bounded capability claims.

## What is already sound and must be preserved

- DOM/style/layout/paint remain platform-neutral and the GPU boundary owns no DOM/CSS objects.
- Layout stays iterative for untrusted depth.
- Sparse table `colspan` placement stores one interval per visible cell and caps parsed spans at 1,000 instead of allocating per covered column.
- Definite width percentages resolve against finite containing-block content width without percentage-sized allocations.
- Active-formatting recovery is explicitly a limited reconstruction/marker subset, not an adoption-agency or HTML5-conformance claim.
- `PageResourceOwner` caps accepted requests, queued+active encoded payload, and decode leases; generations prevent stale/cross-owner publication.
- Immutable image snapshots preserve collection-scoped IDs and share decoded pixel `Arc`s.
- Shaping/glyph/image renderer caches remain bounded; transform-only scrolling and unchanged-frame reuse remain architectural invariants.
- `RenderOutput::peak_layout_scratch_bytes` is explicitly selected scratch only, not total transient layout memory.
- `acro-profile` distinguishes per-tab page CPU, shared font CPU, caller-accounted non-font renderer CPU, and renderer-accounted GPU capacity. Ledger state changes are accounting only until application code actually drops/trims resources.
- Native evidence remains commit-scoped and macOS-only.

## Verification boundary — do not blur this

The author ran the full platform-neutral gate against the source later committed as `37ef45cd3f2608a80ab985ce4d7c2500ae20950e`. Recorded results include:

- the decorated-image regression failed before the fix and passed after it;
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed;
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed;
- explicit tests passed for `acro-dom`, `acro-html`, `acro-style`, `acro-text`, `acro-layout`, `acro-paint`, `acro-image`, `acro-engine`, `acro-scene`, and `acro-profile`;
- `acro-layout` reported 66 passing tests at that head;
- inline/table benchmarks completed; the mixed inline workload recorded 768 text fragments, 271 box fragments, 96 images, selected scratch 352/160 bytes, and 648.737 microseconds/layout;
- the profile example retained 11,549 / 115,490 / 577,450 page CPU bytes for 1 / 10 / 50 identical active tabs;
- fmt, diff-check and no-hosted-CI checks passed.

The later reviewer commits `e5e5c8b`, `5a43c97`, `0d7035a`, `a040985`, `53e56bf`, and this handover were **source-reviewed but not executed in the reviewer environment**. Do not claim final-head tests until they are actually rerun.

No fresh native capture succeeded for the later PR #10 border/inline/percentage/resource/profile work. Earlier checked-in macOS images remain evidence for their historical heads only.

## Required final local gate before the human merges

Run this on the exact final PR #10 head. If a check fails, diagnose and fix the semantic cause on this same branch; do not ask routine reviewer questions and do not weaken tests.

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-paint
CARGO_NET_OFFLINE=true cargo test -p acro-image
CARGO_NET_OFFLINE=true cargo test -p acro-engine
CARGO_NET_OFFLINE=true cargo test -p acro-scene
CARGO_NET_OFFLINE=true cargo test -p acro-profile

CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout
CARGO_NET_OFFLINE=true cargo run -p acro-profile --example memory_scenarios

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Expected profile-example semantics after the reviewer accounting change:

- page CPU totals should remain 11,549 / 115,490 / 577,450 for the unchanged basic fixture unless another measured page category legitimately changed;
- shared font input remains illustrative 65,536 bytes;
- `renderer_cpu_accounted_bytes` prints `0` because the example does not instantiate/measure the native renderer;
- illustrative renderer GPU input remains 8,388,608 bytes;
- zero renderer CPU is an unmeasured input, **not** a claim that the renderer owns no CPU memory.

When the macOS launch/capture path works, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

An ordinary native smoke must not rewrite checked-in evidence. If pixels differ, identify which semantic change is exercised before considering an intentional baseline update. The reviewer paint-order fix can only affect content that actually exercises overlapping box backgrounds/borders; do not refresh unrelated fixtures. A LaunchServices/HIServices failure blocks native-pixel acceptance only and must not cause back-and-forth while deterministic CPU work remains.

## Remaining reviewed limitations / next work

Treat the stages below as one continuous rendering-first program after PR #10 is merged. Do not pause between stages for routine approval. Make small reversible commits, keep evidence scoped to what was executed, and update this handover again whenever work stops.

### Stage 1 — make non-replaced inline closing edges participate in line fitting

Current `finish_inline` appends the final right margin/padding/border after child text has already been selected for a line. A last word may therefore fit and then overflow once the wrapper closes.

Fix semantics before optimizing:

- reserve/replan the final closing edge before committing the last legal break;
- preserve UTF-8, grapheme, shaped-cluster and bidi source boundaries;
- support nested inline wrappers without double-counting opening/closing edges;
- left edge belongs only to the first fragment, right edge only to the final fragment;
- preserve progress for unbreakable/overlong content and zero-width cases;
- add text-only, nested, bidi/shaped and inline-image-near-close regressions;
- benchmark only after the CPU geometry tests pass.

Do not implement this by clipping or post-hoc shifting already-selected glyphs.

### Stage 2 — evolve paint from phase buckets toward semantic tree paint order

`e5e5c8b` fixes the PR #10 border/background inversion, but the display list is still simplified: box fragments are emitted before later image/text phases and there are no stacking contexts/z-index. Overlap between later siblings/descendants can still expose CSS paint-order gaps.

Build the next step around durable ordering metadata rather than O(N²) searches or DOM access from GPU code:

- define enough layout/paint ordering information to interleave a box's background/border, replaced content and text in tree order;
- keep the retained scene backend-neutral;
- then add stacking-context/z-index architecture incrementally;
- add relative-overlap regressions before claiming Appendix E behavior;
- preserve command-buffer locality and avoid per-command heap nodes.

### Stage 3 — table fidelity without dense occupancy explosions

Add `rowspan` only with a bounded sparse occupancy representation. Then address intrinsic/auto table sizing, column constraints, captions, spacing/collapse and percentage interactions in coherent slices. Keep the existing `colspan <= 1000` and no-dense-per-column invariant unless measured standards behavior requires a different bounded design.

### Stage 4 — reduce immutable image snapshot metadata duplication

The current snapshots share decoded pixels but clone the source-index map and `Box<str>` keys. First add a deterministic retained-history measurement for 1, 8, 32 and 64 publications, separating:

- decoded pixel backing;
- image-record tables;
- hash-table/container storage;
- source-key payload.

A likely low-risk improvement is `HashMap<Arc<str>, ImageResourceId>` in both the builder and snapshots: `&str` lookup remains supported while map clones share source-key payload. Add pointer-sharing tests and update memory accounting so logical key bytes are not mistaken for unique retained heap across snapshot history. Do not introduce an unbounded persistent structure merely to avoid small bounded maps.

### Stage 5 — harden active-formatting adversarial cost before broad adoption-agency work

The three-equivalent-entry cap does not bound total distinct active-formatting entries. `add_active_formatting_element` scans the current marker scope and attribute equivalence can add nested work.

Add deterministic increasing-size workloads for distinct formatting entries and attributes, record time/capacity, and optimize only if demonstrated. Preserve parser semantics and avoid permanent per-DOM-node indexing. Then extend adoption-agency/insertion-mode behavior with correctness corpora.

### Stage 6 — wire bounded resource loading, not a hidden unbounded loader

Build URL/fetch scheduling above `PageResourceOwner` while preserving its generation, byte and concurrency backpressure. Define redirect/retry/cancellation/cache ownership explicitly. A failed decode retry policy belongs in the loader; do not silently reinterpret the current request table.

### Stage 7 — make lifecycle accounting cause real release

Add browser/page ownership that actually performs Active → Background → Suspended → Discarded transitions:

- cancel pending work;
- drop style/layout/display/scene/image resources according to policy;
- invoke renderer/font trim as appropriate;
- restore/reload deterministically;
- refresh profile measurements after release.

Add an aggregate renderer-CPU diagnostic covering measurable non-font owners (atlas backing, vertex scratch and other retained CPU structures) without double-counting `shared_font_cpu_bytes`. Then measure allocator/RSS separately on macOS; do not infer process release from Rust capacity arithmetic.

### Stage 8 — continue visible web fidelity

After the structural fixes above, continue actual page rendering: broader CSS inline/whitespace/overflow, positioning, flex, grid, tables, HTML insertion modes/raw recovery, images/loading, and incremental invalidation. Prefer representative page fixtures and deterministic captures over isolated syntax breadth.

## Decision defaults to minimize agent/reviewer back-and-forth

- Answer ordinary architecture/implementation questions from repository contracts and proceed with the smallest durable design.
- Deterministic correctness and bounded ownership beat feature count.
- Measure before accepting complexity whose purpose is speed or memory reduction.
- If two designs are equivalent, prefer fewer allocations/copies, smaller retained state and better locality.
- Keep engine/parser/style/layout/paint safe Rust; isolate unsafe to necessary native/FFI/backend boundaries.
- Never weaken a regression because output changed. Identify the semantic cause first.
- Native failure is not a reason to stop CPU/parser/resource work.
- Do not update canonical pixels unless the semantic change is understood and intentionally accepted.
- Do not add hosted CI.
- Do not create a new PR without explicit authorization.
- Do not merge on the user's behalf.
- Ask the human only for a genuine external blocker, destructive history operation, irreversible product/legal decision, unavailable credential/runtime requirement that prevents all useful work, or explicit merge/PR authorization.

## Stop condition for this review

PR #10 review hardening is complete from source inspection: both concrete rendering regressions found by review are fixed, profile CPU accounting can represent caller-measured renderer CPU separately, and the documentation set has been aligned with current capability/evidence boundaries.

The only pre-merge requirement left by this reviewer is **execution evidence on the exact final head** because the latest paint/profile/documentation commits were not run here. If those local gates pass and no new failure appears, there is no remaining source-reviewed PR #10 blocker. Leave the PR open for the human's final check and merge.
