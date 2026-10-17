# Next Agent Plan — Inline Closing-Edge Follow-up

Date: 2026-10-17

## Repository / PR state

- Repository: `acolium/acolium-dev`.
- PR #10 — [Extend static rendering, parser recovery, and bounded resources](https://github.com/acolium/acolium-dev/pull/10) — **MERGED** at `16c05d9b142a6b3c59241e9958f99d7eb3822da3`.
- The current branch `codex/next-agent-plan-2026-10-17-after-pr10` was created from the fetched `origin/main` at that exact commit.
- Local commits: `6ddfd99` — `style: format profile accounting assertion`; `035d58f` — `layout: reserve closing inline edges during line fitting`; `b3f0d52` — `docs: record inline closing-edge handover`.
- The PR #10 review history recorded closing inline edges as a follow-up limitation. PR #10 is merged, and the live open-PR query returned no open PRs; this change therefore uses a follow-up PR rather than another commit on PR #10.
- Follow-up PR: [#11 — Fix inline closing-edge line fitting](https://github.com/acolium/acolium-dev/pull/11). It was created against `main` from branch `codex/next-agent-plan-2026-10-17-after-pr10`. Initial post-create verification observed head `b3f0d52abb156c62226bb4d206200f1fc3e59110`, state OPEN, mergeability CLEAN/MERGEABLE, no review decision, and no hosted checks. This handover records that initial publication; its documentation-only update advances the PR head once, which must be re-verified.
- The user has authorized PR submission and requires work to stop after submission until reviewer review and merge. Do not proceed to Stage 2 until the follow-up PR is merged; then fetch latest `main`, create a new branch, and reread this plan.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless the human explicitly authorizes it.
- Do not merge any PR. The human performs the final review and merge.

## Stage 1 outcome

The inline closing-edge follow-up is implemented. The line planner can constrain the final logical line independently from the first-line remaining width. Layout looks ahead through trailing collapsible whitespace and consecutive inline-close events, sums each active wrapper's right margin/padding/border once, and supplies that budget before selecting text line breaks. Final inline-image placement uses the same close-edge budget. The existing close operation consumes the same right-edge advance helper. No selected glyphs are clipped or shifted after planning.

Deterministic coverage includes text-only, nested wrappers, trailing collapsible whitespace, mixed bidi/shaped text with a combining cluster, inline image near wrapper close, and zero-width unbreakable progress. Before the fix, three of the four initial `inline_closing` regressions failed on merged `main`; the fourth already passed. A later trailing-whitespace case exposed the first-line-plus-final-line interaction and was fixed before final verification.

Known limits remain: full CSS inline formatting, empty decorated inline boxes, and complete block-in-inline splitting are not implemented. Native pixels are unverified for this change because LaunchServices failed before capture.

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

## Verification and evidence

- Baseline was merged `main` at `16c05d9`. Its `acro-layout` suite passed 66 tests. Before implementation, three of the initial four closing-edge regressions failed (text-only, nested, bidi/shaped); the zero-width unbreakable case passed. The inline-image regression was added and passed after the fix, but was not run against baseline.
- After implementation, `CARGO_NET_OFFLINE=true cargo test -p acro-text` passed 21 tests and `CARGO_NET_OFFLINE=true cargo test -p acro-layout` passed 72 tests.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed on the final code and style commits. It runs formatting, workspace check/test, Clippy with warnings denied, and the no-hosted-CI assertion.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; the basic trace matched and no canonical visual baseline was changed.
- The inline benchmark used the same machine and shared Cargo target at baseline and after the fix. Baseline `16c05d9`: 654.078 µs/layout. Post-change: 653.824 and 657.717 µs/layout. Every run reported 768 text fragments, 271 box fragments, 96 images and 352/160 bytes in the two selected inline scratch buffers. The sub-percent spread supports no speed claim.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` was attempted. LaunchServices returned `kLSServerCommunicationErr` (-10822) before capture; tracked pixel evidence was not updated.
- Merged `main` also had one existing `acro-profile` assertion that failed `cargo fmt --check`. Commit `6ddfd99` isolates its formatting correction; the full local gate passed after that commit.
- No hosted CI was added. No profile example or table benchmark was needed for this layout-only stage.

The evidence is platform-neutral except for the failed native launch attempt. Do not claim current-head native pixel verification.

## Next work after the follow-up PR merges

Stage 1 is complete and locally verified. The follow-up PR must receive the user's reviewer check and merge before any later stage begins. After merge, fetch latest `main`, create a new branch from it, and reread the current plan. Then proceed with the stages below as one continuous program, stopping only for the user's PR review/merge boundary or a genuine blocker.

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

## Stop condition

Stage 1 is complete, and PR #11 is open for review. Push this handover update, verify the resulting remote head and PR state, then wait for the human's reviewer check and merge. Do not continue to Stage 2 while PR #11 is open or unmerged. After it merges, start a fresh branch from latest `main` and reread this plan.
