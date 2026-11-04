# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head: `4692152e0204bedf461b3a5b0c019685bc5c637e` (`style: support text-indent percentage calculations`), parent `6e149210b418e2ffe1a993bcb058535fed352b3a`. Exact-SHA GPT-6 Luna High review ACCEPTED this commit against that parent with no actionable findings; the reviewer ran `git diff --check` and did not run tests.
- No upstream is configured; existing PR association was not checked. Do not push or create a PR without explicit authorization.
- Preserve the user-modified `.gitignore`, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` is absent.
- `1f053dc985636e457e49e3639caa1a5738faa5fe` is an ancestor of the current source head and was read during this task.

## Target pursued

Reconcile all ten third-party static-review findings against the committed source and in-progress `text-indent: calc()` work. Findings 1–9 are covered by committed implementation/tests or a documented, bounded standards boundary. Finding 10's native pointer, keyboard, and accessibility acceptance remains unavailable because the Mac is locked and no app surface is exposed. Keep the broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness goal active; this repository is not ready for release.

## Review-finding disposition

| # | Disposition against the committed tree |
|---|---|
| 1 | `OwnerFocusQueue` is a bounded FIFO in [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs), with mixed-producer/stale-result, saturation, deferred-input, and window-deactivation-while-pending tests. The old single-slot name remains only in archived history. |
| 2 | Invalid transformed shaped ranges fall back to original-source shaping in `layout_text`; malformed, empty, mid-scalar, out-of-range, and ligature-expansion cases are covered in [`acro-layout`](../../crates/acro-layout/src/lib.rs). |
| 3 | The public six-variant `TextTransform` enum remains intact. `TextTransformComponents` composes case, full-width, and full-size-kana operations, including lowercase/full-size-kana, without a variant per combination. |
| 4 | Identity fallback at the 16 MiB rendered-byte cap is deterministic and increments the bounded `TextResources::transform_budget_fallback_count()` diagnostic; budget exhaustion is tested. |
| 5 | Final_Sigma scans adjacent ordinary inline text resources and skips supported hidden/out-of-flow subtrees. Its source is bounded by `DocumentLimits` (maximum 65,536 nodes and 8 MiB aggregate string payload; callers may lower either limit). Block/flex-item, `<br>`, and replaced-inline boundaries are the documented narrow subset; split/joined text, marks, hidden/out-of-flow content, and boundaries have regressions in [`css-text-transform.md`](../evidence/css-text-transform.md). |
| 6 | Collapsed-gap adjacency uses numeric `f32` coordinate equality rather than `to_bits()`. Signed-zero merging and one-ULP separation are tested. |
| 7 | The intermittent focus test was a shutdown race: its callback signaled before the worker published completion. A test-only FIFO completion barrier fixes the cause. Before the fix, one focused pass was followed by a 20-run stress failure at iteration 4; after the fix, the stress loop passed 50/50. Later named-test reruns passed three focused runs, in the two accessibility-bridge full-gate runs, in the `acf38f7f` full gate, and in both full gates during the `text-indent` hanging increment. This turn added one separately filtered 1/1 pass and the test passed in the successful full gate. The archive retains a zero-test `--exact` attempt and a deactivation-filter run without captured output; neither is counted as a pass. |
| 8 | Superseded handovers are archived with provenance in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-native-acceptance-checkpoint-2026-11-04); the current plan is the concise checkpoint. |
| 9 | Focus/input queue storage and core operations/tests are in the production [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs); `interactive_demo.rs` retains platform event orchestration. |
| 10 | CUA was retried during this task and returned `apps: []` with “The Mac is locked and automatic unlock could not unlock it.” No source-bound native AX tree, VoiceOver, pointer/keyboard action, text entry, IME, clipboard, or physical-input acceptance was possible. Remaining native-tree gaps include hierarchy/listbox option children, text-control values/selection/SetValue, and complete ARIA/name behavior; Windows/Linux runtime acceptance is also open. See [native accessibility evidence](../evidence/native-accessibility.md). |

## Completed source commits

- `3dd4598e8a226830abd42a5242c802c1569ad899` — add a bounded macOS AccessKit bridge; stale-ID pruning followed in the next commit.
- `12cab6ff7cae1a1ef997fde1b2e1079f3856eda8` — prune stale native accessibility IDs while preserving monotonic non-reused IDs; exact-SHA review accepted.
- `acf38f7fef45b7186ceb606af65255e9bfbdea70` — support inherited `text-indent: each-line`; exact-SHA review accepted.
- `7fb08f2706293060d654cf503c3d3d65fc46d369` — restore full width after first-line-indent soft wraps; exact-SHA review accepted.
- `255c64e0b7b53b0cb2659cd96f652a62f0cdf9d6` — support `text-indent: hanging` and its composition with `each-line`; exact-SHA review accepted.
- `4692152e0204bedf461b3a5b0c019685bc5c637e` — support percentage terms in `text-indent: calc()`; exact-SHA review accepted.

## Verification actually performed

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 on the exact source tree. Workspace check/tests/doctests, strict all-target Clippy, examples, and no-CI guard passed; counts included 309 `acro-layout`, 401 `acro-style`, 81 `acro-text`, 304 `interactive_demo`, 2 `native_render`, and 69 macOS platform tests. One environment-gated live HTTPS test was ignored.
- Focused `text_indent` tests passed 5/5 in style and 6/6 in layout. The separately filtered `pointer_focus_waits_for_transition_result_before_replaying_input` run passed 1/1 using `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture`.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` remains absent.
- All 23 changed render traces were compared to the parent. Removing only `text_indent_percentage_component: 0.0` makes them byte-for-byte equal to the prior traces.
- A fresh `flex_layout` benchmark reported `ComputedStyle=344` bytes, `BoxFragment=120`, `TextFragment=120`, and `ImageFragment=80`; block medians for 8/32/128 items were 2.604/6.484/21.083 microseconds. These cases do not exercise `text-indent`; no latency or performance claim is supported. No matched benchmark for this path was run.
- The exact-SHA reviewer accepted `4692152e0204bedf461b3a5b0c019685bc5c637e`; review was static and did not rerun tests.

## Before/after observations and remaining limits

- Mixed `text-indent: calc()` now keeps resolved absolute/`em`/`rem` contributions separate from the percentage contribution until the consuming block or table cell supplies its content width. The existing 1–20 term limit, whitespace rules, inheritance, and fallback behavior remain covered. `ComputedStyle` gained a public percentage component; downstream exhaustive struct literals must provide it.
- The full CSS Text transform evidence now records the Final_Sigma source bounds. Replaced inline elements, `<br>`, and block/flex-item flow are explicit boundaries with regressions, rather than claims of complete CSS Text adjacency conformance.
- No native capture or interaction evidence was obtained for the latest `text-indent` increment. The local benchmark does not measure its path.
- Full CSS 3.0, ES2026, native interaction/accessibility, cross-platform behavior, and production-browser readiness remain unproven.

## Why this checkpoint stops and next bounded target

The static-review findings are dispositioned against the committed tree; native acceptance cannot proceed while the Mac is locked and CUA exposes no app. Continue independent code work toward the broader readiness goal.

Next bounded target: extend `word-break: break-all` opportunities across adjacent inline text resources only while participating runs share the computed `word-break`, `white-space`, and `overflow-wrap` values. CSS Text Level 3 defines `break-all` opportunities between typographic letter units, while leaving property selection at boundaries with differing styles undefined; keep those boundaries out of scope and cite [the Level 3 definition](https://www.w3.org/TR/css-text-3/#word-break-property). First inspect the planner in `crates/acro-text/src/lib.rs`, per-resource inline planning and keep-all lookahead in `crates/acro-layout/src/lib.rs`, plus [`word-break-break-all.md`](../evidence/word-break-break-all.md) and [`word-break-keep-all.md`](../evidence/word-break-keep-all.md). Add a split-versus-joined deterministic regression before changing behavior; preserve grapheme/shaping-cluster atomicity, mandatory breaks, whitespace, emergency-wrap behavior, source ranges, and bounded scratch. Measure the same focused inline-formatting workload before and after if the change adds hot-path scanning. Run focused package tests, the applicable local gate, and render smoke. Stop this target when eligible equal-style runs match joined-text break geometry and all checks pass; do not infer full CSS Text support from it.

Retry native acceptance when an unlocked, source-bound preview is available. Specifically inspect the native accessibility tree and exercise supported pointer links/controls, keyboard Tab/Enter/Space/arrows, AccessKit Focus/Click, and VoiceOver; separately record remaining text-entry, listbox, physical-input, IME, clipboard, Windows, and Linux gaps.

## Invariants and constraints

- Keep focus/input queues, transform storage, context traversal, and lookahead scratch bounded and deterministic.
- Preserve source text, source ranges/copy order, grapheme and shaping-cluster atomicity, and the public `TextTransform` enum API.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`; keep `.github/workflows/` absent.
- Review each exact commit SHA with GPT-6 Luna High before creating the next commit. Do not push or create a PR without explicit authorization.
- Do not claim full CSS 3.0, ES2026, native accessibility, comparative performance, or production-browser readiness.
