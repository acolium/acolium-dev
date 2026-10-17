# Next Agent Plan — PR #7 Review Handover

## Current repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #7 — Harden style indexing and foster cursor coverage**.
- Base branch/head when this review began: `main` at `8cbeb3cce551c17d5b4640c2a45393db3cbf464d` (PR #6 merge).
- PR branch: `codex/next-agent-plan-2026-10-17-after-pr6`.
- PR #7 review-start head: `54244667c7849251d5f1b9a5ae91514f8d97f722`.
- Original implementation commits:
  - `c438d2d0fc488d71bca6cc5b201712fa3b9ffbf9` — `style: align index work with elements`.
  - `43cc0213cad687443fd3fbf9ae4e179e7bcf467a` — `html: cover foster cursor boundaries`.
  - `54244667c7849251d5f1b9a5ae91514f8d97f722` — `docs: hand over style and parser follow-up`.
- Review documentation commit: `143a5ba132741df4e7f05f903c2cf49d62bd6dcc` — `docs: align project status with PR 7`.
- During the review, an empty root file named `__do_not_create__` was accidentally committed as `b427ee4b11046b18e13cc626e2875155ab117b07`. It was immediately removed without force-pushing in `56b17c995ba29c78d66466570d5e345bf8f13efa` (`chore: remove accidental empty file`). There is no net file diff from those two commits. Do not copy or preserve that artifact in future branches.
- This file is the final review handover commit for the same PR branch.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless a human explicitly authorizes hosted CI.
- Do not create another PR without explicit human instruction. After PR #7 merges, fetch `origin/main` and create new work from the fresh merge head.

This plan supersedes the stale pre-review handover that described PR submission as a future action and instructed agents to wait while the now-existing PR was open. The user explicitly authorized this review and additional commits to PR #7.

---

## Review target and invariants

The review covered correctness, malformed/adversarial robustness, runtime cost, temporary/retained memory behavior, benchmark provenance, and documentation drift for the PR #7 style-index and parser-test changes.

Preserve these invariants:

1. Style indexing is a candidate-discovery optimization only. `Selector::matches`, highest matching specificity per rule, source order, declaration order, and full-scan fallback remain authoritative.
2. The style index remains scoped to one `compute_styles` pass. Do not create persistent document/global selector caches without explicit invalidation ownership and measured memory evidence.
3. Parser foster insertion keeps the compact DOM representation. Every cached predecessor must be revalidated against the current parent/table/reference before O(1) insertion.
4. Do not add a previous-sibling field to every DOM node merely to optimize parser foster insertion unless whole-DOM measurements demonstrate a net benefit.
5. Text APIs remain backend-neutral and preserve UTF-8 source byte ranges, shaped clusters, font-face identity, and bidi direction.
6. Layout may consume Unicode break opportunities only when the chosen byte offset is also a complete shaped-cluster boundary.
7. Exact-pixel/native evidence is commit- and platform-specific. Never regenerate baselines merely to make changed geometry pass.
8. Performance and memory claims require the corresponding measurement. Structural allocation removal may be described structurally; it is not a measured allocator/RSS result.
9. No hosted CI and no new PR without explicit human authorization.

---

## PR #7 implementation review outcome

No blocking executable correctness defect was established during this review. The implementation should continue from the current architecture rather than being redesigned.

### Style index activation

`author_styles` now counts element nodes during the document pass it already performs to locate/parse author styles. The index gate uses `rule_count * element_count` rather than `rule_count * Document::len()`, so text nodes do not spuriously justify index construction. This does not add another full DOM traversal.

The text-heavy regression is internally consistent: 512 rules, 5 elements and 257 text nodes produce 2,560 rule/element pairs while the old node-count estimate was 134,656. The old path crossed the index threshold; the new path remains a scan workload.

The 65,536 threshold was retained after the same-host sparse/dense matrix was rerun. The evidence does not claim a universal threshold or cross-machine timing guarantee.

### Borrowed selector bucket keys

`RuleIndex<'rules>` stores `&str` keys borrowed from the parsed rules instead of allocating cloned `Box<str>` keys. The index and `rules` borrow the same externally owned `Vec<Rule>` for one style pass; this is not self-referential ownership and the rules are not mutated while the index exists.

This structurally removes the distinct bucket-key string clones, but hash-table/vector allocation remains. Allocator bytes, peak owned memory, process RSS, and allocator fragmentation were not measured. Do not turn the structural observation into a numerical memory claim.

### Duplicate candidate handling

Each selector is indexed under one sufficient key: first ID, otherwise first class, otherwise tag, otherwise universal. A matching selector therefore remains discoverable through at least one bucket. Candidate rule IDs are eventually ordered and deduplicated, and every returned candidate still passes the original matcher before cascade candidates are emitted.

When raw accumulated IDs reach the density boundary, PR #7 now merges and deduplicates them before deciding whether the **unique** candidate set is genuinely dense. This avoids an unnecessary full scan when the same rules arrive from many overlapping id/class/tag buckets.

For an index accepted by `is_selective`, each individual bucket is below half the rule count. Before an intermediate dedup/fallback, the candidate vector's logical length therefore remains below one rule count; `Vec` capacity and allocator overhead are not bounded by that logical-length statement and remain unmeasured.

The duplicate-candidate benchmark improved from a recorded 55,493.042 µs median to 20,653.318 µs on the same Apple M1 Pro run, but it remains a costly high-class-token workload. Do not generalize this to selector lists or claim the workload is now cheap.

### Estimator caveat for future DOM mutation work

The current element count comes from all `NodeKind::Element` entries in the document arena. Parser-produced documents currently attach their normal element nodes, so this matches the benchmark/production-shaped workloads reviewed here. `Document` can nevertheless create an element that a caller never attaches; such a detached arena node can make the estimate an upper bound on actual resolver applications.

This affects only the scan/index performance choice, not selector/cascade output. Do not add a second traversal merely for this edge today. Revisit connectedness-aware author-style participation when DOM removal/reparenting and incremental style invalidation become real contracts, because detached `<style>` semantics will need a principled solution at that point.

### Foster-cursor tests

PR #7 changes no parser production behavior. It extends deterministic coverage around the predecessor cursor introduced previously:

- nested table content changes both the foster parent and table, proving a stale `(parent, table, predecessor)` tuple is not reused;
- long table whitespace remains inside table structure while 128 comment-separated non-whitespace runs are fostered before the table in source order;
- test-only instrumentation records the expected fallback scans/traversed sibling links.

The existing fast path still validates adjacency before linking and falls back to general checked insertion when the cached predecessor cannot be used.

These tests do not prove full WHATWG table insertion. The parser still lacks complete insertion modes, active formatting reconstruction, template/foreign-content behavior and broad fuzz/corpus coverage.

---

## Performance and memory evidence reviewed

The PR author recorded optimized measurements on Apple M1 Pro, arm64, macOS 14.7.1 using nine-sample medians with HTML document construction outside the timer and public `compute_styles` inside it.

Important recorded observations:

- text-heavy 512-rule / 5-element / 257-text-node case: 267.364 µs before → 216.631 µs after;
- duplicate-candidate 512-rule / 134-element case: 55,493.042 µs before → 20,653.318 µs after;
- sparse matrix: no material evidence supporting a threshold change;
- universal/tag dense cases: no supported speedup claim;
- key clones are removed structurally, but allocator bytes/peak owned memory are unmeasured;
- `xctrace` was unavailable and `/usr/bin/time -l` was denied in the author's environment, so no allocator/RSS substitute is claimed.

`docs/evidence/style-matching-baseline.md` is the detailed evidence source. Treat its timings as observations for the listed host/profile/workloads, not regression thresholds.

---

## Documentation drift fixed during review

Review commit `143a5ba132741df4e7f05f903c2cf49d62bd6dcc` updates:

- `docs/architecture/02-dom-and-html.md` — describes the full checked foster tuple/revalidation and replaces the stale future task to "bound" an already-bounded repeated-insertion path with broader malformed-table corpus/fuzz work;
- `docs/evidence/html-parser-conformance.md` — scopes the record through PR #7, labels the new cursor cases correctly, and keeps their 39-test result commit-scoped;
- `docs/performance/00-performance-charter.md` — distinguishes genuinely dense **unique** candidates and records element-based activation/borrowed keys/dedup semantics;
- `docs/roadmap/00-roadmap.md` — changes current status from PR #6 to PR #7 and reflects the new parser/style hardening without claiming allocator results;
- `docs/testing/00-testing-strategy.md` — records text-heavy/overlap benchmarks, expanded foster regressions, and the remaining absence of fuzz/allocator measurements.

`README.md`, the system overview, the current render-pipeline architecture, native evidence, line-break evidence and inline-baseline evidence were also re-read. They remain compatible with PR #7: no rendered-geometry capability changed, Unicode line breaks are still exposed but not consumed, and shared mixed-font baselines are still unimplemented.

---

## Verification provenance

### Verification recorded by the PR author before review-only follow-up

The PR description/handover records these successful checks for the executable implementation (Rust source is unchanged after the implementation commits):

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — workspace tests, Clippy and no-hosted-CI assertion passed;
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched;
- `CARGO_NET_OFFLINE=true cargo test -p acro-style` — 22 unit tests and 0 doc tests passed;
- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — 39 unit tests and 0 doc tests passed;
- `CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching` — completed; matrix/special cases recorded in evidence;
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed;
- native capture was not run for PR #7; no native baseline changed.

### Verification performed by this reviewer

This reviewer environment has no `cargo` or `rustc` installation and no usable macOS/Metal runtime. I performed source/diff/ownership/algorithm/documentation review and checked GitHub branch/PR state. Review changes after the implementation head are documentation-only except the accidental empty-file create/delete pair, which has no net tree effect.

Do **not** represent the author's earlier Cargo/benchmark results as a fresh execution of the final review head. The final checker should run the commands below.

---

## Required final pre-merge verification

Run from the final PR #7 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout

CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Expected properties:

- no hosted workflow exists;
- style output/cascade tests remain unchanged while text-heavy index activation and overlapping-candidate tests pass;
- HTML cursor-boundary tests pass with source order intact;
- render smoke leaves its checked-in trace unchanged because PR #7 does not intentionally change rendered geometry;
- the style benchmark remains observational; investigate a major unexplained regression rather than editing recorded numbers blindly;
- the working tree is clean after ordinary verification.

When the macOS native renderer is available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

PR #7 has no intended pixel change. Ordinary native smoke should leave tracked native evidence unchanged. If LaunchServices still fails, record that exact result and do not claim an unobserved direct-binary run as verification.

---

# Continuous next-agent execution plan

After PR #7 is merged and `main` is freshly fetched, execute all safe reachable work continuously. Do not ask the user/reviewer to choose routine internal APIs, data structures, test cases, benchmark shapes, naming, or commit boundaries. Use the standards/contracts/tests to decide those details, keep one coherent concern per commit, and update evidence/documentation with behavior.

A native-capture failure blocks only changes whose acceptance genuinely depends on native pixels. It is **not** a reason to stop all platform-neutral rendering work.

## Stage 1 — finish the shared inline baseline contract

### Goal

Use the ascent/descent retained in `ShapedText` to give all inline text fragments on one line a coherent shared baseline across font sizes, bold/italic faces and fallback fonts.

### Required work

1. Read CSS Inline Layout line-box/baseline rules for the currently supported subset before choosing the line metric formula. Do not invent an incompatible permanent rule merely because the current renderer is simple.
2. Separate natural font ascent/descent from used `line-height` leading. Keep leading distribution explicit in the line-level data/algorithm.
3. Compute line-level extents once from participating inline fragments instead of vertically centering each shaped fragment independently.
4. Make the GPU renderer consume the layout-provided baseline/position contract rather than silently deriving a conflicting per-face baseline.
5. Preserve shaped glyph IDs, clusters, source ranges, run direction, font identity and link/image ordering.
6. Include replaced inline images in line extents with an explicit current-subset baseline rule rather than special-case pixel nudges.

### Deterministic tests

At minimum cover:

- 12px + 16px + 24px text on one line;
- regular/bold/italic mixtures;
- a primary + fallback font run;
- explicit `line-height` greater than natural metrics;
- combining-mark text;
- inline image adjacent to text;
- bidi runs that share a logical line.

Bind baseline equality/relative positions numerically in layout tests rather than relying only on screenshots.

### Evidence gate

Run targeted text/layout/GPU tests and render trace comparisons. If native capture works, inspect all changed canonical captures before any baseline update. If native capture does not work, complete any line-metric helpers/data contracts/tests that do not change accepted rendered geometry, then continue to Stage 2/3 safe work instead of asking the user whether to proceed.

## Stage 2 — integrate Unicode line breaking without splitting shaped clusters

### Goal

Move from whitespace-only wrapping toward the existing Unicode 15.0 line-break opportunities while preserving shaping and bidi source mapping.

### Algorithm contract

- Break candidates originate from `acro_text::line_break_opportunities` source byte offsets.
- A break is usable only at a UTF-8 boundary and at a boundary between complete shaped clusters for all runs covering that source position.
- Allowed breaks choose the last fitting usable opportunity; mandatory opportunities terminate the line regardless of remaining width.
- Never split a combining cluster, emoji ZWJ sequence, shaped ligature/cluster or source byte sequence.
- Preserve bidi visual run ordering after source ranges are split; do not reinterpret visual offsets as source offsets.
- Overlong unbreakable content must make forward progress deterministically. Define overflow/forced-progress behavior explicitly and test it; never loop on the same source range.
- Keep caret/grapheme editing semantics separate from line breaking.

### Tests

Add deterministic cases for:

- CJK without spaces;
- opening/closing punctuation;
- combining sequences;
- emoji/ZWJ;
- a long Latin token/URL;
- mixed LTR/RTL text;
- mandatory newline behavior where represented by the current text pipeline;
- narrow viewports forcing multiple consecutive breaks;
- preservation of every source byte exactly once across produced fragments.

Prefer a pure break-planning helper with exhaustive/source-range tests before wiring geometry. This lets substantial platform-neutral correctness work continue even when native capture is unavailable.

### Evidence gate

Before accepting visual baseline changes, run trace/native comparison and explain every geometry delta. Do not regenerate baselines just because Unicode wrapping intentionally changes lines.

## Stage 3 — broaden representative HTML/CSS page rendering

After baseline/line-break foundations are coherent, increase ordinary-page coverage without jumping to browser chrome or JavaScript prematurely.

Prioritize standards-driven, independently testable pieces that unlock real static pages:

1. parent/child and empty-block margin collapse;
2. fuller inline box/line box construction required by text/images/links;
3. min/max width/height and overflow foundations;
4. basic positioning only after normal-flow invariants are explicit;
5. selector syntax growth (descendant/child combinators first) behind a matcher API that has the DOM context it needs rather than smuggling ancestry into `ElementData`;
6. more CSS values/properties only when layout/paint consumption is clear;
7. table layout as a separate formatting algorithm rather than conflating HTML table tree recovery with layout.

For every new rendering behavior, add a minimal deterministic fixture plus a representative multi-feature page fixture. Keep DOM/style/layout/paint dumps or traces capable of localizing regressions before screenshot inspection.

## Stage 4 — parser compatibility/corpus hardening

Continue the parser independently of native rendering:

- add remaining table insertion-location edge fixtures, active formatting reconstruction prerequisites, tokenizer state edges and foreign/template scaffolding only behind standards-defined state boundaries;
- introduce a local fuzz/property target when tooling exists, seeded from current RCDATA/script/table/entity fixtures;
- retain the compact DOM and iterative/untrusted-depth safety model;
- preserve the measured parser-local foster predecessor strategy unless a different design has whole-document evidence.

Do not interpret the current foster tests as full WHATWG conformance.

## Stage 5 — asynchronous page resource ownership above `acro-image`

### Goal

Create a bounded document/page resource lifecycle that can later support real URL loading without putting browser/network policy into the image decoder.

Required contracts:

- request/resource identity tied to a document/navigation generation;
- streamed encoded-byte cap and backpressure;
- response MIME/signature validation boundary;
- bounded decode queue and concurrency;
- cancellation on navigation/discard;
- immutable completed-resource publication to layout/paint;
- explicit invalidation event when dimensions/pixels become available;
- aggregate decoded CPU budget;
- GPU-copy ownership/eviction coordination;
- deterministic local/in-memory provider for tests.

Do not add networking directly to `acro-image`. Keep completion asynchronous at the owner boundary even if the first provider is local/test-only.

## Stage 6 — selector/index evolution only when semantics demand it

PR #7 completes the current measured optimization slice. Do not keep optimizing the index recreationally.

Revisit it when combinators/pseudos/invalidation metadata change candidate semantics or when representative profiling identifies style matching as limiting. At that time:

- keep candidate discovery separate from exact matching;
- account temporary/persistent bytes explicitly;
- handle detached/connected style ownership as DOM mutation semantics mature;
- benchmark realistic class/token distributions, not only synthetic sparse buckets;
- avoid persistent caches until invalidation correctness exists.

## Stage 7 — browser/profile memory budgets and tab lifecycle

Before making browser-level memory-efficiency claims, add deterministic ownership/accounting for active/background/suspended/discarded documents and 1/10/50-tab scenarios. State which DOM/style/layout/scene/font/image/GPU resources survive each state and which are released under pressure. Keep owned capacities distinct from allocator RSS and driver/GPU memory.

## Stage 8 — portability

Keep engine/platform contracts backend-neutral and isolate unsafe/native work. macOS remains the only runtime-verified platform. Study public framework architecture as allowed by repository policy, but do not claim Windows/Linux support until those systems are actually built and exercised.

---

## Stop / escalation rule

Treat all stages as one continuous task, not approval gates. When one bounded stage is complete, continue to the next safe reachable work without asking for permission.

Ask the user only for a genuine blocker defined by `AGENTS.md`: inaccessible credentials/private resources, an irreversible legal/product/security choice, destructive user/published-history action, repository write failure, contradictory authoritative requirements, or native evidence that is truly required for the only remaining behavior-changing work after all safe platform-neutral work is exhausted.

Before every stop, update and commit this handover with exact commits, checks actually run, checks not run, before/after evidence, known risks, why work stopped and the exact next continuation point.
