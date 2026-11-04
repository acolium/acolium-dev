# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head: `255c64e0b7b53b0cb2659cd96f652a62f0cdf9d6` (`layout: support text-indent hanging`), parent `7fb08f2706293060d654cf503c3d3d65fc46d369`. GPT-6 Luna High reviewed this exact SHA against that parent and accepted it with no actionable findings.
- No upstream is configured for this branch; existing PR association was not checked. Do not push or create a PR without explicit authorization.
- Preserve the user-modified `.gitignore`, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` is absent.
- `1f053dc985636e457e49e3639caa1a5738faa5fe` is an ancestor of the current source head and was read during this task.

## Target pursued

Disposition the ten third-party static-review findings against the current committed tree, finish the in-progress CSS Text Level 3 `text-indent: hanging` increment, and verify the result. Findings 1–9 are implemented with source and regression coverage; finding 10's live native acceptance is unavailable in this environment and remains open as runtime evidence.

## Review-finding disposition

| # | Current disposition and evidence |
|---|---|
| 1 | `acro-platform-macos::owner_focus::OwnerFocusQueue` is a bounded FIFO. Mixed-producer/stale-result, saturation, deferred input ordering, and window deactivation behind a pending pointer transition are covered in [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs); the old single-slot name remains only in the archive. |
| 2 | Invalid, empty, mid-scalar, and unmappable transformed ranges request original-source shaping in `layout_text`; malformed-range, empty/unmappable, and ligature-expansion tests cover the fallback in [`acro-layout/src/lib.rs`](../../crates/acro-layout/src/lib.rs). |
| 3 | The public six-variant `TextTransform` enum stays intact. `TextTransformComponents` represents case, capitalize, full-width, and full-size-kana independently; parser/cascade tests cover combinations without adding another enum variant per combination. |
| 4 | Identity fallback at the 16 MiB rendered-resource cap is deterministic and increments the saturating `TextResources::transform_budget_fallback_count()` diagnostic; a budget-exhaustion regression verifies it in [`acro-text/src/lib.rs`](../../crates/acro-text/src/lib.rs). |
| 5 | Final-sigma context scans across adjacent inline text resources with bounded node-indexed state. Tests cover split nodes, case-ignorable text, hidden/out-of-flow content, block/`br` boundaries, and supported atomic replaced-inline boundaries; the limits are documented in [text-transform evidence](../evidence/css-text-transform.md). |
| 6 | Collapsed-gap adjacency uses numeric coordinate comparisons rather than exact `f32::to_bits()` equality. `collapsed_gap_merge_preserves_a_one_ulp_inline_edge` covers the rounding boundary. Other `to_bits()` uses are unrelated to collapsed-gap adjacency. |
| 7 | The intermittent pointer-focus test race was traced to shutdown after a dispatch callback signaled but before its worker checkpoint completed. A test-only FIFO completion barrier now waits for the published result. Run history is below; no failure recurred after the fix. |
| 8 | Superseded handover sections and provenance are in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-native-acceptance-checkpoint-2026-11-04). This current file is the authoritative concise checkpoint. |
| 9 | Owner-focus transitions and deferred focus/input queues live in the testable production module [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs); the example uses that module instead of owning the queue implementation. |
| 10 | Source maps a bounded semantic snapshot to a flat AccessKit `RootWebArea`, clips physical-pixel bounds, and validates Focus/Click actions against the refreshed mapping. It still lacks hierarchy/listbox option children, text-control values/selection/SetValue, and complete ARIA/name behavior. CUA reports `apps: []` and “The Mac is locked and automatic unlock could not unlock it.” No source-bound native AX tree, VoiceOver, pointer/keyboard action, text entry, IME, clipboard, or physical-input acceptance could be performed; see [native accessibility evidence](../evidence/native-accessibility.md). The local `flex_layout` benchmark ran, but it does not exercise `text-indent`; no performance claim is made. |

## Completed commits

- `3dd4598e8a226830abd42a5242c802c1569ad899` — bounded macOS AccessKit bridge; follow-up finding fixed by ID pruning below.
- `12cab6ff7cae1a1ef997fde1b2e1079f3856eda8` — prune stale native accessibility IDs while preserving monotonic non-reused IDs; a 65,536-entry regression covers slot release and next-ID assignment; exact-SHA GPT-6 Luna High review accepted.
- `acf38f7fef45b7186ceb606af65255e9bfbdea70` — support inherited `text-indent: each-line`; exact-SHA review accepted.
- `7fb08f2706293060d654cf503c3d3d65fc46d369` — restore full width after a first-line indent soft-wrap; exact-SHA review accepted.
- `255c64e0b7b53b0cb2659cd96f652a62f0cdf9d6` — support `text-indent: hanging` and its composition with `each-line`; exact-SHA review accepted.

## Verification actually performed

- Accessibility bridge history: its first full gate passed tests but failed strict Clippy on a test-only `unnecessary_get_then_check`; after correction, the second exited 0 with 304 `interactive_demo` tests, 2 `native_render` tests, workspace checks/tests/doctests, strict Clippy and the no-CI guard. The subsequent focused `native_accessibility` suite passed 5 tests; the clipped-bounds test passed after replacing a fixture button without a hit target with a rendered link. Platform Clippy and `interactive_demo --no-run` passed.
- Focused style/layout text-indent tests passed. The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` gate ran twice: the first run passed tests but failed later in strict Clippy on an obsolete `layout_text` argument used only through recursion; after removing that argument, the second run exited 0.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and final `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed. All 23 changed trace fixtures differ from the parent only by `text_indent_hanging: false`.
- The `flex_layout` benchmark reported `ComputedStyle` 340 bytes, `BoxFragment`/`TextFragment` 120 bytes, and `ImageFragment` 80 bytes. The 8/32/128-item block medians were 2.504/6.286/19.729 µs. Those cases do not exercise text indentation, so they support no latency claim. The hanging flag fits existing style-record padding; `ComputedStyle` remains 340 bytes.
- Pointer-focus test rerun record: before the fix, the stress loop failed at iteration 4/20; after the completion-barrier fix, it passed 50/50. The named `pointer_focus_waits_for_transition_result_before_replaying_input` then passed three focused runs, both accessibility-bridge full-gate runs (the first gate failed later at Clippy), and the `acf38f7f` full gate once. During this hanging increment it passed once in the first full gate (which failed later at Clippy) and once in the successful second full gate. No other named-test reruns occurred this turn.

## Before/after observations and known limits

- The hanging parser accepts one supported length-percentage value plus `hanging` and/or `each-line` in any order, including a bounded `calc()` value; duplicate modifiers and multiple lengths reject the declaration. Layout leaves the first line flush for hanging, indents soft wraps, and leaves forced-break lines flush when both modifiers are present. Coverage includes `<br>`, later wraps, inline resource boundaries, cascade inheritance, and trace schema.
- The current CSS Text subset still omits percentage terms inside `calc()`, text in flex containers, other writing modes, and broader CSS Text Level 3 behavior. `ComputedStyle` gained a public `text_indent_hanging` field; downstream exhaustive struct literals must supply it.
- No native capture or native interaction evidence exists for the hanging increment. The renderer trace is deterministic source/layout evidence only.
- Full CSS 3.0, ES2026, native interaction, and production-browser readiness remain unproven. Keep external-page scripts disabled and do not claim the browser is ready.

## Why work stopped and next bounded target

The static-review findings are dispositioned, and the hanging-indent source increment passed its local gate and exact-SHA review. Next bounded target: accept bounded percentage terms in `text-indent: calc()` while preserving the existing 1–20 term limit and whitespace rules. Resolve `em`/`rem` against the declaration element before inheritance, but retain the percentage contribution until each supported block container or table cell supplies its own content-box inline size. Reject nested calculations, multiplication/division, overflow and non-finite results. First inspect `TextIndentLength`/`RelativeLengthCalculation` and `parse_relative_length_calculation` in [`css.rs`](../../crates/acro-style/src/css.rs), `resolve_text_indent` and inherited-value handling in [`acro-style/src/lib.rs`](../../crates/acro-style/src/lib.rs), and block/cell width resolution in [`acro-layout/src/lib.rs`](../../crates/acro-layout/src/lib.rs). Add parser, cascade/inheritance, and block/table layout regressions before implementation; run focused style/layout tests, the full local gate and render smoke. Do not make a performance claim without a workload that exercises this path.

Native acceptance remains an independent open target because CUA reports the Mac locked. When an unlocked, source-bound preview is available, build the current source and exercise supported pointer link/control paths, keyboard Tab/Enter/Space/arrow paths, AccessKit tree/focus/click actions, and VoiceOver; separately record text-entry, listbox, physical input, IME, clipboard, and cross-platform gaps.

## Invariants and constraints

- Keep focus-transition and deferred-input queues bounded, FIFO, generation-aware, and observable under saturation.
- Keep transformed text bounded, deterministic on fallback, source-mappable, and behavior-preserving for script-visible and copied source text.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`; keep `.github/workflows/` absent.
- Review every exact commit SHA with GPT-6 Luna High before making the next commit. Do not push or create a PR without explicit authorization.
