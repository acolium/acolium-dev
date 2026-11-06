# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; work remains on this branch. Live-input commit `d038cc42be18b9edf5f4678f772dcfbd0308875f` is based on `f631af3a38ac2f6f451fc062c1e905f68ee48782`; exact-SHA GPT-6 Luna High review rejected it for dropping carets beyond the rendered prefix. This follow-up clamps those offsets and bounds transform input before mapping.
- Preserve the user's `.gitignore` change, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent. Do not push or open a PR without authorization.
- The prior active plan is preserved in [the pre-caret-clamp snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-live-input-caret-clamp.md), with earlier provenance in [the pre-live-input snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-live-input-transform.md). Historical run evidence is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target and result

This correction applies composed CSS `text-transform` only to the grapheme-safe 4,096-byte source prefix, preserving the complete DOM value. Caret and selection offsets beyond the transformed or measured prefix clamp to its mapped visible end. The public `TextTransform` enum remains source-compatible; live textarea values are still untransformed.

The ten static-review items were reconciled against the committed source before this slice: findings 1–9 have deterministic code/tests or documented boundaries in the cited history; finding 10 remains unavailable through the native UI bridge. The current source details are in [native accessibility evidence](../evidence/native-accessibility.md#latest-source-cua-attach-attempt-live-input-transform-work-2026-11-06). No full CSS 3.0, ES2026, cross-platform, or browser-readiness claim is supported.

## Changes and verification

- Input transforms now start from the bounded source prefix, so a long borrowed `.value` does not trigger identity fallback merely because its complete string exceeds the display bound. Caret, selection, and pointer mapping retain source offsets; out-of-prefix caret/selection endpoints clamp through the crosswalk to the visible end.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed: workspace all-target check, workspace unit/doc tests, `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy. The focus replay regression ran once and passed in `interactive_demo`; the exact run is in the [focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-live-input-transform).
- The long-input regression first failed against the reviewed code; after bounding the transform source, temporarily restoring the rejected caret filter reproduced a missing caret, and the clamp fix passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-layout -p acro-interaction` passed 336 layout and 100 interaction tests. Targeted strict Clippy, formatting, `git diff --check`, no-CI, and local-link checks passed.
- The workspace gate passed before this small review correction and was not rerun afterward. The pointer-focus test was not rerun in this correction; its one pass in the preceding full gate remains recorded in the [focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-live-input-transform).
- CUA inventory listed the preview as running, but attachment by bundle ID timed out after 90 seconds and display-name lookup returned `Invalid app`. No current-tree screenshot, accessibility tree, or native input was obtained. No performance benchmark was run; no performance claim is made.

## Before/after, limits, and next target

- Before, long input values could fall back to identity and their out-of-prefix caret could disappear; after, only the bounded source prefix is transformed and endpoints clamp to the measured visible range. The complete `.value` and edit offsets remain unchanged.
- Live textarea values remain unchanged because row planning, scrolling, vertical navigation, and hit testing require multiline source/render mapping. Native pointer, keyboard, accessibility/VoiceOver, clipboard, IME, and Windows/Linux acceptance remain unverified.
- Next, add transformed live textarea values with source/render mapping across visual rows, preserving original `.value`, caret/selection, scroll, vertical navigation, and pointer-hit semantics. Add deterministic tests first; then retry native acceptance if the app bridge can attach. Keep CSS 3.0 and ES2026 readiness active, and make no performance claim without relevant benchmarks.

## Why this slice stops

The review correction is locally verified. Native acceptance could not be performed because the running preview was listed but CUA could not attach; the exact attempt and stale on-disk bundle identity are recorded in the evidence log. Continue with the textarea mapping target after this correction receives exact-SHA review.

## Invariants and review discipline

- Keep transform composition in `TextTransformComponents` without breaking the public enum; preserve source text, bounded Unicode context/work, and deterministic resource-cap fallback.
- Keep focus transitions and deferred input bounded, ordered, and correlated. Do not grow example-only queue policy when a small production extraction is justified.
- Review this commit's exact SHA with GPT-6 Luna High before creating another commit. Commit one verified concern at a time. Do not add hosted CI, push, or create a PR without authorization.
