# Archived Next Agent Plan — before CJK loose suffix rule

Archived from `NEXT_AGENT_PLAN.md` at source HEAD `edf2de321d0e9aa91b3b8d07b28a062bc01254ac`, before the suffix implementation. The target below is historical; continue from the current [handover](NEXT_AGENT_PLAN.md). Relative links remain rooted in `docs/agents/`.

# Next Agent Plan

## Current branch, tree, and constraints

- Continue on `codex/product-readiness-css-js-2026-10-23`. Source commit `3627ddc61793f4965603ebabeef293db69af4105` adds the CSS Text Level 3 CJK loose-prefix rule; its exact-SHA GPT-6 Luna High review found no actionable findings.
- Preserve the pre-existing `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` remains absent. Do not push or open a PR without explicit authorization.
- The superseded handover is preserved in [the pre-prefix snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-prefix-rule.md); older decision and test history remains in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Third-party review reconciliation

The ten findings are resolved or have explicit evidence limits at the current source tree. Their detailed dispositions were verified against the files linked below and are retained in the [previous handover snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-prefix-rule.md).

1. Focus transitions use bounded FIFO `OwnerFocusQueue`, with deterministic mixed-producer, reordering, saturation, deactivation, and reserved-capacity tests in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaper ranges use safe original-text fallback, with empty, malformed, mid-scalar, out-of-range, and ligature-shaped coverage in [acro-layout](../../crates/acro-layout/src/lib.rs).
3. `TextTransformComponents` composes case, full-width, and full-size-kana while preserving the public `TextTransform` enum; shared-pipeline behavior is covered in [acro-style](../../crates/acro-style/src/lib.rs) and [acro-text](../../crates/acro-text/src/lib.rs).
4. The 16 MiB rendered-resource cap has deterministic identity fallback and a bounded `transform_budget_fallback_count()` diagnostic.
5. Final_Sigma context crosses adjacent visible inline text resources within `DocumentLimits`; the narrow boundaries and regressions are in [text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap merging uses numeric `f32` equality, with signed-zero and one-ULP boundary tests.
7. The intermittent pointer-focus test failure was isolated to test teardown. A test-only FIFO dispatch-result barrier synchronizes worker completion before shutdown; production replay correctness is not inferred from this test fix. The [archive ledger](NEXT_AGENT_PLAN.archive.md) records every historical rerun; the current workspace gate also ran this example test once successfully.
8. Superseded handovers are archived with provenance and checked local links.
9. Bounded queue ownership and tests are in production module `owner_focus`; `interactive_demo.rs` retains example orchestration and replay. The review did not justify extracting more adapter code.
10. Native UI interaction was tested with the running Acrolium Preview: pointer/AX checkbox toggling, pointer and keyboard radio changes, AX text `SetValue`, and keyboard text editing all worked; the input fixture was restored. The UI did not expose its source revision, so this does not prove the binary corresponds to the current commit. Physical-device input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and accessibility performance remain unavailable or unverified; see [native accessibility evidence](../evidence/native-accessibility.md#current-source-cua-acceptance).

## Current slice: CJK loose prefixes

CSS Text Level 3 §5.2 allows breaks after `PR` characters with East Asian Width A/F/W in Chinese or Japanese writing systems. The implementation covers the complete intersection in pinned Unicode 15.0 data: U+00A4, U+00B1, U+20AC, U+2116, U+FE69, U+FF04, U+FFE1, U+FFE5, and U+FFE6. Negative-width PR controls, other modes and writing systems, nonbreaking classes, shaped-cluster boundaries, and a layout wrapping case are covered. The current rule and exact property table are in [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md#css-text-line-break-loose-prefix-opportunities).

Commit `3627ddc61793f4965603ebabeef293db69af4105` received exact-SHA GPT-6 Luna High review with no actionable findings. The reviewer inspected the full diff and current CSS Text/property references; it did not run tests. The local gate below is the verification evidence.

## Verification and performance evidence

- The planner regression first failed at the expected new boundary, then passed after implementation. The focused `acro-text` planner and `acro-layout` layout regressions passed 1/1 each.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed once after the final source change: formatting, workspace all-target check, unit and doc tests, example tests, and strict Clippy. This includes one successful run of `pointer_focus_waits_for_transition_result_before_replaying_input`; it was not separately rerun in this slice. `git diff --check` and `./scripts/assert-no-ci.sh` also passed.
- A matched optimized `line_planner` benchmark measured the same repeated fixture with all nine eligible and four negative PR characters before and after. Seven-sample medians on Darwin 23.6.0 arm64 / Rust 1.95.0 showed CJK-loose time increased from 189.005 to 222.701 µs at 4,098 bytes and from 3,708.750 to 4,431.500 µs at 65,536 bytes. Unknown-context controls stayed within 186.830–186.901 µs and 3,622.271–3,624.625 µs. Line counts and retained scratch capacities were unchanged. This feature-dense synthetic result is a cost observation, not a general performance claim. Full conditions and limitations are in [the evidence record](../evidence/unicode-line-break-boundaries.md#css-text-line-break-loose-prefix-opportunities).
- Native CUA values were restored. This slice did not run render-smoke or native pixel capture. The open preview binary's source revision remains unverified.

## Next bounded target

Implement the companion CSS Text Level 3 §5.2 CJK `line-break:loose` rule allowing a break before characters with Unicode line-break class `PO` and East Asian Width A/F/W. This is a separate rule from the completed prefix case.

Acceptance: derive the complete eligible set from the repository's pinned Unicode 15.0 line-break data and official EastAsianWidth properties; show the baseline forbids each new boundary; add deterministic positive and negative planner tests for supported CJK context, unknown/non-CJK and auto/normal/strict contexts, GL/WJ/ZWJ suppression, and shaping-cluster atomicity; add a layout wrapping regression and matched before/after planner benchmark. Preserve mandatory breaks, source ranges, bounded scratch, and existing priority rules. Record synthetic cost and limits without claiming page performance. Stop this slice when its focused tests and the full local gate pass, the diff is reviewed, and its exact commit SHA receives GPT-6 Luna High review.

## Stop reason

The bounded CJK loose-prefix slice is complete: its regression tests, full local gate, matched benchmark, and source-commit review are recorded. This session pauses to close out the handover and obtain exact-SHA review of this documentation correction before starting the companion suffix slice. Review of the preceding handover commit `efbfb8e09111230ae6925d6bf06ccce57528ccd8` found one omission—the explicit stop reason—which this update fixes.

Keep the broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness goal active. Do not claim full standards conformance, cross-platform support, or production-browser readiness without evidence. Preserve the named user paths and CI/PR constraints above.
