# Next Agent Plan — PR #9 review handover and static-page rendering continuation

Date: 2026-10-17

## Current repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #9 — Add structured HTML table layout and parser corpus**.
- Base branch at review start: `main` at `a946a2325d57b9ffdd1df417b0cfe425b484b7e2` (PR #8 merge).
- PR branch: `codex/next-agent-plan-2026-10-17-after-pr8`.
- Review-start head: `c6013b7f18dbbc7349d09ef3194bd5a1d4ce4815`.
- Review documentation-drift commit: `9b2f06e792bb859cb303cc77c348de4b3cd80735` — `docs: remove stale pre-integration layout wording`.
- This file is the final PR #9 review handover on the same branch.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless the human explicitly authorizes it.
- Do not create a second PR and do not merge PR #9. The human will perform the final check and merge.

This handover supersedes the stale pre-review instruction that said the branch had not been published and implementation must stop merely because no PR existed. PR #9 is already open, and the human explicitly requested this review and authorized additional commits to this PR.

## Review target, invariants, and outcome

The review covered correctness, malformed/adversarial robustness, runtime complexity, temporary and retained memory behavior, cross-layer geometry propagation, benchmark/evidence provenance, and repository documentation drift across the full PR #9 slice.

No blocking executable regression was established in the new PR #9 Rust changes during source review. Continue from the current architecture rather than rewriting it speculatively.

Preserve these invariants:

1. DOM/style/layout/paint remain platform-neutral and contain no OS/GPU ownership.
2. Layout remains iterative for untrusted DOM depth; do not replace explicit work stacks with recursive traversal.
3. Text line selection never splits UTF-8, grapheme guards, or shaped clusters; bidi visual ordering happens after logical line selection.
4. Every text fragment carries one explicit baseline through paint/scene/GPU; renderer code must not silently derive a conflicting per-face baseline.
5. Relative positioning changes emitted coordinates but not the normal-flow slot of following content.
6. Margin collapse preserves the greatest positive and most-negative adjoining components; borders/padding/content/formatting-context boundaries must stop collapse when later implemented.
7. Selector indexing is candidate discovery only. Exact selector matching, specificity, source order, and declaration order remain authoritative.
8. Table layout consumes recovered DOM structure; parser recovery and layout formatting remain separate algorithms.
9. Temporary caches/scratch must be bounded by the current pass/document and dropped or explicitly trimmable. Do not introduce persistent caches without invalidation and memory ownership.
10. Native/macOS evidence is commit-specific. Do not extend a successful earlier capture to a later unexecuted head.
11. No hosted CI, no new PR without explicit human instruction, and one coherent concern per commit.

## Implementation reviewed

### Tag-open and end-tag-open recovery

`fcb5cb4c5f10f4e11f13aba67c1c854f460b78ad` fixes the device-independent tokenizer gap recorded in the PR #8 handover. Data-state `<` only enters a start tag before ASCII alpha; invalid tag-open input emits literal `<` and reconsumes following data. After `</`, ASCII alpha begins an end tag, `>` is ignored as the missing-name case, EOF emits literal `</`, and other tested characters are consumed as omitted bogus-comment content through `>`.

Focused tests cover ASCII whitespace, `!`, `>`, non-breaking space, EOF, invalid start-tag openers, and malformed table-context end tags without disturbing foster order. The parser remains a bounded tokenizer/tree-builder subset; processing instructions, full comment tokens, insertion modes, active formatting reconstruction, templates, foreign content, and many malformed cases remain open.

### Line-planner performance and memory

`0d634a1363f0bab34f9a4a2f1f3eac12e8b5eb1f` streams Unicode break opportunities and introduces reusable `TextLinePlanScratch` buffers for ordered clusters, prefix widths, boundary maxima, and output lines. The scratch reports reserved vector-buffer capacity and supports explicit trimming. Layout later scopes its larger `LayoutTextScratch` to one layout pass, so the largest text node can retain capacity only until that pass is dropped.

The convenience planner still owns/returns its result vector, while the hot integration path reuses caller-owned scratch. No allocator-count, RSS, or fragmentation result is implied by the structural reduction. Keep those distinctions in future evidence.

### Shared baselines and Unicode wrapping

`67f891b18d6552421449edc1d855fcd2106beb9f` makes the shared baseline contract real layout/paint/GPU geometry. `TextFragment`, paint commands, and the renderer carry the same absolute baseline; fallback runs no longer independently derive a line baseline. Inline images currently use their bottom edge as the baseline.

`744e4ca66766c9323140e807ec0823a9d04e78a2` integrates the cluster-safe Unicode 15.0 planner into layout, reuses per-pass scratch, replans text that cannot legally fit the remainder of a partially occupied line, and applies bidi visual ordering within each selected logical line. Grapheme ranges provide guards when a shaping backend lacks a usable glyph cluster. Current whitespace collapsing intentionally covers only TAB/LF/FF/CR/SPACE rather than full CSS Text whitespace modes.

These commits have stronger native provenance than the final PR head: the recorded baseline/Unicode integration work successfully refreshed/verified the relevant macOS captures and then passed ordinary native smoke at those commits. Later PR #9 geometry/features must not inherit that claim automatically.

### Margin collapse, sizing, alignment, and relative positioning

`c6ef31c58d47cd15c5203f68a8c6d65ea1c1d62f` replaces pairwise sibling-only collapse with a `MarginStrut` plus iterative block contexts for supported sibling, parent/child, and empty-block chains. `f2fc2b704147fb1f91eabec48a9b6df9185fc7f2` adds min/max content sizing, intrinsic replaced-element constraints, and visible overflow page extents. `e1e63de69afca2e1a56c46b407b9a29ae58fdce0` adds inherited left/center/right line alignment without per-line allocation. `3a96b1c359b102791f3f69e031b193870a7a3c58` accumulates block-relative output offsets so deep relative nesting does not repeatedly translate already-emitted descendant vectors.

Relative output coordinates propagate to text/image/box fragments and therefore to paint/link hit geometry; following normal-flow positions remain based on unshifted flow coordinates. Final page extent scans emitted rects so positive translated overflow remains reachable in the current document-size model.

Known limits remain intentional: zero-border margin-collapse assumptions, no clearance/BFC model, no overflow clipping/scroll containers, only pixel/zero sizing values in the supported subset, no inline relative positioning, no absolute/fixed/sticky positioning, and no text-align start/end/justify.

### Descendant and child selectors

`f020bf2f0757d467701fe304179337a46e02d672` extends the existing compound subset with descendant and child chains. The temporary index still keys the rightmost compound only, and every candidate executes the complete document-aware matcher before cascade. Matcher ancestry/state vectors are reused throughout one style pass and are dropped afterward; no ancestry fields are added to high-cardinality DOM nodes.

The adversarial depth benchmark reaches 1,024 ancestors and correctly presents the result as a one-host synthetic observation, not a universal threshold or memory result.

### Structured HTML table layout

`c7525b2aee076f2acc5552b00adcef432f168fd9` adds a bounded structural HTML-table algorithm without conflating it with parser recovery or claiming CSS table conformance.

The implementation:

- counts the greatest visible direct cell count among rows in the current table while skipping hidden subtrees and nested tables;
- divides the table's existing block content width equally among those columns;
- keeps table/row state in flow-owned vectors scoped to one layout pass;
- places sibling cells at one row origin and advances the row by its tallest cell;
- restores width, text alignment, relative-output offsets, and block state at cell exit;
- keeps nested table stacks distinct;
- preserves following normal-flow content below the finished table;
- gives `th` the current centered/bold user-agent defaults.

The prepass is an additional linear traversal of the table subtree for this subset. It allocates no persistent per-node table metadata. The synthetic benchmark covers 16 through 1,024 cells but does not measure allocator counts, retained capacity, RSS, real font shaping, or intrinsic table sizing.

HTML table roles are structural in this implementation. `display:none` hides nodes, but CSS `display: table-*` remapping and changing an HTML `td`/`th` into a different formatting role are not implemented. `rowspan`, `colspan`, intrinsic/percentage/column sizing, borders/spacing/collapse, table wrapper/caption rules, and table-specific direction/background behavior remain open.

### Malformed-table structural corpus

`ab8ac6d2ac522ef2e9daa9fd8efe0fad1e8a6061` adds twelve fixed malformed-table strings plus sixty-four deterministic generated 32-token sequences. The test checks reachability, acyclic child/sibling traversal, parent-link consistency, and expected table section/row/cell/column parent relationships.

The corpus is deterministic structural hardening, not html5lib equivalence and not coverage-guided fuzzing. Its simple `visited.contains` checks are test-only and operate on small bounded fixtures; they do not affect parser production complexity.

## Performance and memory review

The PR adds useful measurements without overclaiming them:

- line planning: streamed opportunities plus caller-owned reusable scratch; vector capacity is observable, allocator/RSS is not;
- integrated Unicode layout: synthetic fixed measurer, fragment-count/timing evidence only; more legal breaks can intentionally increase fragment count;
- selector combinators: candidate matcher work can grow with ancestor depth × selector-chain length, while reusable vectors bound allocation churn within a style pass;
- text alignment: shifts finalized line fragments in place and adds no separate alignment scratch;
- relative positioning: two `f32` output offsets take `ComputedStyle` to 108 bytes on the recorded arm64 target; latest depth-1,024 synthetic relative case was close to the static case after accumulated-offset optimization;
- tables: one extra table-subtree counting pass plus the normal layout visit, with table/row/cell-index vectors scoped to the layout pass.

Do not turn any of these into process-memory, allocator, GPU-time, cross-machine, or broad-site claims. Multi-document/tab retained memory remains unmeasured.

## Documentation review

The repository's README, system overview, DOM/HTML architecture, render pipeline, GPU boundary, testing strategy, performance charter, roadmap, table evidence, selector evidence, native evidence, margin-collapse evidence, Unicode-line evidence, and current handover were reviewed against the implementation.

Review commit `9b2f06e792bb859cb303cc77c348de4b3cd80735` fixes a concrete contradiction in `docs/architecture/03-render-pipeline.md`: an old sentence still described whitespace/word-based line layout that vertically centered glyphs and lacked shared baselines even though later paragraphs correctly documented consumed Unicode planning and explicit baselines.

Other high-level documents already describe the active subsets conservatively. Omissions were not rewritten merely to duplicate the roadmap. Native evidence correctly distinguishes checked-in historical captures from later heads whose launcher/capture failed.

## Verification provenance and final-head boundary

The PR author recorded successful platform-neutral checks on the final implementation/test state before the review-only documentation commit:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-layout html_table_rows_share_columns_and_use_the_tallest_cell_height -- --nocapture
CARGO_NET_OFFLINE=true cargo test -p acro-html malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry -- --nocapture
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
```

The author also recorded that `cargo fuzz` was unavailable. Final table/native capture did not succeed: LaunchServices returned `NSOSStatusErrorDomain -10822`, and a separate direct-binary attempt hung before producing a capture. No final-head native table screenshot is claimed.

This reviewer environment is Linux and has no `cargo` or `rustc` on PATH, and it has no macOS/Metal runtime. The reviewer performed source/diff/algorithm/ownership/documentation review only. Review commits are documentation-only. Do not represent the author's earlier results as a fresh execution of the final review head.

## Required final pre-merge check

Run from the final PR #9 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-paint
CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu

CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Expected properties:

- no hosted workflow exists;
- deterministic trace matches the checked-in fixture;
- table and parser corpus regressions pass;
- ordinary verification does not rewrite tracked evidence;
- benchmark output remains observational rather than a pass/fail threshold;
- working tree is clean.

When the native renderer is available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

Because final-head table/native verification was not obtained during implementation, inspect any pixel delta semantically. Never regenerate canonical images merely to make smoke pass. Earlier successful baseline/Unicode native captures are not proof of the later margin/min-max/selector/alignment/relative/table head.

# Continuous next-agent execution plan

After PR #9 is merged, fetch the newest `origin/main`, create a fresh branch, reread `AGENTS.md`, `docs/agents/MASTER_AGENT_PLAN.md`, this file, and the relevant architecture/performance/testing/evidence documents. Execute all safe reachable stages continuously. Do not ask the human/reviewer to choose routine internal APIs, data structures, test cases, naming, benchmark shapes, or commit boundaries.

A native-capture failure blocks only acceptance that genuinely requires fresh native pixels. It is not a reason to stop device-independent parser/style/layout/paint work.

## Stage 0 — establish the post-merge baseline

Before code changes:

- confirm fresh `main` contains PR #9 exactly once and the working tree is clean;
- run the platform-neutral local gate and targeted text/style/layout/table tests;
- retry ordinary native smoke once if macOS is available and record the exact launcher/direct-binary outcome;
- state the target, invariants, non-goals, evidence, and stop condition in the first commit/handover notes.

Do not regenerate evidence at this stage.

## Stage 1 — evolve the HTML table grid without unbounded memory

### Goal

Advance ordinary-page table compatibility while keeping one bounded, iterative table algorithm.

### Work

1. Add explicit cell-grid occupancy needed for `colspan` first, then `rowspan` if the same representation can support it cleanly.
2. Parse span attributes through standards-bounded integer rules. Malformed/zero/huge values must not allocate huge vectors or create unbounded column counts.
3. Keep the occupancy structure scoped to one table/layout pass; measure its retained capacity on representative and adversarial span fixtures.
4. Preserve nested-table isolation and DOM source order.
5. Keep parser table recovery separate from layout grid construction.
6. Continue treating CSS table-role remapping, intrinsic auto sizing, border collapse, and column sizing as separate later concerns rather than mixing all table standards into one patch.

### Tests/evidence

At minimum cover mixed `colspan`, later rows with fewer/more occupied columns, bounded large span attributes, `rowspan` interaction if implemented, hidden cells, nested tables, wrapped text, following flow, and maliciously large span strings. Extend `table_layout` with one span-heavy shape and report timing/capacity without creating thresholds.

If span support cannot be made bounded without a larger table-grid design, keep `colspan`/`rowspan` explicitly unsupported and proceed to Stage 2; do not add a partial implementation that risks memory amplification.

## Stage 2 — add the first durable border/box-model slice

### Goal

Make ordinary boxes and tables visually useful without exploding `ComputedStyle` size or painting complexity.

### Work

- introduce a narrow border representation with measured per-style storage cost;
- start with deterministic solid borders and explicit widths/colors before broader styles/shorthands;
- include border widths in used box geometry and visible overflow;
- make nonzero borders stop parent/child/empty margin collapse where CSS requires it;
- emit border paint commands through the backend-neutral display list rather than renderer-only special cases;
- reuse existing rectangle GPU primitives where semantically correct;
- keep unsupported border styles documented rather than approximated silently.

Bind content/padding/border/margin coordinates numerically in layout/paint tests. If native capture works, add a small canonical fixture and inspect exact pixels; if it does not, complete CPU geometry/paint evidence and continue safe work.

## Stage 3 — complete more of the inline formatting contract

Build on the now-shared baseline rather than creating per-feature y nudges. Prioritize:

- inline padding/margins/borders once the border representation exists;
- `vertical-align` values needed for text/replaced inline content;
- durable inline-box/line-box fragments that can later support selection/caret geometry;
- preservation of shaped clusters/source ranges and bidi visual order;
- no recursive traversal and no per-glyph heap objects.

Measure fragment growth and scratch capacity on mixed-font/bidi/image/inline-box documents. Keep editing/grapheme navigation separate from line-breaking semantics.

## Stage 4 — broaden sizing and overflow for real static pages

Add only sizing behavior with clear containing-block ownership:

- percentage widths/min/max values where containing block size is definite;
- `auto` behavior needed by ordinary blocks/replaced content;
- border-aware box dimensions from Stage 2;
- overflow clipping/scroll-container foundations only after scroll ownership and hit testing can remain coherent.

Do not introduce general positioned-layout containing blocks, floats, flex, or grid until normal-flow size invariants are explicit and tested.

## Stage 5 — continue CSS selector/value growth when rendering needs it

Descendant/child matching is sufficient for the current measured index. Add sibling combinators, attribute selectors, pseudos, or more values only when a representative page/feature requires them. Candidate discovery must remain separate from exact matching, and selector scratch/index memory must remain pass-scoped until incremental invalidation exists.

Re-run the depth/index benchmark whenever selector semantics materially change; do not optimize the index recreationally.

## Stage 6 — parser compatibility and corpus hardening

Continue device-independent parser work in parallel with rendering:

- make remaining tokenizer/insertion-mode boundaries explicit;
- add active formatting reconstruction prerequisites using standards-defined state;
- broaden malformed-table corpus cases beyond structural parent invariants;
- add html5lib-derived/local standards fixtures where licensing/provenance permits;
- introduce coverage-guided fuzzing only when the tool is actually available, with bounded corpora and reproducible crash cases.

Preserve the checked foster-predecessor optimization unless whole-document evidence justifies a different DOM representation.

## Stage 7 — bounded asynchronous page resources

Create the document/page resource owner above `acro-image` before networking is wired into decoding. Required contracts remain navigation generation identity, encoded-byte caps/backpressure, bounded decode concurrency, cancellation, immutable completion publication, layout invalidation, aggregate decoded CPU budget, GPU-copy ownership/eviction, and deterministic in-memory tests.

Do not put URL/network policy into `acro-image`.

## Stage 8 — browser/profile memory budgets and tab lifecycle

Before browser-level memory-efficiency claims, add explicit owned-capacity accounting for active/background/suspended/discarded documents and representative 1/10/50-tab scenarios. Define which DOM/style/layout/scene/font/image/GPU resources survive each lifecycle state and which are released on pressure. Keep owned bytes distinct from allocator RSS and driver/GPU memory.

## Decision defaults — avoid reviewer back-and-forth

- Choose the smallest durable standards-compatible design that preserves current invariants.
- Prefer deterministic correctness and bounded memory over feature breadth.
- For performance-motivated complexity, measure representative before/after workloads first.
- Prefer fewer allocations/copies and contiguous pass-scoped storage when correctness is equivalent.
- Use mature pure-Rust dependencies only behind narrow Acrolium-owned boundaries when they materially reduce standards risk.
- Do not weaken tests, golden comparisons, or resource bounds to make a change pass.
- When visual output changes, identify the semantic cause before updating any canonical evidence.
- Keep one coherent concern per commit and continue immediately to the next safe stage.
- Ask the human only for a genuine external blocker, destructive history action, unavailable credential/private resource, irreversible product/legal/security choice, or native evidence that is truly required after all safe platform-neutral work is exhausted.

## Stop rule

Treat all stages as one continuous task rather than approval gates. Before every stop, commit an updated `docs/agents/NEXT_AGENT_PLAN.md` containing exact commits, checks actually executed, checks not executed, measured before/after evidence, known limitations, why work stopped, and the exact next continuation point. Never leave a stale instruction that asks a future agent to wait for a PR that already exists or has already merged.

## Why this review stops

PR #9 review is complete at the source/algorithm/documentation level. Remaining pre-merge work is final-head execution on a Rust/macOS-capable environment, not an unresolved architecture decision. The human explicitly reserved the final check and merge.
