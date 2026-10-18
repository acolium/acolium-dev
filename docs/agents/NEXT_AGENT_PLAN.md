# Next Agent Plan — Interactive Fixture and Input Follow-through

Date: 2026-10-18

## Repository state and fixed constraints

- Repository: `acolium/acolium-dev`.
- PR #12 is merged at `1617a9c74510fa5ec738fe82e3f968b416c975e7`. This work is on the new branch `codex/next-agent-2026-10-18`, created from that latest `origin/main`; a fetch before handover confirmed `origin/main` had not advanced.
- The branch contains eight local implementation/evidence commits before this handover update: `a3ece53`, `28f4991`, `7ee6bf6`, `245f58a`, `83cda59`, `73105af`, `c79cdbe`, and `ca758ce`.
- The human explicitly authorized submitting a PR for this work. Do not merge it. After submission, stop all implementation and wait for reviewer checks and merge. The next work session must start from a new branch at the latest `main` and read the then-current `NEXT_AGENT_PLAN.md`.
- Hosted CI and `.github/workflows/` remain prohibited. `scripts/assert-no-ci.sh` passes. Do not use `ai-dev-loop`.
- Treat the work as one continuous program between review checkpoints. Preserve platform-neutral scene/controller boundaries, safe Rust, grapheme/shaped-cluster correctness, fixture-only URL policy, scene-generation cancellation and transform-only scrolling. Do not claim native input evidence from CPU replay or a renderer capture.

## Work completed in this iteration

- Added a bounded hovered-link outline API and regression (`a3ece53`).
- Added a backend-neutral Back key, macOS Command+[ mapping, and a separate persistent fixture demo (`28f4991`, `7ee6bf6`). The demo supports two compiled-in pages, bounded local fixture resolution/history, hover/focus/activation, text and image selection, plain-text copy and scroll. It does not fetch pages, execute scripts or claim ordinary browser navigation.
- Added CPU event replay and `docs/evidence/interactive-demo.md`. The fixture resolver rejects unexpected schemes, queries, traversal, percent-escapes, backslashes and oversized fragments. History is capped at 16 entries.
- Added a 1k/10k synthetic input benchmark and baseline record (`245f58a`, `83cda59`). Added a lazy generation-scoped Y-sorted text-region index for caret lookup, adjacent-line navigation and collapsed-caret geometry, with scene-replacement capacity regression and before/after evidence (`73105af`). The 64-bit cache uses 8 bytes per text-hit region.
- Locked down link-focus endpoint behavior: stepping past either end clears document link focus; the next Tab/Shift+Tab starts from the corresponding opposite end. Browser-chrome focus is not modeled (`ca758ce`).
- Corrected a stale native smoke assertion from 4 to 6 total draw calls for `images-440x540` (`c79cdbe`). The old expectation failed on both this branch and an unmodified checkout of merged `main`; the fixture still reports 2 image draw calls. No image baseline was regenerated.

## Verification and before/after evidence

All commands below ran offline on macOS arm64 with Rust 1.95.0 unless stated otherwise.

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed at the final source head. It ran the no-CI assertion, `cargo fmt --all -- --check`, workspace check, workspace tests and strict workspace Clippy. Workspace unit tests: 299 passed; no failures.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo`: 7 passed. The final workspace run also includes 26 `acro-interaction` tests, including link-focus endpoints and cache invalidation.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`: deterministic trace matched its fixture.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`: passed after the evidence-backed draw-call expectation correction; all nine checked-in pixel baselines matched and tracked evidence stayed unchanged. An initial run before correcting the stale expectation stopped at the image fixture's total draw-call assertion; merged `main` reproduced the same count of 6.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-image --bench snapshot_history`: passed; the 64-snapshot case reported 4,096 shared source-name payload bytes and 427.083 µs median build time.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-html --bench active_formatting`: passed for 64–2,048 distinct entries; the 2,048-entry synthetic case reported 24,183.979 µs median parse time. This remains a known scaling debt, not a global time bound.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload`: passed. Baseline at pre-optimization `83cda59` and current results are recorded in `docs/evidence/interactive-demo.md`. At 10,000 fragments, midpoint first ArrowDown p50 changed from 1,665.541 µs to 16.375 µs and the warmed 16-move batch from 26,751.125 µs to 9.375 µs; the index retained 80,000 bytes. At 1,000 fragments the midpoint first key changed from 164.958 µs to 2.125 µs and the batch from 2,642.583 µs to 7.750 µs; the index retained 8,000 bytes. These are synthetic CPU measurements, not browser latency targets.
- `git diff --check` passed at each commit boundary. No hosted CI was added.

The demo was launched on macOS and logged its initial fixture build. The persistent custom window could not be manually exercised: the available CUA accessibility/screenshot request timed out while binding to it, so native hover, click, text selection, clipboard and Back input remain unverified. The process started for this attempt was terminated afterward. The native renderer smoke is verified separately; it does not establish live demo gestures. Windows and Linux remain unverified.

The midpoint benchmark comparison used a temporary detached pre-optimization checkout at `83cda59`. Keep `CARGO_TARGET_DIR` separate when benchmarking multiple worktrees: sharing one target directory caused Cargo to reuse a benchmark executable from the other checkout.

## Known limits and risks

- The caret index allocates lazily and retains one `usize` per text-hit region; scene replacement trims excess capacity toward the new region count. The benchmark does not measure allocator metadata or process RSS. Non-collapsed selection geometry, pointer hit traversal and link focus may still scan scene-sized collections.
- Link requests remain typed raw fixture inputs; only the demo's bounded resolver handles them. No general HTTP(S) loader, browser chrome, VoiceOver bridge, accessible-name computation, image-bitmap clipboard or IME editing is provided. The macOS `pbcopy` bridge remains synchronous.
- CSS overflow clipping, nested scroll containers and `z-index`/stacking contexts remain unsupported. Current hit testing follows paint order and clips input to the content viewport only.
- Native capture baselines cover fixtures and renderer behavior only. They do not establish user-driven interaction or production readiness.

## Next bounded target after this PR is merged

Implement one end-to-end, axis-aligned `overflow: hidden` clipping slice for block containers, starting from the existing layout → paint → scene → GPU contracts. Keep the first slice limited to non-nested clipping; unsupported `auto`/`scroll` values and nested scroll roots must remain explicit. Add deterministic CPU tests for clipped paint/hit/selection edges and an authorized native fixture check. Preserve DOM/tree paint order, existing viewport scroll transforms, stable scene resource ownership and bounded clip storage. Do not regenerate baselines to conceal a difference. Reassess whether the clip representation should carry through the backend-neutral display list before introducing `z-index` or nested scroll containers.

When starting that work, verify this plan against the merged repository, read the latest master and next-agent plans, and create a fresh branch from the latest `main`. Do not continue this branch or begin the next target while its review PR is open and unmerged.

## Stop reason

Implementation and local verification are complete for this review increment. The authorized review PR is the task boundary: once submitted, wait for reviewer checks and merge before making further changes or starting the next target. The human reviewer owns merge authority.
