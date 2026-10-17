# Next Agent Plan — Latest Main Work Handover

## Repository and review state

- Repository: `acolium/acolium-dev`.
- Base: freshly fetched `origin/main` at `80a9514fe8bc23d0e4ca2b292e838741fbc0e649` (PR #5 merge).
- Work branch: `codex/next-agent-plan-2026-10-17`, created from that base; five local commits ahead before the handover commit.
- The prior PR #5 is merged. This branch has not yet been submitted. The user explicitly authorized a PR for review; submission is the final outward action for this batch. After submission, do not continue code work or add commits until it is merged and `main` is freshly fetched.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent and run local checks only.

## Target and boundaries

This batch continued the parser, text-contract and performance stages from the prior handover, then stopped before behavior-changing layout work that could not be visually verified in the current macOS environment.

Preserved invariants:

- Keep HTML parsing, DOM, style, layout, paint, scene, GPU and platform ownership separate.
- Keep DOM IDs compact; do not add per-node previous-sibling storage.
- Keep shaped text and line-break APIs backend-neutral; preserve UTF-8 byte ranges and shaped clusters.
- Treat exact-pixel native evidence as platform-specific. Do not change baselines without inspecting the rendered result.
- Keep temporary style indexes bounded to one style pass, preserve full selector matching and cascade ordering, and avoid a persistent per-document cache.
- Do not introduce hosted CI or claim unmeasured allocator/RSS memory properties.

## Work completed on this branch

The work is split into one concern per commit:

- `b0d29a8` — `html: make whitespace classification explicit`.
- `a140001` — `html: bound repeated foster insertions`.
- `895acf6` — `text: retain backend-neutral font metrics`.
- `d460ab1` — `text: expose Unicode line-break opportunities`.
- `abb67c6` — `style: index selective author rules`.
- The final commit updates this handover.

### HTML stages 1 and 2

- The parser now names and tests the exact five HTML ASCII whitespace bytes. This pins tokenizer behavior; Rust's current ASCII-whitespace predicate already has the same set, so the targeted parser behavior did not change.
- Foster insertion retains a parser-local predecessor cursor and uses a checked O(1) DOM insertion operation while adjacent to the same table. The compact DOM layout is unchanged. The malformed-table operation-count fixture reduced repeated predecessor scans from 256 to 1 and traversed sibling links from 32,896 to 1 for 256 inserted nodes.

### Text stages 3 and 4

- `ShapedText` now retains backend-neutral ascent and descent in CSS pixels. Fallback output aggregates metrics across emitted runs. The layout still centers fragments and does not yet align all fragments on a shared line baseline.
- `acro-text` now exposes Unicode 15.0 line-break opportunities as UTF-8 byte offsets independent of shaping runs. Tests cover CJK, punctuation, combining marks, emoji ZWJ sequences and mixed-direction source boundaries. Layout does not consume these opportunities yet; cluster-safe line fitting is still open.
- The shaped-record size rose from 32 to 40 bytes on arm64. At 4,096 retained records this is 32 KiB additional record storage. The shaping cache's existing byte counter does not include that storage; no allocator or process-RSS measurement was made.

### Style stage 7

- Added a release benchmark harness for sparse class selectors and dense universal/tag selectors. It times `compute_styles`; HTML parsing is outside the timer.
- At 65,536 estimated rule-by-element checks, indexing is enabled only when the largest bucket is selective. Dense candidate sets fall back to a full scan. Each selector contributes one bucket reference; every candidate still passes the original matcher, specificity calculation and source-order cascade.
- The temporary index and candidate vector are dropped with the style pass. No persistent cache or per-node storage was added.
- On an Apple M1 Pro, arm64, macOS 14.7.1, the sparse 16-rule × 4,096-element median changed from 981.589 µs to 365.672 µs. The 512 × 4,096 case changed from 25,545.500 µs to 634.334 µs. Across the complete sparse matrix, larger indexed cases improved; small cases stayed on the scan path. Dense universal/tag cases did not show a supported speedup. Full measurements and limits are in `docs/evidence/style-matching-baseline.md`.
- Peak allocator bytes were not measured; the index uses space linear in parsed selectors and distinct selector-key bytes.

## Verification actually performed

On the current code before the documentation-only handover edit:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed: workspace tests and Clippy completed successfully.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed: render trace matched its fixture.
- `CARGO_NET_OFFLINE=true cargo test -p acro-style` — passed, 20 tests.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching` — completed for the before and after runs; the full matrix is recorded in `docs/evidence/style-matching-baseline.md`.
- `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` — passed. The CI check reported no hosted CI configuration.
- A final `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` attempt built the example, then failed before capture because LaunchServices returned `NSOSStatusErrorDomain -10822` / `kLSServerCommunicationErr`. No fresh native capture was produced. An earlier direct-executable fallback attempt exceeded two minutes and produced no fresh capture; do not count it as a pass.
- No native baselines were changed. Historical native captures from earlier commits are not verification of this branch head.

## Remaining work and next bounded target

### Immediate target: finish the text geometry contract

First restore a working native capture path, then implement one shared line baseline for mixed font sizes, weights, styles and fallback runs. Keep source byte ranges and glyph clusters intact. Add deterministic geometry tests, compare CPU traces, and inspect every changed native capture before accepting baseline updates. The current LaunchServices failure is the reason this behavior-changing slice was deferred.

Then integrate Unicode line-break opportunities into layout only at offsets that preserve complete UTF-8 characters and shaped clusters. Add CJK/no-space, punctuation, combining-mark, emoji/ZWJ and mixed-direction fixtures. Keep grapheme/caret semantics distinct from line breaking.

### Later architecture stages

- **Image/resource loading:** `acro-image` still performs synchronous local decode. Establish a browser/page-level request owner and asynchronous completion lifecycle above it before adding networking to the image crate. The lifecycle must bound streamed encoded bodies, decode queue/concurrency and aggregate decoded resources, validate MIME against signatures, cancel on navigation/discard, and publish immutable page resource tables with a defined layout/paint invalidation path. Keep deterministic local decode usable.
- **Browser/profile budgets:** no browser, profile or tab lifecycle layer exists yet. Add accounting and explicit active/background/suspended/discarded states at that owner; test deterministic 1/10/50-tab scenarios. Distinguish owned capacities from RSS and driver memory.
- **Style indexing:** complete for the measured selector subset. Revisit only when selector semantics or measurements materially change.
- **Layout:** parent/child/empty-block margin collapse, full inline formatting, min/max sizing, overflow and positioning remain separate contracts. Visual geometry changes still require inspected native evidence.
- **Portability:** no Windows/Linux native runtime evidence is available; make no cross-platform support claims.

## Stop reason and PR/CI constraints

The remaining immediate text/layout changes alter rendered geometry, but the native app could not launch in this environment and direct execution previously yielded no capture. The safe API and evidence portions are committed; unverified geometry changes were deferred. The branch is ready for the explicitly authorized review PR. After submission, wait for its merge; do not continue on this branch or work from stale `main` while the PR is open. Once merged, fetch `origin/main`, create a new branch from that head, reread this handover and the master plan, and continue with the immediate target above.

Never create hosted CI unless the user explicitly authorizes it. Do not create another PR without explicit user authorization; the current batch has that authorization.
