# Next Agent Plan

## Current checkpoint — 2026-11-04

- Branch: `codex/product-readiness-css-js-2026-10-23`. Latest reviewed code commit: `56f48571feedd49a0de7c18214f00bb2cf414920`, parent `4b124491e39aeeeb22eb74e35acc881ea605c2d8`. This branch also includes `b1898e635f06f443d0647d2ac3911af52f897c16` for critical input at focus saturation. The requested commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read; findings below were checked against its descendant tree.
- GPT-6 Luna High exact-SHA reviews ACCEPTED `b1898e63` against `2ab2d692`, `4b124491` against `b1898e63`, and `56f48571` against `4b124491`. The latter two reviewers reported no actionable findings.
- Preserve the uncommitted `.gitignore` edit and untracked `latest_code_20261030a.zip` and `reference/`; do not stage or modify them. `.github/workflows/` is absent. The branch has no upstream or remote-tracking ref; GitHub search found no PR for this head. Do not push or open a PR without authorization.

## Third-party static review disposition

1. **Focus transitions:** bounded FIFO state is in `crates/acro-platform-macos/src/owner_focus.rs`; mixed producers, saturation, stale/reordered results, and deactivation while pending are tested. Deferred input reserves capacity for release/deactivation events and stops the demo at its hard bound rather than running with stale focus.
2. **Shaped ranges:** unsafe/empty transformed ranges request original-text shaping. Tests cover malformed, mid-codepoint, out-of-range, empty, and ligature-shaped ranges.
3. **Transform composition:** public `TextTransform` variants remain unchanged; `TextTransformComponents` composes case, full-width, and full-size-kana, including lowercase/full-size-kana.
4. **16 MiB transform cap:** identity fallback is deterministic and counted by the bounded `transform_budget_fallback_count()` diagnostic.
5. **Final sigma:** bounded layout scanning crosses adjacent ordinary inline DOM text nodes and ignores hidden/out-of-flow content. Context reset at supported flow, break, and replaced-inline boundaries is explicitly a subset; regressions cover split text, marks, hidden/out-of-flow content, and both sides of `<img>`/`<input>`.
6. **Collapsed-gap merging:** `same_inline_position` uses numeric equality; signed zero merges and a one-ULP difference does not, with deterministic tests.
7. **Worker-wake flakes:** the historical pointer-focus shutdown race was fixed with a FIFO completion barrier. A separate listbox timeout exposed that test wait helpers did not retry retained input after capacity/update wakes; they now mirror the production owner retry path. The failed invocation did not capture a `Contended` result, so that specific trigger remains an evidence-based explanation rather than a directly observed event.
8. **Handover history:** the previous active plan is archived below in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-active-handover-snapshot-2026-11-04); the active document is concise and its links are checked.
9. **Queue extraction:** focus/input queue storage and core operations/tests are in the production `owner_focus` module. The demo retains platform event orchestration.
10. **Native acceptance/performance:** Acrolium and AcroliumPreview were stopped. CUA `getApp("Acrolium")` timed out with `-10005`. Physical pointer/keyboard/text/IME, accessibility-tree, VoiceOver, clipboard, Windows, and Linux runtime acceptance remain unavailable. A final-sigma workload benchmark was run; it supports no performance-improvement claim.

## Verification and rerun record

- Final gate after the worker-wake helper correction: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0. Workspace all-target check, unit tests/doctests, strict Clippy, formatting, and no-CI guard passed; `interactive_demo` passed 303/303 and `native_render` passed 2/2. One live HTTPS test remains environment-gated/ignored.
- The preceding gate failed once: `interactive_demo` passed 302/303; `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` timed out waiting for a worker wake. Before the helper change, its correctly qualified focused rerun passed 1/1. After the change, the qualified test passed 1/1, `deferred_input_retries_in_order_and_preserves_final_text_selection` passed 1/1, and the complete gate passed. The exact-SHA reviewer also ran the qualified listbox test: 1/1 passed.
- Unqualified `--exact` attempts selected zero tests (one local listbox attempt, an independent reviewer listbox attempt, and a prior sigma reviewer attempt); none count as passes. Qualified listbox reruns passed 1/1 before and after the helper fix and 1/1 in exact review. The sigma reviewer’s corrected replaced-inline test passed 1/1; the local `lowercase_final_sigma_context` filter passed 3/3.
- `pointer_focus_waits_for_transition_result_before_replaying_input`: pre-barrier stress failed at iteration 4/20; after the barrier it passed 50/50. Subsequent focused reruns passed 1/1 twice, it passed in both full-gate example runs this turn (one gate later failed only on the listbox test), and the final 303-test example suite passed. One earlier deactivation-filter invocation had no captured result and is not counted; details remain in the archive.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` remains absent.
- The `56f48571` reviewer also attempted the listbox test on Rust 1.87; existing `acro-interaction` let-chain syntax failed to compile on that toolchain, so no Rust 1.87 test ran.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo bench --locked -p acro-layout --bench final_sigma_context` measured a 292.371 µs/layout median for 2,649 source bytes, 394 nodes, 386 fragments, and 2,458 bytes of context capacity. This is workload characterization only; there is no matched baseline, allocation, or RSS comparison, so make no performance claim.
- No physical/native acceptance was obtained. The local native-render tests and prior pixel captures do not prove native input or accessibility behavior. Test262 remains a selected QuickJS-NG comparison, not proof of full ES2026 conformance in Acrolium.

## Stop reason and next bounded target

The static-review fixes and their local gate are complete. Native acceptance cannot proceed while the app is stopped and unattachable; no platform-wide or performance claims are supported. The broader CSS 3.0, ES2026 JavaScript, and user-interactivity goal remains active.

Next, audit CSS Text Level 3 `text-transform:capitalize`, which the evidence currently marks unsupported. Define the bounded Unicode word-boundary/language contract first, add deterministic parser/layout/source-copy regressions, preserve the legacy enum and composable components, then implement one coherent slice. Start with `docs/evidence/css-text-transform.md`, `crates/acro-style/src/lib.rs`, `crates/acro-text/src/lib.rs`, and `crates/acro-layout/src/lib.rs`. Run focused package tests and the applicable full local gate; benchmark only if a hot path changes. Obtain an exact-SHA GPT-6 Luna High review before any subsequent commit. Retry native acceptance when the app can be reached.

## Invariants and constraints

- Preserve original source ranges/copy, grapheme and shaping-cluster atomicity, bounded queues/resources/traversals, and the public `TextTransform` API.
- Keep external-page scripts disabled and `.github/workflows/` absent. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`.
- Do not push or create a pull request without explicit authorization. Do not claim full CSS 3.0, ES2026, native accessibility, comparative performance, or production-browser readiness.
