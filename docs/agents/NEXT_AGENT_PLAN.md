# Next Agent Plan

## Current checkpoint

- Branch: codex/product-readiness-css-js-2026-10-23. Current HEAD: 3fa45d421c52f0dd41daafb37069d6f5de01830d; latest source commit: 9717a2479ac82b1f32e68940475340533c2c5034, parent 5017efc8b36160d55125f8b27a69271e562f0713. The latest source commit is vendor: preserve sync iterator close timing.
- GPT-6 Luna High exact-SHA review ACCEPTED source commit 9717a2479ac82b1f32e68940475340533c2c5034 against parent 5017efc8b36160d55125f8b27a69271e562f0713. The reviewer confirmed the generated builtin header matches the JavaScript source and ran git diff --check; they did not run tests. Documentation commit 77871c4903738378fcbc4c5553ae77426d09cb26 was rejected only for a leading plus preventing the handover title from rendering; follow-up 3fa45d421c52f0dd41daafb37069d6f5de01830d removed it and was accepted.
- Commit 5017efc8 had been rejected by exact review for awaiting a synchronous iterator close result after a yielded promise rejected. Commit 9717a247 separates synchronous and asynchronous close paths; the current regression proves a pending sync return promise does not delay the original rejection.
- Preserve the user-owned .gitignore modification and untracked latest_code_20261030a.zip and reference/. .github/workflows/ remains absent. No push or pull request was made; the current branch has no upstream configured. The worktree also contains an uncommitted layout regression that currently reproduces the keep-all boundary defect; do not commit it without its implementation.
- Superseded handover state and commit/test provenance are retained in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md). This file is the active checkpoint.

## Third-party static review status

Findings 1–9 were verified against the current committed tree and addressed:

1. Focus changes use bounded FIFO owner-focus queues extracted from interactive_demo.rs. Tests cover mixed producers, saturation, stale-result ordering, and window deactivation with a transition pending.
2. Shaped-range mapping failures fall back to original text. Tests cover empty, malformed, mid-codepoint, out-of-range, and ligature-expanded ranges.
3. TextTransform retains its public variants and uses composable case/width/kana components, including lowercase/full-size-kana.
4. Transform resource-limit fallback is deterministic and increments the bounded transform_budget_fallback_count diagnostic, including at the 16 MiB rendered-resource cap.
5. Final_Sigma context crosses adjacent CSS-visible inline text resources with bounded scans and resets at supported block, flex-item, break, and atomic boundaries.
6. Collapsed-gap adjacency uses numeric coordinate equality; signed-zero and one-ULP boundary cases are tested.
7. The pointer-focus replay test's shutdown race was fixed with a FIFO dispatch-result barrier. Exact rerun history is retained below and in the archive.
8. Superseded handovers are archived, their historical self-reference was corrected, and current links were checked.
9. Focus/input queue logic is in the production owner-focus module with deterministic tests; interactive_demo.rs no longer owns that queue.
10. Native acceptance remains unavailable. Current cua.getState showed Acrolium and AcroliumPreview stopped and no Acrolium window. cua.getApp("Acrolium") timed out with error -10005. A prior local demo launch remained alive but logged LaunchServices/HIServices-XPC invalid-connection errors, and earlier bundle bindings timed out. No live native pointer/keyboard/text/IME event delivery, accessibility-tree capture, VoiceOver, or clipboard acceptance was obtained. Windows and Linux runtime acceptance are open.

## Verification and rerun record

For the Array.fromAsync correction, the first attempted next-rejection assertion observed true|open,next,return while expecting true|open,next; that fixture was superseded by the committed async-next regression. The first post-source-patch Array.fromAsync filter used stale rquickjs-sys artifacts and all three selected tests failed; cargo clean -p rquickjs-sys was then run. After rebuilding, next-rejection and normal-completion tests passed, while the mapper-close assertion failed because its fixture did not publish the call log before close settled. The fixture was corrected and the generated header rebuilt; the three-test Array.fromAsync filter then passed 3/3. Formatting check next reported only a rustfmt line-wrap difference; cargo fmt --all corrected it. The acro-script crate passed 262/262.

The baseline layout check CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-layout word_break passed 2/2. The new word_break_keep_all_does_not_reenable_cjk_breaks_at_inline_boundaries regression was run twice before implementation; both runs failed with joined text on one line and split inline text on three. The first formatting check reported one rustfmt wrap, cargo fmt --all corrected it, and the second run reproduced the same mismatch. The first full local gate then failed in demo::tests::deferred_input_retries_in_order_and_preserves_final_text_selection because a legitimate Contended submission was asserted as Queued. The test was corrected to await capacity wakeup and flush the retained task; its focused run passed 1/1, and the next full gate passed. That completed gate preceded the sync-close correction. After commit 9717a247, the new pending-return regression passed 1/1, the Array.fromAsync filter passed 4/4, and cargo test -p acro-script passed 263/263 plus zero doctests. The current CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh run exited 0: formatting, all-target workspace check, workspace tests and doctests, example tests, strict Clippy, and the no-CI guard passed. It included 302 interactive_demo tests, 2 native_render tests, and 63 macOS platform tests; one live HTTPS test was ignored.

Focus-test history must retain failures as well as later passes: before the FIFO completion barrier, one focused pass was followed by a 20-run stress failure at iteration 4 during shutdown. After the barrier, 50/50 repetitions passed. One --exact invocation selected zero tests and is not a pass; one deactivation-filter run had no captured result and is not counted; the later exact deactivation test passed 1/1. The pointer-focus replay test also passed in the current 302-test example suite. Detailed prior observations remain in the archive.

Before the keep-all layout change, cargo bench --locked -p acro-text --bench line_planner reported reused-scratch keep-all/mixed-CJK medians of 156.078 µs at 4 KiB (93 lines, 66,320 retained bytes) and 2,708.875 µs at 64 KiB (1,489 lines, 1,061,140 retained bytes). cargo bench --locked -p acro-layout --bench inline_formatting reported 689.532 µs per layout for a 35,854-byte mixed-inline fixture. These are single-run baselines, not performance claims. No benchmark was run for the iterator correction.

## Next bounded target

Continue the broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness work; the project is not complete.

Target: support CSS Text Level 3 word-break:keep-all suppression across adjacent inline DOM text resources when both sides use the same computed value. The before-state regression shows the same CJK sequence stays on one line as a single text node but breaks into three lines when split around an inline span. CSS Text 3 says inline box boundaries do not create soft-wrap opportunities and keep-all suppresses opportunities between typographic letter units; values at boundaries with differing computed styles remain out of scope. See [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#word-break-property).

Before implementation, preserve the failing regression and inspect inline flow, line-planner emission, and existing keep-all tests. Keep grapheme and shaping clusters atomic; preserve mandatory breaks, whitespace, overflow-wrap emergency behavior, per-run styles, source ranges/copy order, and bounded scratch. Re-run the line-planner and inline-formatting before/after benchmarks if the fix changes hot-path work; report characterization only and make no performance claim without comparable evidence. Run focused tests, affected package suites, and the full local gate before the source commit. Review every commit at its exact SHA with GPT-6 Luna High before creating the next one.

## Constraints

Keep focus, transform, document traversal, name computation, and queue storage bounded. Keep external-page scripts disabled and .github/workflows/ absent. Preserve .gitignore, latest_code_20261030a.zip, and reference/. Do not push or open a PR without authorization. Do not claim complete CSS 3.0, ES2026, native accessibility, comparative performance, or production-browser readiness.
