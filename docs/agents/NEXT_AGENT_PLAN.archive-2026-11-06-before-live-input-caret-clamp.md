# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; work remains on this branch. The live-input slice is based on `f631af3a38ac2f6f451fc062c1e905f68ee48782` and is committed with this handover. Resolve its exact SHA with `git rev-parse HEAD`.
- Preserve the user's `.gitignore` change, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent. Do not push or open a PR without authorization.
- The prior active plan is preserved in [the pre-live-input snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-live-input-transform.md); historical run evidence is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target and result

The bounded slice applies composed CSS `text-transform` to non-empty single-line input values while preserving the DOM value and translating source UTF-8 caret, selection, and pointer offsets through the rendered-text crosswalk. Placeholder behavior remains intact. Live textarea values are not transformed yet. The public `TextTransform` enum remains source-compatible.

The ten static-review items were reconciled against the committed source before this slice: findings 1–9 have deterministic code/tests or documented boundaries in the cited history; finding 10 remains unavailable through the native UI bridge. The current source details are in [native accessibility evidence](../evidence/native-accessibility.md#latest-source-cua-attach-attempt-live-input-transform-work-2026-11-06). No full CSS 3.0, ES2026, cross-platform, or browser-readiness claim is supported.

## Changes and verification

- Input values now use the existing bounded transform resources; source values and copy data remain original. Caret and selection geometry and pointer-hit results map across expansions and contractions. Style equality includes composed-transform overrides, and the text-resource builder exposes source-to-rendered range mapping.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed: workspace all-target check, workspace unit/doc tests, `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy. The focus replay regression ran once and passed in `interactive_demo`; the exact run is in the [focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-live-input-transform).
- Focused style, layout, text-resource, and interaction regressions passed, including Turkish casing, composed-style invalidation, expansion/contraction caret-selection mapping, and pointer mapping. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh`, and the explicit `.github/workflows/` absence check passed after the final edits.
- CUA inventory listed the preview as running, but attachment by bundle ID timed out after 90 seconds and display-name lookup returned `Invalid app`. No current-tree screenshot, accessibility tree, or native input was obtained. No performance benchmark was run; no performance claim is made.

## Before/after, limits, and next target

- Before, non-empty live input values ignored `text-transform`; after, only their rendered form is transformed and source byte offsets map to rendered caret, selection, and pointer positions. The 4,096-byte control-render bound remains.
- Live textarea values remain unchanged because row planning, scrolling, vertical navigation, and hit testing require multiline source/render mapping. Selection endpoints beyond the visible transformed prefix remain subject to the existing visibility behavior. Native pointer, keyboard, accessibility/VoiceOver, clipboard, IME, and Windows/Linux acceptance remain unverified.
- Next, add transformed live textarea values with source/render mapping across visual rows, preserving original `.value`, caret/selection, scroll, vertical navigation, and pointer-hit semantics. Add deterministic tests first; then retry native acceptance if the app bridge can attach. Keep CSS 3.0 and ES2026 readiness active, and make no performance claim without relevant benchmarks.

## Why this slice stops

The single-line input slice and full local gate are complete. Native acceptance could not be performed because the running preview was listed but CUA could not attach; the exact attempt and stale on-disk bundle identity are recorded in the evidence log. Continue with the textarea mapping target after this commit receives exact-SHA review.

## Invariants and review discipline

- Keep transform composition in `TextTransformComponents` without breaking the public enum; preserve source text, bounded Unicode context/work, and deterministic resource-cap fallback.
- Keep focus transitions and deferred input bounded, ordered, and correlated. Do not grow example-only queue policy when a small production extraction is justified.
- Review this commit's exact SHA with GPT-6 Luna High before creating another commit. Commit one verified concern at a time. Do not add hosted CI, push, or create a PR without authorization.
