# Superseded handover snapshot — 2026-11-06 before CJK centered-punctuation expansion

Archived from `NEXT_AGENT_PLAN.md` while its source reference was `4710e446ade364c528818779820eee5715f0e105`. The statements below preserve the prior handover verbatim for provenance; its source tip and next target are superseded by the current [handover](NEXT_AGENT_PLAN.md). Pointer-focus reruns are retained in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

---

# Next Agent Plan

## Current branch and constraints

- Stay on `codex/product-readiness-css-js-2026-10-23`; current source tip is `4710e446ade364c528818779820eee5715f0e105`.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` is absent. Do not push or open a PR without explicit authorization.
- The prior handover is preserved in the [dated snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-loose-linebreak.md); earlier provenance and pointer-focus reruns remain in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

## Third-party review reconciliation

All ten findings have current-source dispositions. The review baseline was `19372276cf59cf1d22e4fbc5f61fb4e76d250a03`; subsequent source commits were `3e6c440c`, `7af042d7`, and `4710e446`.

1. Focus transitions use bounded FIFO `OwnerFocusQueue` storage. Mixed producers, result reordering, saturation, window deactivation, and reserved event capacity have deterministic tests in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaper ranges fall back to original-text shaping. Empty, malformed, mid-scalar, out-of-range, and ligature-shaped cases are covered in [acro-layout](../../crates/acro-layout/src/lib.rs).
3. `TextTransformComponents` composes case, full-width, and full-size-kana while preserving the public `TextTransform` enum; lowercase/full-size-kana follows the shared pipeline in [acro-style](../../crates/acro-style/src/lib.rs) and [acro-text](../../crates/acro-text/src/lib.rs).
4. The 16 MiB rendered-resource cap uses deterministic identity fallback. `transform_budget_fallback_count()` gives a bounded diagnostic; cap exhaustion is tested and documented as deterministic degradation.
5. Final_Sigma context crosses adjacent visible inline text resources within `DocumentLimits`. Split/joined and boundary regressions cover hidden/out-of-flow content, block/flex items, `<br>`, and supported replaced inline elements. Narrow boundaries and unsupported language-specific casing are documented in [text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap adjacency uses numeric `f32` equality: signed zero merges, while a deterministic one-ULP difference stays separate.
7. The intermittent pointer-focus failure was a test teardown race. A test-only FIFO dispatch-result barrier waits for worker completion before shutdown; this does not prove a production replay fix. Historical stress and every rerun are in the [archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-cjk-fixture-correction).
8. Superseded handovers are archived with provenance and local links checked.
9. Bounded focus-transition and deferred-event ownership, admission bounds, ordering, and tests live in the production `owner_focus` module. `interactive_demo.rs` retains adapter-specific orchestration and replay; no broader extraction was justified by this review.
10. Available macOS CUA acceptance is recorded in [native accessibility evidence](../evidence/native-accessibility.md#current-source-cua-acceptance). It covers pointer controls/selection, keyboard focus/editing, and native AX `SetValue`. Physical input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and an accessibility performance benchmark remain unavailable or unverified.

## Commits and exact-SHA reviews

- `6b6d3478972aacaf4ea4634fb61a9b82033c12cc` records current-source CUA acceptance and handover provenance; exact-SHA GPT-6 Luna High review found no actionable findings.
- `4710e446ade364c528818779820eee5715f0e105` adds the CJK `line-break:loose` opportunity for U+30FB with planner/layout tests and a paired benchmark. Exact-SHA review found one documentation omission: the architecture summary still described all language-specific rules as unsupported. This handover and the architecture summary correct that statement.
- This handover and architecture correction form the closing documentation commit for this slice; obtain its exact-SHA review before any next commit.

## Verification and performance evidence

- TDD: the new `acro-text` regression first failed because CJK `loose` lacked the baseline-forbidden U+30FB boundary. After implementation, focused planner and layout tests each passed 1/1.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed: workspace check, unit tests, doc tests, all example tests, and Clippy. The `interactive_demo` suite passed 304/304, including `pointer_focus_waits_for_transition_result_before_replaying_input` once in this gate.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed after the handover and architecture edits. A local-target link check covered 172 Markdown files and found no missing targets.
- The paired `line_planner` benchmark used 7-sample medians on Darwin 23.6.0 arm64 with Rust 1.95.0. At 4,098 bytes, CJK `loose` measured 183.132 µs before and 227.408 µs after; unknown context measured 177.095 µs and 181.557 µs. At 65,538 bytes, CJK measured 3,479.938 µs and 4,894.375 µs; unknown context measured 3,491.104 µs and 3,425.396 µs. The CJK-specific synthetic samples took longer; this supports no general page-latency claim. Details and line counts are in [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md).
- CUA native acceptance is from source `7af042d7`, before the line-break change; no CUA rerun was performed for `4710e446`. No performance claim is made for native accessibility.

## Stop point and next bounded target

The U+30FB case is implemented and the ten static-review findings have dispositions. Continue the broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness work; Acrolium is not claimed to be a fully ready or conformant browser.

Next implement the remaining centered punctuation marks listed for CJK `line-break:loose` in [CSS Text Level 3 §5.2](https://www.w3.org/TR/css-text-3/#line-break-property): U+FF1A, U+FF1B, U+FF65, U+203C, U+2047, U+2048, U+2049, U+FF01, and U+FF1F. First pin which boundaries the Unicode baseline already permits. Preserve non-CJK/unknown contexts, other line-break modes, mandatory breaks, nonbreaking classes, grapheme/shaping-cluster atomicity, ranges, and bounded scratch. Add planner/layout regressions and a paired planner benchmark. Leave the separate prefix/suffix tailoring out of scope.

## Invariants

- Keep queues, Unicode context, rendered resources, and layout scratch bounded and deterministic. Preserve original source ranges, shaping clusters, and the public `TextTransform` API.
- Commit one coherent verified concern at a time and obtain exact-SHA GPT-6 Luna High review before the next commit.
- Keep `.github/workflows/` absent; preserve the named user-owned paths; do not push or create a PR without authorization.
- Do not claim full CSS 3.0, full ES2026, cross-platform, physical-device, VoiceOver, or production-browser readiness without matching evidence.
