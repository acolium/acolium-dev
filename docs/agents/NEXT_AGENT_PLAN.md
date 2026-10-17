# Next Agent Plan — Post-PR #6 style and parser follow-up

## Repository and review state

- Repository: `acolium/acolium-dev`.
- PR #6 merged on 2026-10-17 as `8cbeb3cce551c17d5b4640c2a45393db3cbf464d`.
- This work started on the fresh branch `codex/next-agent-plan-2026-10-17-after-pr6`, created from fetched `origin/main` at that merge commit.
- Local implementation commits: `c438d2d` (`style: align index work with elements`) and `43cc021` (`html: cover foster cursor boundaries`). This handover is committed separately at the branch tip.
- A new review PR is the next outward action for the current branch. The user authorized PR submission and requested that work stop after submission until reviewers merge it. Do not start another repository batch while that PR is open. After merge, fetch `origin/main`, create a new branch from its latest head, and reread this plan.
- Hosted CI is prohibited. Keep `.github/workflows/` absent and use local checks.

## Completed in this batch

### Style index activation and temporary memory

- `author_styles` now counts element nodes during its existing document pass and returns that count with the parsed author rules. `compute_styles` estimates rule-by-element work instead of rule-by-document-node work; no extra DOM traversal was added.
- The 65,536 activation threshold was retained after the full sparse/dense matrix was rerun.
- `RuleIndex<'rules>` borrows selector bucket keys from parsed rules rather than cloning them into `Box<str>`. The temporary index remains scoped to one style pass.
- When accumulated raw candidates reach the density cap, the resolver now sorts/deduplicates the merged IDs before deciding whether the unique candidate set is dense. Every candidate still runs through the original selector matcher, and specificity/source/declaration ordering remain unchanged.
- Tests cover text-heavy activation, overlapping selector-list candidates, existing cascade results, and dense fallback. Evidence and current architecture wording are in `docs/evidence/style-matching-baseline.md` and `docs/architecture/03-render-pipeline.md`.

### Parser robustness

- Added a nested-table case where the cached foster cursor changes both parent and table. It confirms the stale tuple is not reused, source order is preserved, and the checked fallback records two scans / two traversed sibling links for that fixture.
- Added a 4,096-character table-whitespace case followed by 128 comment-separated fostered text runs. Whitespace stays inside the table and text remains ordered before it; one initial scan traverses one sibling link.
- Updated `docs/evidence/html-parser-conformance.md`. No parser behavior change was required.

## Before/after evidence

- Same-host optimized benchmark: Apple M1 Pro, arm64, macOS 14.7.1; nine-sample medians; parsing excluded and `compute_styles` included. Full sparse matrix and special cases are recorded in `docs/evidence/style-matching-baseline.md`.
- Text-heavy fixture: 512 rules, 5 elements, 257 text nodes. The old node-count estimate was 134,656 pairs; actual selector work is 2,560 pairs. Median changed from 267.364 µs to 216.631 µs, and the new estimator stays on the scan path.
- Duplicate-candidate fixture: 512 rules and 134 elements. Median changed from 55,493.042 µs to 20,653.318 µs after deduplicating before dense fallback. This remains a costly, high-class-token workload and is not a general selector-list speed claim.
- Sparse matrix results showed no material crossover shift; the 65,536 threshold remains. Universal/tag results remain dense-scan cases.
- Selector-key clones were removed structurally, but allocator bytes and peak owned memory were not measured. `xcrun xctrace list templates` could not find `xctrace`; `/usr/bin/time -l true` was denied with `sysctl kern.clockrate: Operation not permitted`. Do not substitute RSS or infer allocator savings.
- The parser fixtures establish only their listed contracts, not full WHATWG table insertion behavior. No fuzz/property harness or target was found in `Cargo.toml`, `crates`, `tests`, or `scripts`; fuzzing was not run.

## Verification performed on this branch

- `cargo fmt --all` and `cargo fmt --all -- --check` — passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-style` — passed, 22 unit tests and 0 doc tests.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching` — passed; complete matrix recorded in style evidence.
- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — passed, 39 unit tests and 0 doc tests.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed workspace tests, Clippy, and its no-hosted-CI assertion. An earlier run found only needless-borrow Clippy findings in this change; those were fixed before the passing run.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; trace matched the fixture.
- `git diff --check` and `./scripts/assert-no-ci.sh` — passed; no hosted workflow is present.
- Native rendering was not run in this batch. PR #6's recorded attempt failed before capture with LaunchServices `NSOSStatusErrorDomain -10822`; no native baseline was changed.

## Invariants and known limits

- Preserve the original selector matcher, highest matching specificity, source order, declaration order, and full-scan fallback semantics.
- Keep the index temporary; do not add persistent per-document caches or invalidation state.
- Keep the compact DOM representation and validate every foster predecessor before use.
- Do not modify checked-in render baselines without inspected native capture evidence. Hosted CI remains disabled.
- The benchmark results are single-run observations, not timing gates. Allocator-level memory claims remain unverified.

## Next bounded target after PR merge

1. Fetch latest `origin/main`, branch from it, and reread the current master and next-agent plans before any edits.
2. Check whether a usable native capture environment is available. If it is, take up Stage 3: define a shared inline baseline contract from retained ascent/descent, add mixed-font geometry tests, and inspect trace/native capture differences before accepting visual changes. Do not change baselines to force a pass.
3. If native capture remains unavailable, defer only Stage 3's geometry behavior and continue Stage 4's platform-neutral Unicode line-break integration: map break offsets to complete shaped clusters, preserve bidi source mapping, ensure progress for overlong tokens, and add deterministic source-range tests.
4. Preserve the resource ownership boundary for Stage 5: networking does not belong in `acro-image`; any page resource owner must bound encoded bytes, queue/concurrency, cancellation, decoded/GPU accounting, and invalidation.
5. Continue later stages only with measurable ownership/performance contracts and deterministic evidence. Keep browser memory accounting distinct from RSS.

The current session stops after its review PR is submitted. Wait for reviewer feedback and merge; do not continue on this branch while the PR is open.
