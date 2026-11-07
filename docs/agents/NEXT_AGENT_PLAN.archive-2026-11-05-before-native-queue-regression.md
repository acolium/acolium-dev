# Superseded active handover — 2026-11-05 before native queue regression

Archived from `NEXT_AGENT_PLAN.md` at source commit `347998124dabea7a57f22c2e3dddf2aa91899104`, before the regression commit `da9948b986c71f9478c8b4899cdf68780556349b`. It preserves the prior target and evidence. The native action-to-queue gap was completed by `da9948b`; updated evidence is in the [current handover](NEXT_AGENT_PLAN.md) and [native accessibility record](../evidence/native-accessibility.md). Earlier handovers and detailed verification history remain in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

# Next Agent Plan

## Current state

- Branch: `codex/product-readiness-css-js-2026-10-23`. Current source: `347998124dabea7a57f22c2e3dddf2aa91899104` (`accessibility: support bounded text value replacement`). GPT-6 Luna High reviewed that exact SHA and found no actionable findings; the reviewer did not run tests.
- The requested `1f053dc985636e457e49e3639caa1a5738faa5fe` was read. The broad CSS 3.0, ES2026 JavaScript, and user-interactivity readiness goal remains active; this branch is not release-ready.
- Preserve the user's `.gitignore` modification, untracked `latest_code_20261030a.zip`, and `reference/`. Keep `.github/workflows/` absent. Do not push or open a PR.
- The superseded active handover is archived [here](NEXT_AGENT_PLAN.archive-2026-11-05-before-accessibility-setvalue.md); earlier handovers and test history remain in the [archive](NEXT_AGENT_PLAN.archive.md).

## Static-review findings reconciled against the current tree

1. Focus transitions use bounded FIFO `OwnerFocusQueue`, including window, pointer, radio, and keyboard producers. Deterministic tests cover saturation, reordering/stale results, replay order, and deactivation while a transition is pending.
2. `merge_case_expansion_clusters` rejects empty or unmappable shaped ranges and falls back to original-source shaping. Malformed and ligature-shaped ranges have regression coverage.
3. The public `TextTransform` enum remains compatible; `TextTransformComponents` composes case, capitalization, full-width, and full-size-kana operations. Lowercase/full-size-kana coverage uses this representation rather than adding combination variants.
4. The 16 MiB rendered-resource cap degrades deterministically to identity and increments bounded `transform_budget_fallback_count`; the diagnostic and policy are recorded in [text-transform evidence](../evidence/css-text-transform.md).
5. Final-sigma context crosses adjacent CSS-visible inline DOM text resources within document/string limits. Documented block/flex, `<br>`, and replaced-inline boundaries reset context and have regressions.
6. Collapsed-gap adjacency uses numeric `f32` equality. Deterministic rounding coverage includes signed zero and a one-ULP separation.
7. The intermittent pointer-focus failure was a worker-shutdown race fixed by a FIFO dispatch-result barrier. Historical failure and stress results, plus every actual rerun from this batch, are recorded in the [focus-test ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-explicit-soft-hyphen-batch).
8. Superseded handovers are archived with provenance; the active plan is concise and its relative links were checked.
9. Bounded focus ownership and task/text-commit queues live in production modules with deterministic tests, not in the large demo. The example retains only window/worker submission and UI-specific validation; no larger extraction is justified by the current behavior.
10. The app was reachable in CUA. The source-bound preview accepted a coordinate checkbox click, keyboard radio movement, and AX `SetValue` for a text input and textarea. This is simulated UI evidence, not physical-device or VoiceOver acceptance. Other-platform runtime behavior and accessibility-path performance remain unverified.

## Current source behavior and evidence

Commit `34799812` exposes current bounded textbox/textarea values in the accessibility snapshot and routes native `SetValue` requests through the current rendered writable-control check and bounded browser task queue. Snapshot storage is capped at 256 KiB total and 8 KiB per value; an individual replacement is capped at 8,000 UTF-8 bytes. Ordered chunks are assembled before the value is applied. Changed replacements dispatch cancelable `beforeinput` and `input` with `insertReplacementText`; unchanged, read-only, disabled, and stale targets do not produce an edit.

Focused queue, event-dispatch, read-only, and ordered-chunk tests passed. The affected-package all-target run passed: `acro-browser` 198, `acro-interaction` 96, and macOS 70 library tests, plus 304 `interactive_demo` and 2 `native_render` example tests; one live HTTPS test was ignored. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` also exited 0, including workspace checks/tests/doctests/examples, strict Clippy, and the no-hosted-CI guard. Formatting and `git diff --check` passed.

`scripts/package-preview-macos.sh` built and validated a preview from tracked source matching this commit. CUA observed checkbox pointer activation, `Tab`/`Right` radio movement, and successful AX `SetValue` for both single-line input and multiline textarea; the displayed values updated. The reviewer noted that Rust tests cover native payload filtering, queueing, and runner application separately; no single test follows a native action through the demo handler into the worker queue. The live CUA check covers that integrated route, but a deterministic end-to-end regression remains a useful next target.

Three actual post-fix executions of `pointer_focus_waits_for_transition_result_before_replaying_input` occurred in this batch: it passed once inside the `acro-interaction` + `acro-platform-macos` all-target run, once inside the expanded `acro-browser` + `acro-interaction` + `acro-platform-macos` all-target run, and once inside `scripts/check-local.sh`. All three passed; they are appended to the historical ledger. Do not count unrelated test runs as pointer-test executions.

No accessibility snapshot/value-replacement performance benchmark was run. The input-workload target executed in the all-target run is unrelated and supports no accessibility performance claim. No performance claim is made.

## Stop point and next bounded target

The ten static-review items have been checked against current source and evidence. Native CUA interaction is partially verified; physical pointer/keyboard, VoiceOver, outbound clipboard, IME, and Windows/Linux acceptance remain unverified or unavailable. Continue independently with the bounded native `SetValue` integration regression identified above: trace one supported textbox action from payload validation through demo-handler submission and ordered worker application, and add a deterministic test at the smallest production seam. Preserve atomic bounded writes, current-target/editability checks, unchanged-value behavior, and cancelable event ordering. Extract only the minimal shared seam needed for the test; do not grow `interactive_demo.rs` or perform a broad refactor. If no minimal seam can prove the path, keep the source-bound CUA evidence and document the exact missing deterministic layer.

For each source change, inspect the current before-state, add focused regressions, run relevant checks and the required broader local gate, inspect the complete diff, commit one coherent concern, then obtain GPT-6 Luna High review of that exact SHA before another commit. Benchmark only if a performance-sensitive path changes, and make no performance claim without relevant measurements. Before stopping, update and commit this handover. Preserve the public APIs, bounded storage and deterministic behavior; keep hosted CI absent and do not publish without authorization.
