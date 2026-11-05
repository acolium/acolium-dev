# Next Agent Plan

## Branch, tree, and constraints

- Continue on `codex/product-readiness-css-js-2026-10-23`. Source commit `f63e04f18666c9333e1af05060d3c0eb686dc9db` adds CSS Text Level 3 CJK `line-break:loose` breaks before qualifying wide suffixes; its exact-SHA GPT-6 Luna High review found no actionable findings.
- Preserve the pre-existing `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` remains absent. Do not push or open a PR without explicit authorization.
- The superseded handover is preserved in [the pre-suffix snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-suffix-rule.md); older history and rerun chronology remain in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## PR state

As of 2026-11-06, this local branch has no upstream tracking ref. GitHub branch search and open/all PR searches for `head:codex/product-readiness-css-js-2026-10-23` in `acolium/acolium-dev` returned no matches. No PR is associated with this branch. Read-only checks used the authenticated account `cyfung1031`.

## Third-party static review reconciliation

An independent read-only audit against source HEAD `f63e04f18666c9333e1af05060d3c0eb686dc9db` found no concrete runtime regression. Items 1–9 are resolved with source tests/evidence; item 10 remains evidence-limited:

1. Focus transitions use bounded FIFO `OwnerFocusQueue`. Mixed producers, result reordering, stale results, saturation, window deactivation, and reserved event capacity are covered in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaper ranges use safe original-text fallback. Empty, malformed, mid-scalar, out-of-range, and ligature-shaped cases are covered in [acro-layout](../../crates/acro-layout/src/lib.rs).
3. `TextTransformComponents` composes case, full-width, full-size-kana, and capitalization while preserving the public `TextTransform` enum. Lowercase/full-size-kana mapping and legacy projection have tests in [acro-style](../../crates/acro-style/src/lib.rs) and [acro-text](../../crates/acro-text/src/lib.rs).
4. The 16 MiB rendered-resource cap uses deterministic identity fallback and the bounded `transform_budget_fallback_count()` diagnostic.
5. Final_Sigma context crosses adjacent visible inline text resources within `DocumentLimits`; flow boundaries and supported replaced-inline cases have regressions. Narrow boundaries are documented in [text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap merging uses numeric `f32` equality, with signed-zero and one-ULP boundary tests.
7. The pointer-focus test teardown race is synchronized by a test-only FIFO result barrier; this is not evidence of changed production replay semantics. The latest full gate ran `pointer_focus_waits_for_transition_result_before_replaying_input` once successfully; no separate focused rerun occurred in this slice. Historical reruns are in the archive ledger.
8. Superseded handovers are archived with provenance and checked local links.
9. Queue ownership and tests are in the production `owner_focus` module. The 39,016-line example retains demo orchestration; the static review did not justify further extraction.
10. A current-source macOS preview bundle built successfully, but CUA could not bind to it. The exact failure and binary identity are in [native accessibility evidence](../evidence/native-accessibility.md). No current-source native pointer, keyboard, or AX interaction was observed. Physical-device input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and native accessibility performance remain unavailable or unverified.

## Current source slice: CJK loose suffixes

CSS Text Level 3 §5.2 permits breaks before `PO` characters with East Asian Width A/F/W in Chinese or Japanese. The implementation covers the complete ten-character intersection in pinned Unicode 15.0 data, four negative controls, non-CJK and other-mode exclusions, nonbreaking suppression, shaping-cluster integrity, and layout wrapping. The candidate set and benchmark details are in [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md#css-text-line-break-loose-suffix-opportunities).

Exact-SHA review of `f63e04f18666c9333e1af05060d3c0eb686dc9db` found no actionable findings. The reviewer checked the full source/tests/layout/benchmark/docs diff against CSS Text §5.2; it did not rerun tests or reproduce baseline benchmark values.

## Verification and performance evidence

- The focused planner and layout regressions passed 1/1 each. The planner test first failed at the expected new boundary before implementation.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed once after the final source change: workspace checks, unit/doc/example tests, and strict Clippy. The pointer-focus test passed once inside that run. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- A matched seven-sample optimized planner benchmark recorded synthetic CJK-loose medians of 199.000→235.188 µs at 4,097 bytes and 3,824.041→4,642.438 µs at 65,538 bytes; unknown-context controls stayed within 192.167–197.905 µs and 3,718.125–3,734.854 µs. Line counts and retained scratch were unchanged. This is a cost observation for the fixture, not a general performance claim; conditions and limits are in the linked evidence record.
- `RUSTUP_TOOLCHAIN=1.95.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` passed at source `f63e04f18666c9333e1af05060d3c0eb686dc9db`; packaged executable SHA-256: `2732d035a6d77d4bcf9ded3c9245bace81b5bc1b9e641bd02982c015c8ce9b68`. The CUA inventory reported the app running, but bind attempts by path and bundle ID timed out and display-name lookup returned `Invalid app`; no UI action or AX result was obtained.

## Next bounded target

Implement the bounded Turkish/Azerbaijani default case mappings required by CSS Text `text-transform`, after confirming the repository's Unicode 17 `SpecialCasing` data and inherited `lang` representation. Preserve the public transform enum, component composition, case→full-width→full-size-kana order, per-resource and collection budgets, and final-sigma behavior. Add deterministic lowercase/uppercase tests for `I`, `İ`, `i`, and `ı`, language inheritance/unknown-language controls, and any context rule required by the pinned data. Run focused text/layout checks, a relevant transform benchmark if available, and the broader local gate before committing. Stop this slice only after the diff is reviewed and the exact commit SHA receives GPT-6 Luna High review.

First actions:
1. Read [CSS text-transform evidence](../evidence/css-text-transform.md), `scripts/generate_unicode_titlecase.rs`, `crates/acro-text/src/unicode_lowercase_data.rs`, and the existing scalar pipeline/tests in `crates/acro-text/src/lib.rs`; inspect inherited `lang` handling in `crates/acro-style/src/lib.rs` and `build_final_sigma_context_map` in `crates/acro-layout/src/lib.rs`.
2. Establish the baseline with `CARGO_NET_OFFLINE=true cargo test -p acro-text lowercase_uses_unicode_17_mappings_and_final_sigma_context -- --nocapture`, `CARGO_NET_OFFLINE=true cargo test -p acro-style line_break_writing_system_follows_bounded_language_and_script_subtags -- --nocapture`, and `CARGO_NET_OFFLINE=true cargo test -p acro-layout lowercase_final_sigma_context_crosses_inline_dom_text_resources -- --nocapture`.
3. Check whether `crates/acro-layout/benches/final_sigma_context.rs` can provide a matched locale-mapping cost observation; add a focused benchmark only if it can isolate the new path. Make no performance claim without that comparison.

## Stop reason

The CJK loose-suffix slice is complete: focused regressions, the full local gate, paired benchmark, current-source bundle build, source review, and handover updates are recorded. The preceding handover review found two documentation omissions; this correction records the branch PR state and concrete first actions. Work stops here to obtain exact-SHA review of this documentation correction before starting the bounded locale-aware casing slice.

Keep the broader CSS 3.0 / ES2026 JavaScript / user-interactivity goal active. This work does not establish full standards conformance, cross-platform support, or production-browser readiness. Preserve the named user paths and CI/PR constraints above.
