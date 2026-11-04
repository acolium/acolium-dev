# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; do not switch branches.
- Current source head: `d8c723ef17195259e8b622b4ce542c039f034034` (`layout: honor controls and rtl grapheme boundaries`), parent `210c18868c079303697ebce52770bd90ccbd31bd`.
- Recent reviewed commits: `4692152e` (`text-indent` percentages, accepted); `9acc88d2` (handover, accepted); `210c1886` (break-all grapheme guard; review identified control and RTL gaps); `d8c723ef` (correction, accepted). The final reviewer ran `git diff --check`, not tests.
- No existing PR association was found: `git branch -vv` shows no upstream for this branch, read-only GitHub search returned no matching PR, and this Codex chat has no attached PR. Preserve the user-modified `.gitignore`, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` remains absent. Do not push or create a PR without explicit authorization.

## Completed target and finding disposition

This session reconciled the ten third-party static-review items against the committed source, corrected the in-progress work, and added a separate layout regression discovered during investigation. Findings 1–9 are implemented or documented with bounded regressions; finding 10 remains unverified because the native app surface is unavailable.

1. Focus changes use bounded FIFO `OwnerFocusQueue` storage with mixed-producer, stale-result, saturation, deferred-input, and deactivation-while-pending coverage in [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaped ranges fall back to original-source shaping; malformed, empty, mid-scalar, out-of-range, and ligature cases are covered in [`acro-layout`](../../crates/acro-layout/src/lib.rs).
3. The public six-variant `TextTransform` API remains intact; `TextTransformComponents` composes case, width, and kana operations without combination-specific variants.
4. The 16 MiB transform budget uses deterministic identity fallback and a bounded observable diagnostic count.
5. Final_Sigma context crosses adjacent inline text resources within the documented `DocumentLimits` node/string bounds. Block/flex, `<br>`, and replaced-inline boundaries remain a narrow documented subset in [`css-text-transform.md`](../evidence/css-text-transform.md).
6. Collapsed-gap merging uses numeric `f32` equality; signed zero and one-ULP separation are tested.
7. The intermittent focus-test failure was a worker-shutdown race; a test-only completion barrier addresses the cause. See the rerun record below.
8. Superseded handovers retain provenance in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-native-acceptance-checkpoint-2026-11-04).
9. Focus/input queue ownership and tests are extracted to the production `owner_focus.rs`; the example keeps event orchestration.
10. Native acceptance could not run. CUA returned no apps and: “The Mac is locked and automatic unlock could not unlock it.” Native AX tree inspection, VoiceOver, pointer/keyboard actions, text entry, IME, clipboard, physical-input acceptance, and Windows/Linux runtime checks remain open. Native-tree gaps are listed in [`native-accessibility.md`](../evidence/native-accessibility.md).

The layout follow-up preserves a grapheme split across adjacent text resources for compatible `word-break:break-all` runs. It does not merge shaping runs or add cross-resource break opportunities. Context is capped at 512 bytes on either side; when Unicode segmentation requests older context, layout conservatively suppresses that initial soft wrap. See [`word-break-break-all.md`](../evidence/word-break-break-all.md).

## Verification performed

- On the exact `d8c723ef` tree, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace checks, unit/doc tests, examples, strict Clippy, and the no-hosted-CI guard. One live HTTPS test was environment-gated and ignored.
- Focused `word_break_break_all_` tests passed 4/4; the control-boundary helper test passed 1/1. These commands used offline mode and Rust 1.95.0.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched all committed traces.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture` passed 1/1 during this session. The test also passed in three `interactive_demo` full-suite executions: the first suite passed before Clippy rejected a needless benchmark `concat!`; the rerun passed the full gate on `210c1886`; the final gate passed on `d8c723ef`. The older baseline, 20-run pre-fix failure, 50/50 post-fix stress, and earlier focused passes remain in the archive/current history.
- The relevant optimized benchmark ran on macOS arm64 with Rust 1.95.0. For 3,764 source bytes and 256 text fragments, `cross-node-break-all-graphemes` measured 192.491 µs/layout on the pre-guard source and 207.560 µs/layout after the guard (one seven-sample median run each). This synthetic workload shows about 7.8% added cost; it supports no general page-performance claim.
- Exact-SHA review accepted `d8c723ef` with no actionable findings; review was static and did not rerun tests.

## Before/after, risks, and unverified work

- A combining grapheme split over inline DOM text resources could be moved to another line by the midline overflow retry. The new regression now keeps a base plus two combining marks together across three resources in LTR and RTL cases. U+200B remains a grapheme-break control before a following mark.
- `word-break:break-all` opportunities still originate inside each text resource. The layout guard applies only to normal whitespace/wrapping, zero spacing, no transforms, matching font size/weight/italic, and an unchanged inline-flow position. When bounded context is insufficient, the conservative no-wrap fallback may let the boundary unit overflow its line.
- `render-smoke.sh` passed. `native-render-smoke.sh` and native GUI acceptance were not run because the locked Mac exposes no usable app surface. CSS 3.0, ES2026, platform parity, and production-browser readiness remain unproven.
- `.gitignore`, `latest_code_20261030a.zip`, and `reference/` remain untouched by these commits. No PR was opened and nothing was pushed.

## Stop reason and next bounded target

The requested static-review items are dispositioned and the source fixes are committed. Native acceptance cannot proceed until an unlocked, source-bound application surface is available; this does not complete the broader readiness goal.

Next source target: investigate CSS Text Level 3 `line-break` using the existing Unicode opportunity and cluster-safe planner. First verify the standard's value set and punctuation rules, plus the current parser/style/layout architecture; do not assume this property's current values are implemented. Preserve the existing default `auto` output. Define a bounded first slice only after the spec-to-engine mapping is explicit, with deterministic strict/loose punctuation tests before behavior changes. Preserve mandatory breaks, grapheme/shaping-cluster atomicity, source ranges, and bounded scratch. Benchmark the relevant path if the planner gains hot-path work, then run focused tests, the local gate, and render smoke. Stop at the supported subset; do not claim full CSS Text conformance. Retry native acceptance when CUA can access an unlocked preview. See [CSS Text Level 3 line-break](https://www.w3.org/TR/css-text-3/#line-break-property).

## Invariants

- Keep queues, Unicode context, parser traversal, and layout scratch bounded and deterministic; preserve source text, ranges, selection/copy order, shaping clusters, and the public `TextTransform` enum.
- Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Keep `.github/workflows/` absent; do not push or open a PR without authorization.
- Keep the broader CSS 3.0 / ES2026 JavaScript / user-interactivity goal active. Do not claim release readiness without native, cross-platform, standards, and performance evidence.
