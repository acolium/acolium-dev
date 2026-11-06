# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; source head: `7fe202cde5980553a5e034b8e986f2b7d7a5853e` (`layout: pin cross-resource ligature limit`). No upstream is configured; PR association was not checked. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` remains absent.
- The CSS 3.0, ES2026 JavaScript and full user-interactivity goal remains active. Overall readiness is not established.

## Target pursued and result

Verified the current long-ASCII normal-wrap path against a synthetic cross-resource `fi` ligature. At 32-pixel content width, joined `a fix` shapes `fi` as one cluster and fits on the first line. Split `f` and `ix` resources are shaped independently, measure 8 and 16 pixels, and start on the next line. This is a deterministic limitation probe; it does not claim system shaping or CSS Text conformance and changes no production behavior.

Third-party findings 1–9 remain addressed in committed code and regressions: bounded focus/input queues; safe source-text fallback for unmappable shaped ranges; composable transform components behind the compatible enum; deterministic counted identity fallback at the resource cap; bounded Final_Sigma context and a tested replaced-atomic boundary; numeric collapsed-gap comparison; pointer-focus replay synchronization; archived handovers; and queue extraction from the demo. Finding 10 remains unverified because CUA could not bind the current preview to a window. See [the archive ledger](NEXT_AGENT_PLAN.archive.md), [text-transform evidence](../evidence/css-text-transform.md), and [native accessibility evidence](../evidence/native-accessibility.md).

## Commits and review

- `f3e9fb8194f0c540b92488b310e783ad5a02dad3` — `layout: preserve long ASCII normal-wrap words`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `066364b185e32f4a33562582ff57ec2eddc0b009` — `docs: record bounded ASCII wrap follow-up`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `7fe202cde5980553a5e034b8e986f2b7d7a5853e` — `layout: pin cross-resource ligature limit`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `b1062fc697d09c1788b643fe21f7e3cbe1ccab99` — `docs: hand over cross-resource shaping limit`; exact-SHA review found one missing explicit stop reason, corrected in this documentation follow-up. The reviewer found no source/evidence overclaim.
- This handover records the commits above; its own documentation commit SHA and review result must be recorded in the next handover.

## Verification and observations

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-layout` exited 0 on 7fe: 350 passed, 0 failed; doc-tests passed (0 tests). `cargo +1.95.0 fmt --all -- --check` and `git diff --check` passed.
- The new focused ligature test first failed because its helper selected the wrong fragment, then because its comparison used absolute page Y coordinates. After selecting exact source ranges and normalizing to each block, it passed; the final assertions also verify widths and the `fi` cluster. An earlier full-suite invocation exposed all 350 unit tests passing but did not return the process status; the final explicit full-suite run above completed successfully.
- `pointer_focus_waits_for_transition_result_before_replaying_input` passed once in the `interactive_demo` suite on f3e9. It was not rerun during this continuation; the 7fe `acro-layout` suite does not include it.
- No benchmark was run for this test/documentation-only limitation probe. No performance claim is made.
- The f3e9 preview package validated with executable SHA-256 `0a2f58e8acda2b158197f26da2757ffae52c5c7247523d78f27be6188b15e8b5`. CUA listed it as running, but attachment by bundle ID and direct package path each timed out after 70 seconds. No source-bound window, screenshot, accessibility tree, pointer or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux and accessibility performance remain unverified.

## Why this bounded work stopped

The synthetic cross-resource ligature probe and its evidence are complete. Implementing cross-resource shaping needs a separate source-range, paint-ownership and selection-mapping contract, so it is the next bounded target rather than an unverified extension of this probe. This scope boundary does not complete or pause the broader readiness goal.

## Known limits and next bounded target

Cross-resource ligature shaping is unsupported: layout shapes one DOM text resource at a time, and the normal-wrap preflight sums measured per-resource widths. General/non-ASCII normal-wrap lookahead remains capped at 2,048 source bytes; same-style ASCII alphanumeric continuation is bounded by 16 MiB, 64 nodes and 64 cumulative inline-ancestor steps. These limits do not establish arbitrary cross-node shaping or overall CSS Text conformance.

Next target: design and prototype shaping across adjacent style-compatible inline text resources while preserving per-node UTF-8 source ranges, caret/selection mapping, paint ownership and cluster atomicity. First inspect `TextMeasurer::shape_styled` and the layout shaping call in `crates/acro-layout/src/lib.rs`, `ShapedText`/`TextResources` in `crates/acro-text/src/lib.rs`, and the source-range selection/caret tests. Use the existing limitation probe as the before-state and define an explicit acceptance test before changing production APIs. Bound candidate-node/source bytes and stop at incompatible styles, preserved whitespace, replaced elements or other source discontinuities unless the mapping contract proves them safe. If a cluster crossing DOM resources cannot be represented without losing source ownership, document that as a separate architecture boundary instead of fabricating a mapping. Run relevant performance benchmarks before any performance claim.

## Handover provenance and invariants

- The prior current plan is preserved byte-for-byte in [the pre-stop-reason snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-stop-reason-correction.md), SHA-256 `b4aa03e1b95bfb6d2bf46e3641ef756a7941cf5a380b0ed158066e123ebd9ae5`. Earlier provenance remains in [the pre-shaping-scope snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-cross-resource-ligature-scope.md) and [the archive ledger](NEXT_AGENT_PLAN.archive.md).
- Keep shaped clusters atomic and source ranges reversible. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`; keep `.github/workflows/` absent. Continue one verified local commit at a time and exact-SHA GPT-6 Luna High review before the next commit. No push or PR without explicit authorization.
