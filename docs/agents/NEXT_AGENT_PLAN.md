# Next Agent Plan

## Repository state

- Branch: codex/product-readiness-css-js-2026-10-23; stay on this branch.
- Current source head: 0d70ead7a82b06da39df4cb4a17440d6de970e45, reviewed by GPT-6 Luna High and accepted with no findings. Review was static and did not run tests. The preceding Final_Sigma regression is d6e5209766289adbdcef652161e91595d22a5ea1.
- Preserve the existing user change in .gitignore and untracked latest_code_20261030a.zip and reference/. .github/workflows/ is absent. Do not push or open a PR without authorization.
- The prior active handover is preserved in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md#superseded-active-handover-snapshot-2026-11-05-before-line-break-loose-support).

## Third-party review disposition

1. Focus changes now use bounded FIFO queues in production [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs). Mixed window, pointer, radio and keyboard producers, saturation, stale/reordered results and deactivation while pending have deterministic tests.
2. merge_case_expansion_clusters in [acro-layout](../../crates/acro-layout/src/lib.rs) uses original-text shaping when transformed shaped ranges are empty or unmappable. Empty, malformed, mid-scalar, out-of-range and ligature-shaped cases are covered.
3. The public TextTransform enum stays compatible. TextTransformComponents in [acro-style](../../crates/acro-style/src/lib.rs) composes case, width and kana without a variant for each combination; lowercase/full-size-kana is included.
4. The 16 MiB rendered-resource cap has deterministic identity fallback and a bounded transform_budget_fallback_count diagnostic in [acro-text](../../crates/acro-text/src/lib.rs).
5. Final_Sigma context crosses adjacent inline DOM text nodes within DocumentLimits. The documented block/flex, br and replaced-inline boundaries are a narrow subset. Split/joined and pre-line cases are covered.
6. Collapsed-gap adjacency in [acro-layout](../../crates/acro-layout/src/lib.rs) uses numeric f32 equality; signed zero merges and a one-ULP difference stays separate in deterministic tests.
7. The intermittent pointer-focus test failure was a worker-shutdown race. A FIFO dispatch-result barrier fixes it; rerun history is below and in the archive.
8. Superseded handovers are archived with provenance; the active plan is concise and its links were checked.
9. Focus/input queue ownership and tests were extracted from the 38k-line demo; see [interactive_demo.rs](../../crates/acro-platform-macos/examples/interactive_demo.rs).
10. Native acceptance is partial. The preview built from this source head is visually reachable through CUA, but its accessibility tree exposes only the host window/menu and the pointer action returns -10005 noWindowsAvailable. Simulated Shift+Tab focused the input, direct typeText did not enter text, paste inserted “UI probe”, and Tab+Return reset the fixture input. Physical input, VoiceOver, outbound copy and IME remain unverified; Windows/Linux runtime acceptance is unavailable. See [native acceptance evidence](../evidence/native-accessibility.md).

## Verification and observations

- On source head 0d70ead7, the full local gate passed: workspace check, unit/doc tests, examples, strict Clippy and the no-hosted-CI guard. It included 304/304 interactive_demo tests and 2/2 native_render tests; one live HTTPS test was ignored. The named pointer-focus test passed in that suite and in a separate current-source 1/1 run.
- The full pointer-focus rerun ledger records the pre-fix iteration-4 shutdown failure, 50/50 post-fix stress pass, later focused reruns, complete example-suite passes, current-source 1/1 pass, and attempts that selected zero tests or had no captured result. See [the rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-ledger).
- The optimized reused-scratch line-planner benchmark characterized auto/loose at 135.319/266.141 µs for 4 KiB and 2,685.521/4,571.688 µs for 64 KiB on a punctuation-rich fixture with no loose-only boundary. This measures classification overhead, not dense loose wrapping or page latency; no general performance claim follows.
- The source-tree render smoke matched its trace fixtures. Native render smoke passed ten pixel baselines and probes with tracked evidence unchanged. The ad-hoc preview bundle built and validated.
- Focused pointer click was attempted on the running preview and failed with noWindowsAvailable. CUA did show the rebuilt fixture. The AX snapshot lists only the host window and menu; UI evidence is simulated and does not establish physical-device or VoiceOver acceptance.
- Exact-SHA review accepted 0d70ead7 with no actionable findings; it was static. No full CSS 3.0, ES2026, cross-platform, native accessibility or production-browser readiness claim is supported.

## Before/after and remaining limits

The single transition slot and stale-resend path are replaced by bounded FIFO ownership and correlation tests. The intermittent focus failure now waits for the worker’s dispatch result before shutdown. Invalid transformed shaper ranges retain a safe original-text path. Transform composition preserves the public enum. Final_Sigma scans are bounded across adjacent inline text nodes, with documented reset boundaries. The cap fallback remains deterministic and now exposes a bounded diagnostic.

The CUA app was reachable visually after packaging, but pointer operations and document-level accessibility inspection were not available. Text typing through the automation API failed; paste and keyboard navigation/reset succeeded. Native render capture is separate from native input acceptance. No accessibility performance benchmark was run. The line-planner timings above are workload characterization only.

## Stop reason and next bounded target

All ten review items have been reconciled against the current source. Item 10 remains only partially verified because the local CUA pointer and document accessibility surfaces are unavailable. Continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal.

Next bounded source target: audit CSS Text Level 3 language-sensitive punctuation tailoring for line-break normal/strict, whose current implementation uses the Unicode 15.0 default baseline. Select one normative prohibition with an explicit language condition, add planner and layout regressions, then implement only that case while preserving auto/loose output, mandatory breaks, grapheme/shaping-cluster atomicity, source ranges and bounded scratch. Verify the rule in [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#line-break-property) before coding, run the relevant tests and full local gate, and benchmark the planner if its hot path changes. Stop at the tested subset; do not claim full CSS Text conformance. Retry native UI acceptance when CUA exposes pointer and document AX surfaces.

## Invariants

- Keep queues, Unicode context, resource growth and layout scratch bounded and deterministic. Preserve original source ranges/copy order, shaping clusters and the public TextTransform API.
- Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Keep .github/workflows/ absent. Do not push or open a PR without authorization.
- Preserve .gitignore, latest_code_20261030a.zip and reference/. Keep the broader readiness goal active and do not claim completion without standards, runtime, cross-platform and performance evidence.
