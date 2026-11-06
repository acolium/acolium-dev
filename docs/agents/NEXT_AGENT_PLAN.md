# Next Agent Plan

## Repository state

- Continue on `codex/product-readiness-css-js-2026-10-23`. The textarea transform commit under correction is `c518027adea965d4c23247362e95f27db9c97a5c`; GPT-6 Luna High rejected it for split expansion cells during textarea row planning. The reviewed finding and correction evidence are in [the archive ledger](NEXT_AGENT_PLAN.archive.md#review-correction-2026-11-06-textarea-expansion-rows).
- Preserve the user's `.gitignore` change, `latest_code_20261030a.zip`, and `reference/`. Keep `.github/workflows/` absent. Do not push or open a PR without authorization.
- The superseded handover is preserved byte-for-byte in [the pre-row-fix snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-expansion-row-fix.md). The earlier pre-textarea handover is [archived here](NEXT_AGENT_PLAN.archive-2026-11-06-before-textarea-text-transform.md).

## Current correction

Textarea visual-row planning now merges shaped rendered clusters that map to one source grapheme through the transform crosswalk. A narrow 8px `ß → SS` textarea regression proved the review finding before the fix: `ßx` split into `(0,1)`, `(1,1)`, `(2,1)`. The final end-to-end case uses `a\nßx` to exercise a nonzero rendered-line offset; it asserts rows `(0,1)`, `(2,2)`, `(4,1)`, places the source caret on the third row after `ß`, and keeps pointer hits on source offsets 2 or 4.

Verification after the correction: `cargo +1.95.0 fmt --all`; `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-layout -p acro-interaction -p acro-engine` passed, including layout 338/338 and the engine regression; strict Clippy for all targets in `acro-layout` and `acro-engine` passed. After strengthening the test with a preceding hard line, the exact engine regression passed again and strict Clippy passed again. The initially mistargeted exact-name test command ran zero tests; the corrected command reproduced the split, then passed after the fix. The full local gate has not been rerun after this correction; run it at the end of the current substantive finding batch. Pointer-focus was not rerun in this correction; all prior actual runs are logged in [the focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-live-textarea-transform).

## Remaining findings and next work

1. **Focus transitions:** bounded FIFO storage, producer order, saturation and deactivation while a transition is pending are covered in `owner_focus.rs`. The demo retry path still discards a queue head on unexpected queue/worker submission outcomes. Preserve the head and fail-stop/report; add deterministic coverage for the terminal submission outcome.
2. **Shaped range fallback:** malformed/mid-character/ligature cases are covered, but an empty metric list still reports successful mapping. Make that unmappable and prove safe original-source fallback without failing the whole layout.
3. **Transform composition:** the public enum remains compatible; `TextTransformComponents` composes case/width/kana without combination variants. Preserve this representation.
4. **Resource cap:** identity fallback at the rendered-resource budget is deterministic and exposes the bounded saturating `transform_budget_fallback_count()` diagnostic; see [CSS text-transform evidence](../evidence/css-text-transform.md).
5. **Final sigma:** adjacent DOM text nodes are scanned with bounded work, but replaced inline elements currently reset context. Resolve the CSS Text adjacency rule, preserve actual segment-break and block/flex boundaries, and add coverage.
6. **Collapsed-gap edge:** exact-bit comparison has been replaced by numeric equality; signed-zero and one-ULP regressions exist. No further change is justified.
7. **Intermittent focus test:** the prior diagnosis and teardown barrier address a test race. Current full-suite and direct runs passed; the history, failed executions and stress evidence are in the archive ledger. Record every future actual execution and investigate any recurrence.
8. **Handover archive:** superseded active plans are preserved byte-for-byte and relative links were checked. Keep this file concise and archive older detail.
9. **Production extraction:** bounded focus/input queue containers and tests already live in `owner_focus.rs` and `deferred_input.rs`. Remaining `InteractiveDemo` orchestration owns worker, generation, result-slot and event-replay state; retain this boundary unless a smaller production abstraction is justified.
10. **Native acceptance/performance:** [the latest CUA attempt](../evidence/native-accessibility.md#latest-source-cua-attach-attempt-live-input-transform-work-2026-11-06) listed the preview as running but timed out after 90 seconds on bundle-ID attachment; no current-tree screenshot, AX tree or native interaction was obtained. Physical input, VoiceOver, clipboard, IME/composition, Windows/Linux and performance acceptance remain unverified. No performance claim is supported.

After this correction receives exact-SHA GPT-6 Luna High review, address finding 1, then 2, then 5 in separate verified commits, reviewing each exact SHA before the next. Run the broader local gate after these substantive changes; do not reuse earlier results for affected code. Keep CSS 3.0 / ES2026 JavaScript / user-interactivity readiness active and do not claim completion without evidence. Preserve bounded resources and source/edit semantics; keep hosted CI absent and do not push or open a PR.
