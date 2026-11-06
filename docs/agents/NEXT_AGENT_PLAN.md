# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. The parent before this source and handover update is reviewed commit `ff47c6ee97ed0d99960ca9442eae19c795abb352`. This update is the containing commit; its own OID is provided by Git and cannot be embedded in its tree.
- No upstream is configured; no PR lookup was performed. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent.
- The superseded handover is preserved in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-turkic-lowercase.md); detailed run history is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile the ten third-party review items against the committed source, close the justified focus/input queue extraction, and continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work.

## Review-item disposition

- Findings 1–6 are supported by code and deterministic tests: `OwnerFocusQueue` retains bounded FIFO transitions across producers and deactivation; malformed transformed shaped ranges fall back to original-source shaping; `TextTransformComponents` composes operations without changing the public enum; the 16 MiB identity fallback is deterministic and counted; Final_Sigma context crosses supported adjacent inline text with documented boundaries; collapsed-gap adjacency uses numeric equality with signed-zero and one-ULP coverage.
- Finding 7: the pointer-focus test waits for its correlated dispatch result before worker shutdown. The separate implicit-Enter race waits for the exact result ID in `85bffbd76857a56e8c12c721cffa2194f6487960`.
- Finding 8: superseded handovers are archived; the active handover and local links were refreshed and checked.
- Finding 9: six deferred-input lanes now use production `DeferredInputEventQueue` for the shared bound and FIFO storage. Event routing and replay remain in `interactive_demo.rs` because they apply demo page/control effects; that residual boundary is deliberate and should not grow without a separately justified extraction.
- Finding 10 remains unverified. CUA inventory listed `dev.acrolium.preview` as running, but `getApp("dev.acrolium.preview")` timed out after 60 seconds. No window, AX tree, screenshot or native pointer/keyboard/accessibility interaction was returned. This queue-only change was not repackaged; native acceptance for this tree is still open. See the [source-bound attach record](../evidence/native-accessibility.md#current-source-preview-attach-attempt-bounded-turkic-lowercase-2026-11-06).
- The 16 MiB fallback policy remains deterministic identity output with a bounded diagnostic counter and no user-visible warning. The existing locale benchmark is synthetic workload characterization, not a performance claim.

## Changes and commits

- `1f053dc985636e457e49e3639caa1a5738faa5fe` was read and confirmed as an ancestor; it changes verification guidance only.
- `ff47c6ee97ed0d99960ca9442eae19c795abb352` — `docs: bind handover to reviewed evidence revision`; exact-SHA GPT-6 Luna High review accepted it.
- This source and handover update extracts bounded deferred-event storage to `crates/acro-platform-macos/src/deferred_input.rs`. Its own OID is the containing Git commit.

## Verification performed

- `DeferredInputEventQueue` tests passed 2/2 for saturation/FIFO order, front reinsertion, clear and reuse. The final full local gate also passed all 74 `acro-platform-macos` library tests.
- The direct `pointer_focus_waits_for_transition_result_before_replaying_input` run passed 1/1. Four completed `interactive_demo` suites passed 304/304 in this batch; the named test passed once in each. The full rerun ledger records every completed run, two gate attempts that failed later, and one invocation whose tool session result was lost.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed on the final code state: workspace all-target check, unit and doc tests, `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. No performance benchmark was run for the queue extraction, and no performance claim is made.
- Exact-SHA reviews are required before another commit. Do not stage `.gitignore`, `latest_code_20261030a.zip`, or `reference/`.

## Verification not performed

- No current-tree preview package, native window, AX tree, physical pointer/keyboard input, VoiceOver, clipboard, IME/composition or display-transition acceptance was verified. Windows/Linux runtime acceptance is also absent.
- No allocator/RSS or accessibility performance benchmark was run. Full CSS 3.0, ES2026, cross-platform and general-browser readiness remain unproven.

## Before/after observations

- Before: six demo-owned deferred event lanes each stored a `VecDeque<PlatformEvent>` and repeated the same capacity check. After: the macOS adapter's `DeferredInputEventQueue` owns that capacity/FIFO mechanic, and the demo uses it for Tab, radio, textarea, label, select-menu and implicit-submission input. Capacity and lazy `VecDeque` allocation remain unchanged.
- Demo-specific event classification, default application and replay remain local to `interactive_demo.rs`; the example remains large.
- Four complete example-suite runs and the final full gate passed the named focus test. No focus assertion failure occurred in this batch. The incomplete initial invocation is explicitly marked unknown in the archive ledger.

## Known limitations and risks

- `DeferredInputEventQueue` moves bounded storage mechanics and tests, not event policy or replay side effects. Do not move unbounded coordination into engine code.
- Lane saturation retains its prior log-and-drop behavior; owner-focus transition/deferred-input hard-cap exhaustion still stops the demo to avoid stale focus state.
- The public transform projection remains intentionally lossy for callers that need composed values; `StyleTree::text_transform_components` is the exact composed API.
- Native acceptance and broad standards conformance are still open. The worktree's `.gitignore` edit and untracked archive/reference paths are user-owned.

## Why work stopped

The justified queue extraction is implemented and the full local gate passed. The CUA bridge still does not expose the running preview, so native acceptance cannot be observed in this environment. Continue the broader readiness goal with a bounded source/test slice.

## Next bounded target

Resolve CSS `text-transform` behavior for supported input and textarea display text, beginning with placeholder hints and then live values. Reconcile CSS Text and `::placeholder` requirements against `full_width_text_transform_does_not_change_input_placeholder`; preserve underlying values, UTF-8 caret/selection offsets, copied source, source-less placeholder hit mapping and the 4,096-byte render bound. Add deterministic regressions before implementation. If a surface is excluded by the applicable spec, document the exact boundary with source-backed evidence.

## Invariants and first actions

- Preserve the legacy `TextTransform` enum, composed phase order, original source/copy semantics, Unicode context bounds and transform-resource caps.
- Keep focus transitions correlated/FIFO and all deferred-input queues bounded. Do not claim native, cross-platform, performance or full CSS/ES readiness without evidence.
- Read [CSS text-transform evidence](../evidence/css-text-transform.md), [placeholder evidence](../evidence/css-placeholder.md), and [text-input render bounds](../evidence/text-input-render-bounds.md); inspect the existing negative regression and control layout path before editing.
- Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Do not add hosted CI, push or create a PR without explicit authorization.

## PR / CI constraints

- Do not create a new PR or push without explicit human authorization.
- Do not add hosted CI; `.github/workflows/` must remain absent.
