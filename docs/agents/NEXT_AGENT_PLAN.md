# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. The source code and tests were validated at `0dcdab3a21ccd7c19841089372798b5dc5ec9d6b`; this handover is a docs-only update for open [PR #20](https://github.com/acolium/acolium-dev/pull/20), based on `main` at `774aab31940836cc9bd12b57bf39881d5a57a4c4`.
- PR #20 opened as a cumulative review of 1,654 commits and 975 paths; this handover adds one docs-only commit. It does not claim CSS 3.0, ES2026, or overall browser readiness. Open [PR #19](https://github.com/acolium/acolium-dev/pull/19) overlaps 469 paths (467 under `vendor/rquickjs`, plus `Cargo.toml` and `Cargo.lock`); coordinate merge order and reconcile those files.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` remains absent. Do not merge the PR or add hosted CI without authorization.
- The broader CSS 3.0, ES2026 JavaScript and full user-interactivity goal remains active. Overall readiness is not established.

## Target pursued and result

Verified bounded long-ASCII normal wrapping against a synthetic cross-resource `fi` ligature. At 32-pixel content width, joined `a fix` shapes `fi` as one cluster and fits on the first line. Split `f` and `ix` resources are shaped independently, measure 8 and 16 pixels, and start on the next line. This deterministic limitation probe changes no production behavior and does not claim system shaping or CSS Text conformance.

Third-party static-review findings 1–9 are addressed in committed code and regressions: bounded focus/input queues; safe source-text fallback for unmappable shaped ranges; composable transform components behind the compatible enum; deterministic counted identity fallback at the resource cap; bounded Final_Sigma context with a tested replaced-atomic boundary; numeric collapsed-gap comparison; pointer-focus replay synchronization; archived handovers; and queue extraction from the demo. Finding 10 remains unverified because CUA could not bind the current preview to a source-bound window. See [the archive ledger](NEXT_AGENT_PLAN.archive.md), [text-transform evidence](../evidence/css-text-transform.md), and [native accessibility evidence](../evidence/native-accessibility.md).

## Commits and review

- `f3e9fb8194f0c540b92488b310e783ad5a02dad3` — `layout: preserve long ASCII normal-wrap words`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `066364b185e32f4a33562582ff57ec2eddc0b009` — `docs: record bounded ASCII wrap follow-up`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `7fe202cde5980553a5e034b8e986f2b7d7a5853e` — `layout: pin cross-resource ligature limit`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `b1062fc697d09c1788b643fe21f7e3cbe1ccab99` — `docs: hand over cross-resource shaping limit`; exact-SHA review found one missing explicit stop reason, corrected in the next documentation commit. The reviewer found no source/evidence overclaim.
- `0dcdab3a21ccd7c19841089372798b5dc5ec9d6b` — `docs: explain shaping handover stop reason`; exact-SHA GPT-6 Luna High review found no actionable findings.
- This handover is a docs-only PR update. Record its commit SHA and exact-SHA review in the next handover.

## Verification and observations

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 at `0dcdab3a`: the no-hosted-CI assertion, formatting, workspace/all-target check, workspace tests, example tests, and strict Clippy passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` exited 0; render traces matched fixtures.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` first failed inside the command sandbox before launch with LaunchServices `-10822`. Retried with host GUI access, it exited 0: ten visual baselines, zoomed-overlay checks, and the block-scroll probe passed; tracked evidence stayed unchanged.
- `pointer_focus_waits_for_transition_result_before_replaying_input` passed once earlier on `f3e9`. It was rerun once on 2026-11-07 inside `interactive_demo`; all 304 example tests passed. No additional selective rerun was performed.
- `git diff --check origin/main...HEAD` reported 125 trailing-whitespace or final-blank-line findings across 29 newly vendored files under `vendor/rquickjs`; none were outside the vendored tree. Vendored source was left intact.
- No benchmark was run for the latest bounded work, so no new performance claim is made. The CUA attach attempts by bundle ID and package path each timed out after 70 seconds. No current-window pointer action, keyboard action, or accessibility tree was captured. Physical input, VoiceOver, outbound clipboard behavior, IME/composition, and Windows/Linux runtime behavior remain unverified.

## Why this bounded work stopped

The requested PR is open for review, and the current cross-resource ligature probe and its evidence are complete. Implementing cross-resource shaping needs a separate source-range, paint-ownership, caret, selection, and cluster-atomicity contract. This scope boundary does not complete or pause the broader readiness goal.

## Next bounded target and invariants

Design and prototype shaping across adjacent style-compatible inline text resources while preserving per-node UTF-8 source ranges, caret/selection mapping, paint ownership, and cluster atomicity. First inspect `TextMeasurer::shape_styled` and the layout shaping call in `crates/acro-layout/src/lib.rs`, `ShapedText`/`TextResources` in `crates/acro-text/src/lib.rs`, and source-range selection/caret tests. Use the existing limitation probe as the before-state and define an acceptance test before changing production APIs. Bound candidate-node/source bytes and stop at incompatible styles, preserved whitespace, replaced elements, or other source discontinuities unless the mapping contract proves them safe. If a cluster crossing DOM resources cannot be represented without losing source ownership, document that as an architecture boundary. Run relevant performance benchmarks before making performance claims.

Keep shaped clusters atomic and source ranges reversible. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`; keep `.github/workflows/` absent. Continue one verified local commit at a time and exact-SHA GPT-6 Luna High review before the next commit. PR #20 is open and must not be merged without authorization.

## Handover provenance

- The prior current plan is preserved byte-for-byte in [the pre-stop-reason snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-stop-reason-correction.md), SHA-256 `b4aa03e1b95bfb6d2bf46e3641ef756a7941cf5a380b0ed158066e123ebd9ae5`.
- Earlier shaping scope remains in [the pre-shaping-scope snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-cross-resource-ligature-scope.md) and [the archive ledger](NEXT_AGENT_PLAN.archive.md).
