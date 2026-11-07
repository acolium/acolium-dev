# Superseded handover snapshot — 2026-11-06 before current-source acceptance

Archived from `NEXT_AGENT_PLAN.md` while its source reference was `7af042d7e52a0e4cbbe470b36e3a59ad4f45d525`. The statements below preserve the prior handover verbatim for provenance; its source tip, CUA status, and next target are superseded by the current [handover](NEXT_AGENT_PLAN.md). Detailed test chronology is retained in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

---

# Next Agent Plan

## Current branch and constraints

- Branch: `codex/product-readiness-css-js-2026-10-23`. The reviewed implementation tip is `9081544b956efe02c7f41a4121b84a6080ed9bfd`; commits after it only refresh the handover.
- Existing PR: GitHub pull-request search in `acolium/acolium-dev` for head `acolium:codex/product-readiness-css-js-2026-10-23` returned no results. Local commits have not been pushed, so this records branch PR association only and does not claim remote synchronization.
- Preserve the existing `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` is absent. Do not push or open a PR without explicit authorization.
- The superseded active handover was copied to [the dated archive](NEXT_AGENT_PLAN.archive-2026-11-05-before-final-inter-character-handover.md). Older focus-test history remains in [the archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-native-setvalue-regression).

## Completed target: third-party static review findings

All ten findings were checked against the committed tree before changes. Findings 1–9 were already implemented and covered by source tests: focus transitions use the bounded FIFO `OwnerFocusQueue`, including capacity, correlation, reordering and window deactivation cases; invalid transformed shaped ranges fall back to original text; `TextTransformComponents` composes case, width and kana transformations while retaining the public enum; transform-cap fallback is deterministic and has a bounded counter; final-sigma context crosses adjacent visible inline text with tested boundaries; collapsed-gap adjacency uses numeric equality with signed-zero and one-ULP tests; the pointer-focus shutdown race has a FIFO dispatch-result completion barrier; superseded handovers are archived; and queue logic lives in the production `owner_focus` module. See [owner focus](../../crates/acro-platform-macos/src/owner_focus.rs) and [layout tests](../../crates/acro-layout/src/lib.rs).

For finding 10, the running packaged macOS Preview accepted a pointer checkbox click, radio keyboard navigation, text entry and native accessibility `SetValue`; probes restored the original values and states. The exact actions and source binding are in [native accessibility evidence](../evidence/native-accessibility.md). The running bundle came from source `34799812`, before the later inter-character layout change. It therefore does not provide native visual acceptance for that change. CUA uses synthesized input; physical-device input, VoiceOver, outbound clipboard, IME/composition, and Windows/Linux remain unverified. No accessibility performance benchmark was run.

The exact-SHA review of `fa14e0217b2d2020cf5241c3e70d286ebf3d9381` found that inter-character opportunity counting scanned the complete line vector once per fragment. Commit `9081544b956efe02c7f41a4121b84a6080ed9bfd` bounds each count with binary-searched, sorted position slices, adds a multi-inline-fragment regression and paired benchmarks, and was reviewed at that exact SHA by GPT-6 Luna High with no actionable findings.

## Commits and reviews in this batch

- `410fbacb2581faa1aad0f3f53d291cbb4e91aeee` — record current native interaction acceptance; exact review found no actionable findings.
- `fa14e0217b2d2020cf5241c3e70d286ebf3d9381` — add bounded inter-character justification and the `distribute` alias; exact review found the fragment-counting issue corrected by the next commit.
- `9081544b956efe02c7f41a4121b84a6080ed9bfd` — bound inter-character fragment counting; exact review found no actionable findings. Reviewers did not run tests or benchmarks; local results below were run separately.
- `633d51759878465ed265e4a49116361443b0fdf6` — refresh the handover and archive its predecessor; exact review requested an explicit existing-PR status. The search result is recorded above in this correction.
- This correction is the current documentation tip. Its own exact-SHA review must complete before any subsequent commit.

## Verification performed

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-layout text_justify_inter_character -- --nocapture` — passed 2/2, including four inline fragments.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` on the `9081544` source tree — exited 0. Workspace checks, tests, doctests, examples, strict Clippy and the no-hosted-CI guard passed; `interactive_demo` passed 304/304 and `native_render` 2/2. One live HTTPS test is environment-gated/ignored.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. The guard reported no hosted CI configuration.
- The focused `pointer_focus_waits_for_transition_result_before_replaying_input` command passed 1/1 during this session. Historical stress evidence remains: the pre-fix 20-run series failed at 4/20; the fixed version passed 50/50. Earlier and subsequent invocations, including non-results, are recorded in the [rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-native-setvalue-regression).
- The full gate was invoked once earlier with no captured exit status after its session disappeared; it is not counted as a pass. A later gate on `fa14e` exited 0, and the captured gate on `9081544` exited 0.
- The optimized `text_justify` benchmark ran seven samples per case before and after the algorithm change. [Text-alignment evidence](../evidence/text-alignment.md) records all values. For repeated inline CJK spans, 682 fragments measured 1,041.958 µs before and 789.281 µs after; 5,461 fragments measured 22,964.125 µs before and 6,847.875 µs after. The paired shaped-left cases were 693.666/690.854 µs and 5,810.084/5,963.458 µs. These are synthetic workload characterizations, not general performance claims.

## Remaining verification and risks

No fresh native build or pixel capture was made for inter-character text. The simulated CUA acceptance only covers the packaged source noted above. Physical input, VoiceOver, clipboard, IME, Windows/Linux, and accessibility performance remain unavailable or unverified. The new justification subset requires one left-to-right shaped fragment with complete, contiguous grapheme-safe cluster coverage; it preserves ligatures and falls back when these conditions fail. The synthetic shaper is not a real-font or native-rendering benchmark. Acrolium remains a limited preview, not a generally production-ready browser or a fully conformant CSS 3.0 / ES2026 implementation.

## Why work stopped and next bounded target

The ten static-review items now have source-backed dispositions, the review-triggered performance issue is corrected and exact-reviewed, available CUA acceptance is recorded, and the corrected tree passed the local gate. This bounded target is complete; the broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness goal remains active.

Next, build and run the current macOS application source and perform a fresh native visual and interaction acceptance pass for inter-character justification. Exercise CJK text spanning inline elements, inspect rendered spacing and pointer caret/selection geometry, and capture the result. Keep the case within the supported one-line LTR shaped-cluster contract. Record the exact binary source, viewport/scale, actions, capture and limitations. If the application cannot be built or reached, record the precise failure and continue with another bounded readiness target. Any source correction is a separate local commit, must pass focused and applicable broader checks, and must receive exact-SHA GPT-6 Luna High review before the next commit. Re-run relevant benchmarks before making any performance claim.

## Invariants for the next target

- Preserve original source ranges, copy order, grapheme/shaping-cluster atomicity, hit/caret/selection consistency, bounded work and the public `TextTransform` API.
- Keep one coherent verified local commit at a time; exact-SHA GPT-6 Luna High review is required before the next commit.
- Keep `.github/workflows/` absent. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`. Do not push or create a PR without authorization.
- Do not claim full CSS 3.0, full ES2026, physical-device or VoiceOver acceptance, cross-platform support, general performance improvement, or product completion without corresponding evidence.
