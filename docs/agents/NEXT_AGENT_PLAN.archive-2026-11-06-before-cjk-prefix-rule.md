# Archived Next Agent Plan — before CJK loose prefix rule

Archived from `NEXT_AGENT_PLAN.md` at source HEAD `67d6c44f35400716fc065a8a17d12a76f7b0a4da`, before the loose-prefix implementation. The next target below is historical; continue from the current [handover](NEXT_AGENT_PLAN.md). Relative links remain rooted in `docs/agents/`.

# Next Agent Plan

## Current branch and constraints

- Stay on `codex/product-readiness-css-js-2026-10-23`. The latest source commit is `46ce72d83e19484495ffcd310228bde54139ba84`; `dfa722b6e4bdf17cb56130bf78b1e100332411a3` is its documentation-only benchmark correction.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` is absent. Do not push or open a PR without explicit authorization.
- The prior handover is preserved in the [dated snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-centered-set.md); test chronology remains in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

## Third-party review reconciliation

All ten findings have current-source dispositions. The review baseline was `19372276cf59cf1d22e4fbc5f61fb4e76d250a03`; subsequent source commits include `3e6c440c`, `7af042d7`, `4710e446`, and `46ce72d8`.

1. Focus transitions use bounded FIFO `OwnerFocusQueue` storage. Mixed producers, result reordering, saturation, window deactivation, and reserved event capacity have deterministic tests in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaper ranges fall back to original-text shaping. Empty, malformed, mid-scalar, out-of-range, and ligature-shaped cases are covered in [acro-layout](../../crates/acro-layout/src/lib.rs).
3. `TextTransformComponents` composes case, full-width, and full-size-kana while preserving the public `TextTransform` enum; lowercase/full-size-kana follows the shared pipeline in [acro-style](../../crates/acro-style/src/lib.rs) and [acro-text](../../crates/acro-text/src/lib.rs).
4. The 16 MiB rendered-resource cap uses deterministic identity fallback. `transform_budget_fallback_count()` gives a bounded diagnostic; cap exhaustion is tested and documented as deterministic degradation.
5. Final_Sigma context crosses adjacent visible inline text resources within `DocumentLimits`. Split/joined and boundary regressions cover hidden/out-of-flow content, block/flex items, `<br>`, and supported replaced inline elements. Narrow boundaries and unsupported language-specific casing are documented in [text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap adjacency uses numeric `f32` equality: signed zero merges, while a deterministic one-ULP difference stays separate.
7. The intermittent pointer-focus failure was a test teardown race. A test-only FIFO dispatch-result barrier waits for worker completion before shutdown; this does not prove a production replay fix. Historical stress and every rerun are in the [archive ledger](NEXT_AGENT_PLAN.archive.md).
8. Superseded handovers are archived with provenance and local links checked.
9. Bounded focus-transition and deferred-event ownership, admission bounds, ordering, and tests live in the production `owner_focus` module. `interactive_demo.rs` retains adapter-specific orchestration and replay; no broader extraction was justified by this review.
10. Available macOS CUA acceptance is recorded in [native accessibility evidence](../evidence/native-accessibility.md#current-source-cua-acceptance). It covers pointer controls/selection, keyboard focus/editing, and native AX `SetValue`. Physical input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and an accessibility performance benchmark remain unavailable or unverified.

## Commits and exact-SHA reviews

- `6b6d3478972aacaf4ea4634fb61a9b82033c12cc` records current-source CUA acceptance; exact-SHA GPT-6 Luna High review found no actionable findings.
- `4710e446ade364c528818779820eee5715f0e105` added the U+30FB CJK `line-break:loose` case. Review found a stale architecture summary, corrected by docs commit `c4daf41173eeb5310543e27debc07a3a192bc0f5`; its exact-SHA review found no actionable findings.
- `46ce72d83e19484495ffcd310228bde54139ba84` added the remaining nine centered marks. Review found the recorded before/after benchmark fixture was not reproducible from history. Docs commit `dfa722b6e4bdf17cb56130bf78b1e100332411a3` reran both implementations on the same expanded fixture; exact-SHA review found no actionable findings.
- This handover and rerun-ledger update form the closing documentation commit for this slice. Obtain its exact-SHA review before any next commit.

## Verification and performance evidence

- Baseline pinning found all ten centered-mark boundaries forbidden by the Unicode baseline. Before implementation, the expanded planner regression failed at U+FF1A as expected. The first red run also exposed an unused-variable warning; that was fixed before a clean repeat, which failed at the same expected assertion.
- After implementation, the focused `acro-text` planner and `acro-layout` tests passed 1/1 each. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace check, unit/doc tests, all example tests, and Clippy. The `interactive_demo` suite passed 304/304; `native_render` passed 2/2. The pointer-focus regression ran once in each of the two full gates for these line-break batches; both passed. Details are in the [rerun ledger](NEXT_AGENT_PLAN.archive.md).
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed for the source commit. Recheck lightweight documentation policy and links after editing this handover.
- The matched `line_planner` benchmark used the committed repeated ten-mark fixture for both implementations, Darwin 23.6.0 arm64, Rust 1.95.0, 7-sample medians, 24 iterations at 4 KiB and 2 at 64 KiB. With only U+30FB enabled, CJK/unknown contexts measured 196.733/185.806 µs and 3,800.354/3,542.771 µs. With all ten marks enabled, they measured 229.436/186.495 µs and 4,694.521/3,544.459 µs. Line counts stayed 29 and 456. The added CJK candidate work raised these synthetic planner times; this is not a page-latency or general performance claim. Full rows and the earlier U+30FB pair are in [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md).
- Native CUA acceptance is from source `7af042d7`, before the line-break changes; it was not rerun for `46ce72d8`. No performance claim is made for native accessibility.

## Stop point and next bounded target

The ten centered marks explicitly listed in [CSS Text Level 3 §5.2](https://www.w3.org/TR/css-text-3/#line-break-property) now have CJK `line-break:loose` opportunities. Prefix and suffix tailoring remain unsupported. Continue the broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness work; Acrolium is not claimed to be a fully ready or conformant browser.

Next implement one CSS Text Level 3 `line-break:loose` CJK prefix rule: allow a break after prefix characters whose Unicode line-break class is `PR` and whose East Asian Width is Ambiguous, Fullwidth, or Wide. First identify representative positive and negative code points from the repository's pinned Unicode data and confirm the Unicode baseline for each boundary. Preserve non-CJK/unknown contexts, other line-break modes, mandatory breaks, nonbreaking classes, grapheme/shaping-cluster atomicity, source ranges, and bounded scratch. Add planner/layout regressions and a paired benchmark. Leave the separate suffix rule out of scope.

## Invariants

- Keep queues, Unicode context, rendered resources, and layout scratch bounded and deterministic. Preserve original source ranges, shaping clusters, and the public `TextTransform` API.
- Commit one coherent verified concern at a time and obtain exact-SHA GPT-6 Luna High review before the next commit.
- Keep `.github/workflows/` absent; preserve the named user-owned paths; do not push or create a PR without authorization.
- Do not claim full CSS 3.0, full ES2026, cross-platform, physical-device, VoiceOver, or production-browser readiness without matching evidence.
