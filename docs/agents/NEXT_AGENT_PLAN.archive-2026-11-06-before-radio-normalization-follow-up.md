# Next Agent Plan

## Current state

- Continue on `codex/product-readiness-css-js-2026-10-23`; the latest code-changing commits in this batch are `3874df1ef26a2b3b17ac68d1d5309539a5e037b8` and `fb9d7b377b82e083b1a1203c108a959f787cea1a`. Later commits `a5603168b57afe56b3384a0b79071255a6702abf` and `8e4af93b6bbf61eff48472285e3aa06533e15154` only update evidence documentation.
- Those four commits each received an exact-SHA GPT-6 Luna High review before the next commit and were accepted. The first handover rewrite, `4e4e8ebfa4f73bbcb0d002856f5836e1e64fa29d`, was rejected for two metadata phrases; this follow-up corrects them. See the archive ledger.
- The previous active plan is preserved byte-for-byte in [the pre-reconciliation snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-static-review-reconciliation.md). Detailed evidence and historical reruns remain in [the archive ledger](NEXT_AGENT_PLAN.archive.md).
- Preserve the user-owned `.gitignore` edit, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` is absent. The local branch has no upstream; a read-only repository search found no pull request for this branch. Do not push or open a PR without authorization.

## Static-review disposition

1. **Focus transitions:** The bounded FIFO `OwnerFocusQueue` replaces the single pending slot; mixed-producer order, saturation, stale results, and deactivation behind an active pointer transition are tested. Unexpected task admission failure retains the head, blocks resend, and sets a bounded adapter error.
2. **Shaped-range fallback:** Empty metrics for nonempty rendered text now request original-source layout fallback. Truly empty transformed output remains valid; malformed mid-character and ligature ranges retain safe mapping/fallback coverage.
3. **Transform composition:** `TextTransformComponents` composes case, full-width and full-size-kana while projecting to the compatibility enum. Lowercase/full-size-kana uses the shared pipeline; do not add variants for combinations.
4. **Resource cap:** Deterministic identity fallback at the 16 MiB rendered-resource cap is accepted and exposed through the bounded saturating `transform_budget_fallback_count()` diagnostic. See [CSS text-transform evidence](../evidence/css-text-transform.md).
5. **Final sigma:** Context crosses adjacent inline DOM text resources with bounded work. The replaced-inline reset is documented as a narrow implementation choice, not a CSS Text requirement; tests cover both sides of `<img>` and `<input>`.
6. **Collapsed gaps:** Numeric equality merges signed zero but keeps a one-ULP difference distinct; deterministic rounding-boundary regressions cover both cases.
7. **Focus replay failure:** The focused `pointer_focus_waits_for_transition_result_before_replaying_input` run passed 1/1, and the final example suite passed 304/304. Both actual executions in this batch are logged in the archive; no recurrence occurred.
8. **Handover history:** The superseded plan is preserved byte-for-byte, and the archive ledger records this batch. This active plan's relative links were checked.
9. **Queue extraction:** Focus and deferred-input storage/tests live in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs) and [deferred_input.rs](../../crates/acro-platform-macos/src/deferred_input.rs). `InteractiveDemo` still owns worker/result sequencing and event-loop orchestration; no smaller coherent extraction was justified.
10. **Native acceptance/performance:** CUA listed an Acrolium Preview process as running, but did not establish its source revision; attachment by bundle ID timed out after 120 seconds. No branch-bound window, screenshot, accessibility tree, or interaction was obtained. Physical input, VoiceOver, clipboard, IME/composition, and Windows/Linux remain unverified. No performance benchmark was run and no performance claim is made. See [native-accessibility evidence](../evidence/native-accessibility.md).

## Verification and observations

- `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0. The no-hosted-CI guard, format check, workspace all-target check, workspace tests/doc-tests, example tests, and strict workspace Clippy all passed. `acro-layout` passed 339/339, `interactive_demo` 304/304, and `native_render` 2/2.
- Focus queue tests passed 6/6; the exact focus replay regression passed 1/1. The transformed-range test-first failure was corrected; focused transform, ligature, Turkic, full layout, and strict affected-package Clippy checks passed. Full details and exact commands are in the archive ledger.
- No performance benchmark or current-source GUI acceptance was obtained. Older successful CUA observations are tied to the source revisions recorded in `native-accessibility.md` and must not be attributed to this branch head.
- Before this batch, focus admission failure could discard a transition and empty shaped metrics were accepted as mapped. These paths now fail safely; the full workspace gate found no regressions. Broader CSS 3.0, ES2026 JavaScript, platform parity, and production-browser readiness remain unproven.

## Stop reason and next bounded target

The ten assigned static-review items now have verified dispositions, and the local gate is green. Current-source native GUI acceptance remains unavailable through the CUA bridge, but independent development can continue. The roadmap identifies general cross-text-node opportunities for inherited `word-break` as open. Start with [the implementation roadmap](../roadmap/00-roadmap.md), [keep-all evidence](../evidence/word-break-keep-all.md), and `crates/acro-layout/src/lib.rs`; establish a failing deterministic cross-node regression before implementing one bounded behavior. Run `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-layout word_break` for the baseline. Preserve the existing lookahead bounds, source ranges, grapheme/shaping-cluster atomicity, queue/resource limits, public API compatibility, and strict per-commit GPT-6 Luna High exact-SHA review. Run a relevant benchmark before making any performance claim. Keep the broader readiness goal active and do not claim completion without CSS, ES2026, cross-platform, native, and performance evidence.
