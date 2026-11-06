# Next Agent Plan

## Repository state

- Continue on `codex/product-readiness-css-js-2026-10-23`; the accepted base is `90a94db0021eff0afc2ce69d0eae15d9898eff39`. The carried live-textarea transform slice is being completed on that branch.
- Preserve the user's `.gitignore` change, `latest_code_20261030a.zip`, and `reference/`. Keep `.github/workflows/` absent. Do not push or open a PR without authorization.
- The superseded handover from the accepted base is preserved in [the pre-textarea snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-textarea-text-transform.md); older run history and focus-test reruns are in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Completed slice in this worktree

Apply the bounded CSS `text-transform` subset to live textarea display values. Transform only the bounded rendered source prefix; preserve the complete DOM value and source UTF-8 edit offsets. Map source caret and selection endpoints through transform crosswalks before visual-row planning, and map pointer/vertical-navigation stops back to source grapheme boundaries. Keep `TextTransform` public variants unchanged and apply inherited Turkic casing for textarea values.

Before/after: live textarea values were rendered without this transform; they now use the shared bounded transform pipeline while value and edit state remain source text. This does not establish full CSS Text 3.0, browser, or runtime readiness.

Verification actually performed:

- `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0. Workspace checks, unit/doc tests, examples, strict Clippy and no-CI guard passed; `interactive_demo` passed 304/304 and `native_render` 2/2.
- Focused layout/interaction tests for visible-prefix caret, transformed rows/caret/selection/scroll, Turkish textarea casing, and source-mapped pointer/vertical targets passed. A first focused Turkish assertion did not compile because it compared a string with `Option<&str>`; the assertion was corrected and the test passed. The batch-end suite passed the corrected code.
- The no-runner gate attempt passed the workspace check but was interrupted after more than two minutes without test output; it did not provide test results. A later runner-enabled gate completed successfully.
- The pointer-focus rerun outcomes and non-executing filter attempts are recorded in the [focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-live-textarea-transform).
- The existing CUA attempt is recorded in [native accessibility evidence](../evidence/native-accessibility.md#latest-source-cua-attach-attempt-live-input-transform-work-2026-11-06): inventory listed the preview as running, but bundle-ID attachment timed out after 90 seconds and display-name lookup failed. No current-tree screenshot, accessibility tree or native interaction was obtained.
- No benchmark was run for this slice; do not make a performance claim.

## Remaining third-party findings

1. **Focus transitions:** a bounded FIFO queue, mixed-producer ordering, saturation and pending-transition/deactivation coverage already exist in `owner_focus.rs`. `interactive_demo.rs` still discards the queue head on unexpected pending-queue or worker submission outcomes. Next, preserve the head and fail-stop/report that condition; test the behavior without losing window, pointer, radio or keyboard transitions.
2. **Shaped range fallback:** malformed, empty-range, mid-character and ligature-shaped cases have source-fallback coverage. `merge_case_expansion_clusters` still returns success for an empty metric list, so transformed content can disappear. Treat this as unmappable and prove deterministic original-source fallback.
3. **Transform composition:** the public enum remains compatible and the case/width/kana sidecar already represents combinations without a variant per combination. Preserve it; do not add enum variants for combinations.
4. **Resource cap:** over-budget transforms deterministically use identity output and expose a saturating `transform_budget_fallback_count()`. The policy is documented in [CSS text-transform evidence](../evidence/css-text-transform.md).
5. **Final sigma:** context crosses adjacent text resources with bounded work, but the current scanner resets it at atomic/replaced inline elements. Align inline adjacency with CSS Text while retaining real segment-break and block/flex boundaries; add regressions.
6. **Collapsed-gap edge:** numeric `f32` equality replaced bitwise equality; signed zero and one-ULP boundary tests are present. No further change is justified.
7. **Intermittent focus test:** the prior diagnosis and barrier address a test teardown race; historical failures/stress results are in the archive ledger. The current full suite and direct focused rerun passed. Continue to record every actual execution and investigate any recurrence.
8. **Handover archive:** the prior active plan is preserved as a byte-exact snapshot and links were checked. Keep this active plan concise and move superseded detail to the archive ledger.
9. **Production extraction:** bounded focus/input queue storage and tests live in production modules `owner_focus.rs` and `deferred_input.rs`. The remaining `InteractiveDemo` orchestration depends on demo-owned worker, generation, result-slot and replay state; keep this boundary unless a smaller production abstraction can be tested without moving that state.
10. **Native acceptance/performance:** current-source CUA attachment is unavailable as recorded above. Physical input, VoiceOver, clipboard, IME/composition and Windows/Linux remain unverified. No relevant performance benchmark is evidenced.

## Next bounded work

After committing and obtaining exact-SHA GPT-6 Luna High review for the textarea slice, fix finding 1's unexpected submission loss, then finding 2's empty-metrics fallback, then finding 5's replaced-inline context boundary. Keep each concern in its own verified commit and obtain its exact-SHA review before the next commit. Preserve CSS 3.0 / ES2026 JavaScript / user-interactivity readiness as the broader target; do not claim completion without supported evidence.

Keep resource and queue bounds, source/edit semantics, deterministic fallback, and the no-hosted-CI/no-push/no-PR constraints. Record checks actually run, every pointer-focus execution, before/after behavior, outstanding native/performance evidence and the next bounded target before stopping.
