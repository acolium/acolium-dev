# Next Agent Plan — PR #6 Review Handover

## Current repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #6 — Advance parser, text, and style matching fidelity**.
- Base branch/head when this review began: `main` at `80a9514fe8bc23d0e4ca2b292e838741fbc0e649` (PR #5 merge).
- PR branch: `codex/next-agent-plan-2026-10-17`.
- PR #6 review-start head: `5f5aa09db62c7fb63be0690807d17f0efc62ca6d`.
- Review documentation commit: `93b41f68c18733375001e5d4d3e863e455a78070` — `docs: align project status with PR 6`.
- This file is the final PR #6 review handover commit on the same branch.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless a human explicitly authorizes hosted CI.
- Do not create another PR without explicit human instruction. After PR #6 merges, fetch `origin/main` and branch from the fresh merge before new development.

This plan supersedes the stale pre-review handover that said the branch had not yet been submitted and code work must stop while the PR was open. The user explicitly requested this review and authorized additional commits to this existing PR.

---

## Review target and invariants

This review covered correctness, malformed/adversarial robustness, runtime efficiency, retained/temporary memory behavior, verification provenance, and documentation drift for the PR #6 parser, text, and style work.

Preserve these invariants:

1. HTML/DOM/style/layout/paint/scene/GPU/platform ownership stays separated.
2. DOM node layout remains compact; do not add a previous-sibling field merely to accelerate parser foster insertion.
3. Parser fast paths must revalidate structural assumptions and fall back safely when a cached cursor is stale.
4. Text contracts remain backend-neutral and preserve UTF-8 byte offsets, shaped clusters, font identity, and direction.
5. Unicode line-break discovery and shaped clusters are separate contracts; layout may only break where both contracts permit it.
6. Selector indexing may reduce candidate discovery work, but the existing selector matcher, specificity, source order, and declaration order remain authoritative.
7. Performance indexes/caches must be bounded or scoped to explicit owners. Do not turn the current one-pass style index into persistent per-document state without invalidation and memory evidence.
8. Exact-pixel/native claims are commit- and platform-specific. Never update baselines merely to make a changed head pass.
9. No hosted CI.

---

## PR #6 implementation reviewed

The original six PR commits are:

- `b0d29a893e9b9533661413794f5eb34bae92bdc7` — `html: make whitespace classification explicit`.
- `a14000166dc4e4ecbe241b134f1d55198a2e01f4` — `html: bound repeated foster insertions`.
- `895acf644877eb7f8126b08643fcec8b33d2a7f1` — `text: retain backend-neutral font metrics`.
- `d460ab102fec1d3db34e8b585ca9d8724d85c3b9` — `text: expose Unicode line-break opportunities`.
- `abb67c6688452a504d4521bd2285b87f83a19af6` — `style: index selective author rules`.
- `5f5aa09db62c7fb63be0690807d17f0efc62ca6d` — `docs: hand over next browser fidelity slice`.

### HTML byte classification

The parser-owned `is_html_ascii_whitespace` predicate is exactly TAB, LF, FF, CR and SPACE and is used by the affected tag/name/attribute/end-tag paths. Deterministic tests cover the full 256-byte domain, all five accepted delimiter bytes, U+000B VERTICAL TAB rejection for RCDATA/script closing candidates, and vertical-tab retention in attribute names/unquoted values.

Important historical correction: Rust's current `u8::is_ascii_whitespace` already uses the WHATWG five-byte set and excludes U+000B. Therefore this PR is primarily an ownership/clarity/regression-pin change for the current Rust version rather than a demonstrated before/after behavior correction. Keep the parser-owned predicate because browser tokenization should not depend implicitly on a language-library classification contract.

### Foster-parent insertion

`Document::insert_before_with_predecessor` keeps the compact singly-linked DOM representation. It validates the same insertion invariants as general `insert_before`, then verifies that the caller-provided predecessor is still adjacent to the reference node before linking in O(1).

The parser caches only `(parent, table, predecessor)` and rechecks parent/table identity plus adjacency before reuse. A stale cursor cannot silently mutate the wrong chain; it falls back to the checked general insertion path. The deterministic 256-run malformed-table fixture records one initial predecessor scan / one traversed sibling link instead of 256 scans / 32,896 links while preserving source order. Sibling-table turnover is covered separately.

No blocking correctness flaw was established in this fast path during source review.

### Backend-neutral font metrics

`ShapedText` now carries `ascent` and `descent` in CSS pixels. Single-face shaping obtains them from the selected raster face; fallback shaping retains the greatest ascent/descent and line height across emitted faces. The record-size cost is documented: 32 bytes to 40 bytes on the measured 64-bit target, or 32 KiB for 4,096 records, excluding allocation/hash/vector overhead.

These metrics are not yet consumed for a shared line baseline. Current layout still vertically centers fragments and the macOS renderer derives a baseline per font run. Do not describe PR #6 as implementing mixed-font baseline alignment.

### Unicode line-break opportunity API

`acro-text::line_break_opportunities` wraps `unicode-linebreak` 0.1.5 and returns allowed/mandatory UTF-8 source byte offsets without reshaping or splitting text. Tests bind CJK opportunities, punctuation constraints, combining sequences, emoji ZWJ sequences, mixed-direction UTF-8 boundaries, and the mandatory end position.

The API is additive. Layout still chooses whitespace-only wrapping and must not split shaped clusters when line-break integration begins. Keep grapheme/caret semantics separate from line-break opportunities.

### Selective author-rule index

The new index is temporary to one `compute_styles` call. Each parsed selector contributes one rule reference to an id/class/tag/universal bucket; candidate rule IDs are sorted/deduplicated and every candidate still runs through the original selector matcher. The original specificity/source/declaration ordering remains the cascade authority. Dense candidate sets fall back to the original full scan.

The recorded Apple M1 Pro measurements show large improvements for sparse class workloads once the current threshold is crossed, while dense universal/tag workloads do not support a speedup claim. The evidence correctly avoids claiming allocator/RSS improvement.

Two follow-up opportunities remain:

1. **Activation estimator:** `compute_styles` currently gates index construction with `author_rules.len() * document.len()`. Selectors are actually applied only to element nodes, so text/document-heavy DOMs can overestimate matching work and construct the temporary index earlier than warranted. The existing benchmark reports actual element selector checks; the implementation gate is therefore intentionally called out rather than silently described as an exact rule-by-element estimate. Align the estimator with actual element work and re-run the crossover before changing the threshold.
2. **Bucket-key allocation:** `RuleIndex` clones distinct selector keys into `Box<str>` even though the parsed rules outlive the one-pass index. A borrowed-key representation could eliminate those key allocations/copies. Implement only with lifetime clarity, unit tests, and before/after allocator/benchmark evidence; do not trade simplicity for an unmeasured micro-optimization.

No selector/cascade correctness defect was established during this source review.

---

## Documentation drift fixed in review

Review commit `93b41f68` updates:

- `README.md`;
- `docs/architecture/00-system-overview.md`;
- `docs/roadmap/00-roadmap.md`;
- `docs/testing/00-testing-strategy.md`.

It corrects stale PR #5 status and aligns high-level docs with the actual PR #6 capabilities: exact HTML whitespace ownership, bounded foster insertion, retained ascent/descent, exposed-but-not-consumed Unicode line breaks, measured temporary style indexing, current fuzz/performance gaps, and the distinction between historical native evidence and verification of later heads.

The PR-touched subsystem/evidence docs were also re-read. They already distinguish exposed line-break opportunities from layout consumption and retained metrics from shared-baseline alignment. `docs/evidence/native-render/README.md` correctly treats the PR #6 text contracts as unverified by a fresh native capture.

---

## Verification provenance

### Verification recorded by the PR author before this review

For the executable source at review-start head `5f5aa09...`, the author recorded:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed workspace tests and Clippy.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed, trace matched.
- `CARGO_NET_OFFLINE=true cargo test -p acro-style` — passed, 20 tests.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching` — completed; sparse/dense before/after matrix is in `docs/evidence/style-matching-baseline.md`.
- `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh`, and `git diff --check` — passed.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — did **not** produce a fresh capture. LaunchServices failed with `NSOSStatusErrorDomain -10822` / `kLSServerCommunicationErr`; a direct-executable fallback attempt also did not produce fresh capture evidence. No native baselines were changed.

### Verification performed by this reviewer

This reviewer environment has no `cargo`/`rustc` toolchain and no usable macOS/Metal runtime. The review therefore used source/diff/ownership/invariant inspection plus the author-recorded benchmark/test evidence. Review commits after `5f5aa09...` are documentation-only; executable Rust source is unchanged by this reviewer.

Do not invent a final-head Cargo/native pass. The final checker should still run the commands below because the user requested a final check before merge.

---

## Required final pre-merge check

Run from the final PR #6 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu
CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

When the native renderer is available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

Expected properties:

- no hosted workflow exists;
- HTML whitespace and foster-insertion regressions pass;
- style large-corpus/index tests preserve the scan-path cascade result;
- line-break offsets remain UTF-8 boundaries and metric tests pass;
- ordinary render smoke does not rewrite its trace;
- ordinary native smoke, if it can run, leaves tracked native evidence unchanged because PR #6 has not intentionally changed rendered geometry;
- any unexpected pixel change is diagnosed rather than accepted by regenerating baselines.

If LaunchServices still fails, record that failure exactly. Do not count an unobserved or timed-out direct binary as native verification.

---

# Continuous next-agent execution plan

After PR #6 is merged and `main` is freshly fetched, execute the reachable stages continuously. Do not ask the user or reviewer to choose ordinary implementation details. Commit each coherent concern separately and update the related evidence/doc with it.

A native-launch problem is **not** permission to stop all work. When native evidence is unavailable, skip only changes whose acceptance genuinely depends on visual/native proof and continue the platform-neutral stages below.

## Stage 1 — harden style-index activation and temporary memory

### Target
Make the measured index decision reflect actual selector work and reduce avoidable temporary allocation without changing selector/cascade semantics.

### Work

1. Count actual element nodes for the activation estimate without adding a redundant full DOM pass if practical; `author_styles` already traverses the document and may return the information needed.
2. Add a text-heavy DOM benchmark/regression proving that many text nodes do not spuriously justify an index for few styled elements.
3. Re-run the complete sparse/dense benchmark matrix before changing `MIN_AUTHOR_SELECTOR_CHECKS_FOR_INDEX`.
4. Instrument temporary index allocations/peak owned bytes if a lightweight local allocator harness is available. Distinguish these from process RSS.
5. Evaluate borrowing selector-key strings from parsed rules instead of cloning bucket keys. Keep the index scoped to one style pass and do not create self-referential/persistent ownership.
6. Add selector-list / multi-class cases that can contribute duplicate candidate rule IDs and measure whether sort/dedup or dense fallback needs refinement.

### Invariants

- Every matching selector must remain discoverable by at least one bucket key.
- Every candidate still passes `Selector::matches`.
- Highest matching specificity per rule, source order, and declaration order remain unchanged.
- Dense/small workloads may use the scan path; no index is required merely because one exists.
- No persistent document cache/invalidation burden is introduced.

### Exit evidence

- scan/index style output equality tests;
- full benchmark matrix recorded before/after on the same host/profile;
- memory accounting explicitly states what is and is not measured.

## Stage 2 — expand parser robustness without inflating DOM nodes

### Target
Broaden malformed-input confidence around the new foster cursor and tokenizer classifications.

### Work

- Add table/foster cases with nested tables, changing parents, multiple sibling tables, misplaced formatting content, long whitespace/text runs and cursor invalidation boundaries.
- Add bounded property/fuzz harnesses when tooling is available; seed with current RCDATA/script/table/reference fixtures.
- Keep parser traversal iterative/bounded and preserve source order.
- If a performance issue is found, prefer parser-local cursors/arenas over adding a previous-sibling field to every DOM node unless whole-DOM measurements justify it.

### Exit evidence

- deterministic regression fixtures;
- corpus/fuzz command and seed record where available;
- no unexpected DOM trace changes.

## Stage 3 — shared inline baseline contract, when native capture is available

### Target
Use retained ascent/descent to align mixed font sizes/styles/fallback faces to a common line baseline.

### Work

1. Define a line-level maximum ascent/descent and leading distribution compatible with current `line-height` values.
2. Keep glyph source ranges/clusters unchanged.
3. Align shaped fallback runs to the same line baseline; do not let the renderer silently recompute an incompatible per-face baseline.
4. Add deterministic geometry tests for mixed 12/16/24px text, bold/italic, combining marks and an installed fallback face.
5. Run trace and native capture comparisons. Inspect every changed pixel/region before accepting any baseline update.

### Exit evidence

- geometry tests bind baseline equality;
- trace changes are explained;
- native captures are inspected and documented on macOS before changed baselines are committed.

If native capture is unavailable, do not implement the final behavior-changing geometry portion merely to move forward; continue Stage 1/2 or later platform-neutral contracts instead.

## Stage 4 — consume Unicode line-break opportunities without splitting clusters

### Target
Replace whitespace-only wrapping with Unicode break opportunities while preserving shaped cluster integrity.

### Work

- Map source byte break offsets to complete shaped-cluster boundaries.
- Choose the last fitting allowed break; mandatory breaks force line termination.
- Do not break inside combining clusters, emoji ZWJ sequences or shaped ligature/cluster ranges.
- Preserve bidi visual ordering/source mapping and keep caret/grapheme semantics separate.
- Add CJK/no-space, opening/closing punctuation, combining, emoji/ZWJ, long Latin token and mixed-direction URL cases.
- Decide and document how overlong unbreakable clusters/tokens overflow or force progress; never loop without consuming source.

### Exit evidence

- deterministic fragment/source-range tests;
- no lost/duplicated source bytes;
- native geometry evidence before accepting visual baseline changes.

## Stage 5 — establish an asynchronous page resource owner above `acro-image`

### Target
Create a bounded resource lifecycle without moving network/browser policy into the image decoder.

### Required contracts

- request identity and navigation/document ownership;
- streamed encoded-byte cap/backpressure;
- MIME/signature validation boundary;
- bounded decode queue and concurrency;
- cancellation on navigation/discard;
- immutable completed resource table publication;
- explicit style/layout/paint invalidation event after completion;
- decoded CPU and GPU resource accounting/eviction ownership.

Keep deterministic local/in-memory decode usable for tests. Do not add networking directly to `acro-image`.

## Stage 6 — browser/profile memory budgets

Before claiming browser-level memory effectiveness, introduce deterministic accounting for 1/10/50-tab scenarios and lifecycle states such as active, background, suspended and discarded. Specify which DOM/style/layout/scene/font/image/GPU resources survive each state and which are released under pressure. Keep owned capacities separate from process RSS and driver memory.

## Stage 7 — broader layout/CSS/compatibility work

Proceed through parent/child/empty-block margin collapse, fuller inline formatting, min/max sizing, overflow/positioning, selector syntax/combinators/pseudos and incremental invalidation behind existing layer boundaries. Add standards-driven fixtures first and measure new indexes/caches rather than assuming they improve performance.

## Stage 8 — portability

Keep platform contracts backend-neutral and study public Rust GUI/framework architecture as permitted, but do not claim Windows/Linux runtime support until those systems are actually built and exercised.

---

## Stop / escalation rule

Do not ask the user/reviewer for ordinary naming, data-structure, test, refactor, benchmark or staging choices. Work through all safe independent stages continuously.

Stop or ask only for a genuine blocker defined by `AGENTS.md`: inaccessible credentials/resources, irreversible legal/product/security choices, destructive published-history/data operations, repository permission failure, contradictory authoritative requirements, or native evidence that is truly required for the next remaining behavior change after all safe platform-neutral work is exhausted.

Before every stop, update this handover with exact commits, actual verification, unverified claims, and the next continuation point.
