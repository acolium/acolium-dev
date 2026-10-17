# Next Agent Plan — PR #8 Review Handover

## Current repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #8 — Advance text layout contracts and tokenizer recovery**.
- Base at review start: `main` at `fe707254b0109ce4a784d3d2a37fce1424b1b567` (PR #7 merge).
- PR branch: `codex/next-agent-plan-2026-10-17-after-pr7`.
- Review-start head: `8a516a0d91fc92a1aecd31144cadb47ecc803a14`.
- Review documentation-drift commit: `43bd8bd392cd45582a6bfb9eb8ed601ded9c148e` — `docs: align project status with PR 8`.
- This file is the final PR #8 review handover commit on the same branch.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless the human explicitly authorizes it.
- Do not merge PR #8; the human will run the final check and merge. Do not open another PR without explicit human instruction.

This handover supersedes the pre-review instruction that no work was authorized while PR #8 was open. The human explicitly requested this review and authorized additional commits to the existing PR.

---

## Review scope and outcome

The review covered correctness, malformed/adversarial robustness, runtime complexity, temporary/retained memory behavior, standards boundaries, verification provenance, and documentation drift for the PR #8 text/layout/tokenizer work.

No blocking defect was established in the **new PR #8 baseline-metric or line-planning contracts**. They remain intentionally unconsumed by layout/GPU, so they do not change current rendered geometry.

One adjacent pre-existing tokenizer gap is important and now documented: the generic data-state `consume_end_tag` shortcut does not yet implement the complete WHATWG end-tag-open transition. After `</`, only an ASCII letter should begin an end tag; `>` is the missing-name case; EOF emits the literal opener; other characters enter bogus-comment handling. The current parser still skips whitespace and attempts to parse a tag name, so malformed input such as `</ p>` or `</!p>` can affect the open-element stack incorrectly. PR #8 fixes the exact bare-`</` EOF case but must not be described as completing the entire tokenizer state.

This reviewer did **not** push a broad parser rewrite for that pre-existing gap because the reviewer environment has no Rust toolchain, and replacing the large parser source without compilation would violate the repository's proof discipline. It is the first platform-neutral continuation item below.

---

## PR #8 implementation reviewed

### Backend-neutral inline metrics

`ShapedText` now carries:

- aggregate `ascent` / `descent` across shaped/fallback faces; and
- `primary_ascent` / `primary_descent` for the selected primary face.

`acro-layout` adds `InlineMetrics`, `LineBoxMetrics`, half-leading distribution, shared baseline extents, and the current replaced-inline bottom-edge baseline rule. The contract is consistent with the currently supported CSS Inline Layout subset:

- `line-height: normal` can reflect fallback glyph extents;
- a specified line height uses the first available/primary face metrics;
- line-height difference is divided as half-leading and may be negative;
- the current atomic/replaced inline image rule synthesizes its baseline at the bottom edge.

The helper is **not consumed by current line placement**. `layout_text` still vertically centers each fragment inside the used line height, and the GPU renderer still derives a baseline per font run. Do not claim mixed-font baseline alignment is rendered yet.

Memory boundary:

- `ShapedText` is documented as 48 bytes on the measured 64-bit target;
- PR #8 adds two `f32` primary metrics, +8 bytes per shaped record versus PR #7;
- that is 32 KiB across the 4,096-entry shaping-cache limit, excluding allocator/vector/hash overhead;
- the existing shaping-cache byte counter still intentionally counts source/glyph payload rather than complete owned memory.

### Cluster-safe Unicode line planner

`acro_text::plan_text_lines` is a pure source-range planner. It:

- validates finite non-negative width and cluster advances;
- requires cluster ranges to be non-empty UTF-8 boundaries and collectively cover the source;
- allows overlapping ranges from distinct shaped runs;
- rejects an allowed break crossed by any supplied cluster;
- rejects a mandatory break crossed by a cluster;
- chooses the last fitting allowed opportunity;
- honors mandatory opportunities;
- guarantees progress for overlong content and marks overflow;
- preserves logical source ranges and leaves per-line bidi visual ordering to the caller;
- retains all source bytes exactly once in the returned line ranges.

The planner is **not on the layout hot path** yet. Each call currently allocates/copies scratch for ordered clusters, prefix widths, cluster-boundary maxima, line-break opportunities, and output lines. This is acceptable for the current isolated correctness contract, but it is not an acceptable unmeasured assumption for the eventual layout hot path. Before integration, benchmark representative long Latin/CJK/bidi text and remove/reuse avoidable scratch where practical. In particular, line-break opportunities are consumed monotonically and should be evaluated for streaming rather than unconditional collection.

Whitespace trimming in the planner intentionally follows the current collapsed-whitespace subset, not a completed CSS Text whitespace model. Do not freeze `char::is_whitespace` as the permanent CSS whitespace definition when integration broadens.

### HTML tokenizer recovery

PR #8 fixes three comment-termination cases and the exact end-tag-open EOF case:

- `<!-->`;
- `<!--->`;
- `--!>`;
- bare `</` at EOF is inserted literally through the shared text path.

The shared text insertion path preserves current body/head/table foster behavior and source error offsets.

The parser remains a bounded state-machine subset. Besides the known malformed `</…` transition gap above, start-tag/tag-open shortcuts and broader malformed-input state coverage remain future standards work. Do not equate the 41 current HTML unit tests with full WHATWG conformance.

---

## Documentation drift corrected during review

Review commit `43bd8bd392cd45582a6bfb9eb8ed601ded9c148e` updates:

- `README.md` — records aggregate/primary text metrics, the pure cluster-safe planner, and the unconsumed shared-baseline metric contract without claiming rendered behavior;
- `docs/architecture/00-system-overview.md` — distinguishes available text contracts from current whitespace-only/vertically-centered layout;
- `docs/architecture/02-dom-and-html.md` — records the known incomplete non-alpha end-tag-open transitions and makes them the first tokenizer-state follow-up;
- `docs/architecture/04-platform-scene-gpu.md` — removes stale wording that said cluster-safe line selection itself was absent; the planner exists but layout/GPU consumption remains absent;
- `docs/evidence/html-parser-conformance.md` — scopes evidence through PR #8 and explicitly records the remaining malformed `</…` gap;
- `docs/evidence/native-render/README.md` — distinguishes pure planner/baseline helpers from the historically captured native rendering path and removes a stale PR #5 final-merge instruction;
- `docs/performance/00-performance-charter.md` — records the planner's current scratch-allocation boundary before hot-path integration;
- `docs/testing/00-testing-strategy.md` — records PR #8 comment/EOF regressions, planner coverage, baseline tests, and remaining tokenizer/fuzz gaps.

`docs/architecture/03-render-pipeline.md`, `docs/evidence/inline-baseline-contract.md`, `docs/evidence/unicode-line-break-boundaries.md`, and `docs/roadmap/00-roadmap.md` were also re-read. Their PR #8 wording already correctly says the planner/metric helpers are unconsumed and that current rendered geometry has not changed.

---

## Verification provenance

### Author-recorded implementation evidence before this review

For executable source through review-start head `8a516a0d91fc92a1aecd31144cadb47ecc803a14`, PR #8 records:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed workspace tests, Clippy and no-hosted-CI assertion;
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched;
- `CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu` — 63 tests passed;
- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — 41 tests passed;
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed;
- native smoke did not produce images because LaunchServices failed before capture with `NSOSStatusErrorDomain -10822` / `kLSServerCommunicationErr`;
- no native baseline changed;
- no line-planner performance/allocation benchmark is claimed.

### Reviewer verification boundary

This reviewer environment has no `cargo` or `rustc` installation and no macOS/Metal runtime. The reviewer therefore performed source/diff/ownership/algorithm/standards/documentation inspection and pushed documentation-only review commits. Do not represent the author's earlier Cargo results as a fresh execution of the final review head.

The final checker should run the commands below before merge.

---

## Required final pre-merge verification

Run from the final PR #8 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

Expected properties:

- no hosted workflow exists;
- all PR #8 text/line-metric/planner tests pass;
- comment termination and bare-`</` EOF recovery tests pass;
- render smoke stays unchanged because PR #8 intentionally does not wire the new helpers into current geometry;
- ordinary verification leaves the working tree clean.

When native rendering is available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

PR #8 has no intended pixel change. Ordinary native smoke should leave tracked native evidence unchanged. If LaunchServices still fails, record that failure exactly and do not treat an unobserved direct-binary attempt as native verification.

---

# Continuous next-agent execution plan

After PR #8 is merged, fetch the newest `origin/main`, branch from that exact merge, reread `AGENTS.md`, `docs/agents/MASTER_AGENT_PLAN.md`, this handover, and the relevant architecture/testing/performance evidence. Execute every safe reachable stage continuously. Do not ask the user/reviewer to choose routine APIs, names, data structures, fixtures, benchmark shapes, refactors, or commit boundaries.

A macOS/native-capture failure blocks only acceptance of behavior whose correctness genuinely requires pixel evidence. It is **not** permission to stop platform-neutral work.

## Stage 1 — complete data-state tag-open/end-tag-open recovery

### Goal

Close the known parser gap adjacent to PR #8 before claiming broader tokenizer-state fidelity.

### Required behavior

For the data-state end-tag-open transition:

- ASCII alpha begins an end-tag name;
- `>` is the missing-end-tag-name parse-error path and does not close an element;
- EOF emits literal `<` and `/`;
- any other character enters bogus-comment handling and must not be interpreted as an end tag.

Bind at least:

- `<p>one</ p>two</p>`;
- `<p>one</!p>two</p>`;
- `<p>one</>two</p>`;
- non-ASCII/whitespace immediately after `</`;
- table-context cases proving bogus-comment input does not mutate the open-element stack/foster order.

Also inspect the matching data-state **tag-open** shortcut (`<` followed by whitespace/punctuation/EOF) so the pair grows toward explicit states instead of accumulating isolated exceptions.

Keep comment nodes omitted if that remains the current DOM subset; only tokenizer/tree side effects must match the supported standard behavior.

### Exit evidence

- deterministic `acro-html` regressions;
- `cargo test -p acro-html`;
- render trace unchanged unless a fixture intentionally exercises malformed source;
- parser evidence updated with exact covered states and remaining limits.

## Stage 2 — harden planner scratch before making it hot

### Goal

Preserve PR #8's source/cluster correctness while avoiding needless temporary allocation in normal layout.

### Work

1. Build a small benchmark for representative source sizes: long Latin prose, CJK, mixed bidi, combining/emoji clusters, and a long URL/token.
2. Measure planner time plus owned scratch/capacity where practical; distinguish this from RSS.
3. Evaluate streaming `line_break_opportunities` instead of collecting every opportunity when one monotonic pass is sufficient.
4. Reuse caller-owned/per-layout scratch for sorted clusters/prefix/boundary data if it measurably helps and does not complicate ownership.
5. Keep all buffers bounded by source/cluster count with explicit failure behavior for oversized text.
6. Do not micro-optimize away validation unless equivalent safety is preserved.

### Exit evidence

- same source-range/overflow/cluster tests as PR #8;
- before/after benchmark on the same host/profile;
- explicit counted temporary capacities or statement of what remains unmeasured.

## Stage 3 — integrate shared inline baselines when native evidence is available

### Goal

Use the PR #8 metric contract to align mixed text and replaced inline content to one line baseline.

### Work

1. Replace per-fragment vertical centering with line-level collection of `InlineMetrics`.
2. Compute one `LineBoxMetrics` baseline/extents per actual line.
3. Position each text/image fragment from that baseline, preserving source ranges and horizontal geometry.
4. Pass the layout-provided baseline/position contract through paint/scene so the GPU renderer does not derive a conflicting per-face baseline.
5. Cover primary/fallback fonts, bold/italic, 12/16/24px text, negative/positive half-leading, combining marks, bidi runs, and inline images.
6. Keep image margins/vertical-align semantics explicitly limited rather than hiding missing behavior in pixel nudges.

### Acceptance

Numerical layout tests must bind baseline equality before screenshots. If native capture works, inspect every changed canonical frame and explain the visual delta before updating any baseline.

If native capture is unavailable, complete only helper/data/diagnostic work that does not change accepted rendered geometry and continue to Stage 4/5 rather than asking whether to proceed.

## Stage 4 — consume cluster-safe Unicode line planning

### Goal

Replace whitespace-only wrapping with the planner while preserving shaping, source mapping and bidi ordering.

### Work

- derive `ShapedClusterMetric` from actual shaped resources without losing fallback-run/source identity;
- plan logical source line ranges;
- apply bidi visual ordering **within each selected logical line**;
- shape/reuse fragments without duplicating or dropping source bytes;
- keep allowed breaks only at complete cluster boundaries;
- mandatory breaks terminate lines;
- overlong tokens/clusters always make deterministic progress;
- make current whitespace collapsing explicit and begin separating it from CSS Text white-space semantics rather than relying permanently on `char::is_whitespace`;
- preserve hit regions/link target ranges across new fragment boundaries.

### Tests

At minimum:

- CJK with no spaces at narrow/wide widths;
- opening/closing punctuation;
- combining sequences;
- emoji ZWJ;
- long URL and unbreakable identifier;
- LTR/RTL mixed lines;
- fallback-font text;
- links spanning a line break;
- exact once-only source-byte coverage;
- resize rewrap/unwrap;
- no infinite loop at zero/tiny available width.

Native/trace visual changes require inspected evidence, not blind baseline regeneration.

## Stage 5 — broaden actual HTML/CSS page rendering

After baseline and Unicode-line foundations are coherent, prioritize static-page features that materially improve real HTML rendering instead of returning to isolated micro-optimizations:

1. fuller inline formatting/line boxes needed for links, images and text decoration;
2. parent/child and empty-block margin collapse;
3. min/max width and height plus overflow foundations;
4. selector descendant/child combinators using DOM context without polluting `ElementData`;
5. additional CSS values/properties only when style→layout/paint consumption is clear;
6. positioning after normal-flow invariants are explicit;
7. table layout as a distinct formatting algorithm from HTML table tree recovery.

For each slice, add a minimal deterministic fixture and a representative multi-feature page. Keep DOM/style/layout/paint diagnostics sufficient to localize a failure before pixel inspection.

## Stage 6 — parser corpus/fuzz hardening

Continue parser standards work independently of native rendering:

- broaden tokenizer-state and malformed-table corpus cases;
- implement active-formatting reconstruction prerequisites behind explicit insertion modes;
- add template/foreign-content scaffolding only at standards-defined boundaries;
- introduce a local fuzz/property target when tooling is available, seeded by RCDATA/script/comment/table/entity/end-tag-open fixtures;
- preserve iterative/untrusted-depth behavior and the compact DOM representation;
- retain the measured foster predecessor strategy unless whole-document measurements justify replacement.

## Stage 7 — bounded asynchronous page-resource ownership

Create resource lifecycle ownership **above** `acro-image`:

- document/navigation-generation request identity;
- streamed encoded-byte limits/backpressure;
- MIME/signature validation boundary;
- bounded queue/concurrency;
- navigation/discard cancellation;
- immutable completed-resource publication;
- explicit style/layout/paint invalidation after dimensions/pixels become available;
- decoded CPU and GPU budgets/eviction coordination;
- deterministic local/in-memory provider for tests.

Do not add networking policy directly to `acro-image`.

## Stage 8 — browser/profile memory budgets

Before browser-level memory-efficiency claims, add deterministic accounting/lifecycle rules for active/background/suspended/discarded documents and representative 1/10/50-tab scenarios. State which DOM/style/layout/scene/font/image/GPU resources survive each state and which are released under pressure. Keep owned capacities, allocator RSS and driver/GPU memory distinct.

## Stage 9 — portability

Keep engine contracts backend-neutral and unsafe/native code isolated. macOS remains the only runtime-verified platform. Do not claim Windows/Linux support until those backends are built and exercised in real environments.

---

## Autonomous execution / escalation rule

Treat all stages as one continuous task, not approval gates. When one bounded concern is complete, commit it and continue to the next safe reachable concern.

Do **not** ask the user/reviewer for ordinary naming, helper ownership, vector/arena choice, test cases, refactoring, benchmark parameters, fixture selection, or staging decisions. Resolve those from standards, existing architecture, measurements and tests.

Stop or ask only for a genuine blocker defined by repository policy: inaccessible credentials/private resources, repository write failure, destructive/published-history action, irreversible legal/product/security choice, contradictory authoritative requirements, or native evidence that is truly required for the only remaining behavior-changing work after all safe platform-neutral work is exhausted.

Before every stop, update this handover with exact commits, checks actually run, unverified claims, measurements, documentation changes, reason for stopping, and the exact continuation point.
