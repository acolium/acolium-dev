# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Audited HEAD before this documentation update: `dd6ee5ec6265089d27ebed32f0af89009f9838f2`; source and test files are unchanged from `f63e04f18666c9333e1af05060d3c0eb686dc9db`.
- The branch has no upstream tracking ref. The 2026-11-06 read-only GitHub branch and PR searches found no associated PR. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent.
- Superseded handover provenance is in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-suffix-rule.md); historical checks and every recorded pointer-focus rerun are in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile the ten third-party static-review findings against exact committed HEAD, then retry current-source macOS UI/AX access. Findings are hypotheses; source/tests and runtime evidence are reported separately.

## Completed

- Findings 1–9 are covered in the current source/tests: `OwnerFocusQueue` producer/order/saturation/deactivation cases in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs); invalid-range and ligature fallback cases plus Final_Sigma boundary cases in [acro-layout](../../crates/acro-layout/src/lib.rs); composable transform/legacy projection cases in [acro-style](../../crates/acro-style/src/lib.rs); deterministic budget fallback in [acro-text](../../crates/acro-text/src/lib.rs); and the test-only focus-result barrier in [interactive_demo.rs](../../crates/acro-platform-macos/examples/interactive_demo.rs). The archive ledger retains exact test names and every recorded rerun.
- The preview bundle built from `f63e04f` has executable SHA-256 `2732d035a6d77d4bcf9ded3c9245bace81b5bc1b9e641bd02982c015c8ce9b68`. CUA listed it as running but `getApp` by bundle ID timed out after 30 seconds. No current-source pointer, keyboard, or AX interaction was observed; details are in [native accessibility evidence](../evidence/native-accessibility.md).

## Verification actually performed

- Read-only exact-HEAD source/test audit — findings 1–9 checked; finding 10 remains runtime-unverified.
- CUA app inventory — `Acrolium Preview` listed as running; bundle-ID attach timed out at 30 seconds; no UI/AX result.
- `git diff f63e04f..dd6ee5e -- crates` — empty.
- The prior CJK suffix commit passed focused planner/layout tests, the full `scripts/check-local.sh` gate, the matched seven-sample benchmark, and exact-SHA review. Its cost observations and full limits are in [Unicode line-break evidence](../evidence/unicode-line-break-boundaries.md#css-text-line-break-loose-suffix-opportunities).
- Historical pointer-focus test reruns, including failures and successful repetitions, are retained in the archive ledger; no test was rerun in this audit/retry.

## Verification not performed

- Current-source native pointer, keyboard, and accessibility interaction: CUA could not attach.
- Physical-device input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and native accessibility performance remain unverified.
- No source tests or benchmarks were rerun for this documentation-only update.

## Before/after observations

- No source or test behavior changed. The follow-up CUA attempt reproduced the attach failure while the app inventory still reported the preview running.
- Older successful CUA runs are bound to their recorded older source revisions and do not prove current-source behavior.

## Known limitations / risks

- The static review is resolved for items 1–9 at source/test level; item 10 remains limited by the unavailable current-source UI/AX observation.
- The CJK suffix benchmark records a synthetic fixture cost increase; it is not a general performance claim. No new performance claim is made here.
- Broader CSS, JavaScript, native, and cross-platform readiness remains unproven.

## Why this agent stopped

- The review reconciliation is complete. The current-source app remains inaccessible through CUA after one bounded retry, so native interaction acceptance cannot be established in this environment.
- This documentation commit must receive exact-SHA GPT-6 Luna High review before another commit.

## Next bounded target

Add a narrow Turkish/Azerbaijani uppercase and capitalization mapping for `i` → `İ`, driven by inherited `lang`, while preserving `TextTransform` and `TextTransformComponents` compatibility. Do not add locale-sensitive lowercase until Unicode 17 `Before_Dot` / `After_I` context can be implemented correctly with bounded combining-class scans. Add text, style inheritance/override, and layout regressions; benchmark the new path before making any performance claim.

## Invariants to preserve

- Keep public transform enum compatibility and component composition; preserve case → full-width → full-size-kana ordering and deterministic resource/crosswalk budgets.
- Preserve default Unicode casing and Final_Sigma behavior for non-Turkic languages.
- Keep locale context bounded and inherited/reset through the existing style traversal; add no dependency without a demonstrated need.
- Keep `.github/workflows/` absent; do not push or create a PR without explicit authorization.

## Recommended first actions

1. Inspect `docs/evidence/css-text-transform.md`, `scripts/generate_unicode_titlecase.rs`, and the scalar pipeline/tests in `crates/acro-text/src/lib.rs`.
2. Inspect bounded language parsing and inheritance in `crates/acro-style/src/css.rs` and `crates/acro-style/src/lib.rs`, plus transform-option construction in `crates/acro-layout/src/lib.rs`.
3. Run the focused baseline tests:
   - `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test -p acro-text lowercase_uses_unicode_17_mappings_and_final_sigma_context -- --nocapture`
   - `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test -p acro-style line_break_writing_system_follows_bounded_language_and_script_subtags -- --nocapture`
   - `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test -p acro-layout lowercase_final_sigma_context_crosses_inline_dom_text_resources -- --nocapture`

## Do not assume

- Current-source macOS interaction, physical input, VoiceOver, clipboard, IME, Windows/Linux, or native accessibility performance is verified.
- Turkish/Azerbaijani lowercase is supported; its conditional context is intentionally deferred.
- The synthetic CJK benchmark predicts general workload performance.

## PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI; `.github/workflows/` must remain absent.
