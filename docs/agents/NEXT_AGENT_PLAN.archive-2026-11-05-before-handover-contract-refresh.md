# Superseded handover — 2026-11-05 before contract refresh

Archived from `NEXT_AGENT_PLAN.md` at reviewed commit `63a393433f1b01688c63ad293f3873075a6eb13d`. This snapshot preserves the concise static-review disposition and the first bounded CSS Text target. The active handover now follows the full mandatory structure and includes exact verification/stop state.

# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; source head: `da9948b986c71f9478c8b4899cdf68780556349b` (`test: cover native accessibility value submission`). GPT-6 Luna High reviewed this exact SHA and found no actionable findings; the reviewer did not run tests.
- The request to read `1f053dc985636e457e49e3639caa1a5738faa5fe` was completed. The broader CSS 3.0, ES2026 JavaScript, and user-interactivity goal remains active; the branch is not release-ready.
- Preserve the user's `.gitignore` modification, untracked `latest_code_20261030a.zip`, and `reference/`. Keep `.github/workflows/` absent. Do not push or open a PR.
- The superseded handover is preserved in [the snapshot](NEXT_AGENT_PLAN.archive-2026-11-05-before-native-queue-regression.md); earlier snapshots and rerun history are in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Completed static-review findings

1. Focus transitions use bounded FIFO `OwnerFocusQueue`; saturation, producer ordering, stale/reordered results, replay, and window deactivation while pending have deterministic tests.
2. Invalid shaped ranges fall back to original-source shaping; empty, malformed, and ligature-shaped cases are covered.
3. `TextTransformComponents` composes case, capitalization, full-width, and full-size-kana operations while preserving the public `TextTransform` enum.
4. The 16 MiB rendered-resource cap has deterministic identity fallback and a bounded diagnostic; policy is recorded in [text-transform evidence](../evidence/css-text-transform.md).
5. Final-sigma context crosses adjacent inline DOM text resources within bounds; documented block/flex, `<br>`, and replaced-inline resets have regressions.
6. Collapsed-gap merging uses numeric `f32` equality; signed zero and one-ULP separation are tested.
7. The pointer-focus race was a worker-shutdown race fixed by an ordered dispatch-result barrier. Historical failure, stress results, and each actual rerun are in the [test ledger](NEXT_AGENT_PLAN.archive.md).
8. Superseded plans are archived with provenance and corrected relative links.
9. Focus ownership and input/task queue logic live in production modules with deterministic tests; no larger extraction from the 38k-line example is justified by the current seam.
10. The running macOS preview accepted coordinate pointer activation, keyboard radio movement and text entry, and native AX `SetValue`. This is simulated CUA evidence; physical-device input and VoiceOver remain unverified. Other-platform behavior and accessibility performance are not evidenced.

## Current source and verification

`da9948b` adds a deterministic native `SetValue` dispatch-to-production-queue test to the bounded replacement path from `34799812`. It checks current-tree targeting, bounded payload acceptance, assigned commit ID, ordered chunks, and reconstructed text. It does not execute the demo `PageWorker`; the source-bound CUA run covers that integrated app path. The exact-SHA review found no actionable issue and ran no tests.

On the final tree, `cargo +1.95.0 fmt --all --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. The focused native queue test passed 1/1; macOS all-target tests passed (71 library, 304 `interactive_demo`, 2 `native_render`; one live HTTPS test ignored); and `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0. The three actual pointer-focus test executions in these suite runs are listed in the [rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-native-setvalue-regression).

The running preview bundle is from tracked source `34799812`; `da9948b` adds only a Rust test and documentation, so its runtime code matches that bundle. CUA changed and restored the checkbox, radio selection, and text field. Native `SetValue` and keyboard typing both changed the accessible text value. See [native accessibility evidence](../evidence/native-accessibility.md). No performance benchmark was run and no performance claim is made.

## Remaining limits and next bounded target

Physical pointer/keyboard, VoiceOver, outbound clipboard behavior, IME/composition, and Windows/Linux runtime acceptance remain unverified. The flat macOS tree still lacks hierarchical relationships, complete ARIA mapping, complete Accessible Name computation, and text selection ranges. No accessibility-path benchmark is available.

Continue with a bounded CSS Text Level 3 `text-justify: inter-character` slice and its required legacy `distribute` alias. The current [W3C draft](https://www.w3.org/TR/css-text-3/#text-justify-property) marks the property at-risk, defines `distribute` as computing to `inter-character`, and requires that justification not break required shaping ligatures. Derive opportunities only from proven shaped-cluster boundaries; preserve source, hit, selection and copy geometry, plus the existing `auto`, `none` and `inter-word` output. Start with deterministic same-text-segment layout coverage and document any cross-node or script-specific exclusions. If a bounded cluster representation cannot satisfy these invariants, record the exact reason and choose the next supported CSS or JavaScript behavior. Benchmark the changed planner/layout path before making any performance claim; do not claim full CSS Text conformance.

## Invariants and workflow

- Preserve bounded deterministic queues, resource caps, Unicode context, source ranges, copy order, shaping clusters, and public APIs.
- Inspect current state before each change. Make one coherent verified commit at a time and obtain GPT-6 Luna High review of its exact SHA before the next commit.
- Update this handover and the archive ledger before stopping. Keep `.github/workflows/` absent, preserve the user's files, and do not push or open a PR without authorization.
