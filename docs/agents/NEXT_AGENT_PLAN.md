# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. The parent before this source and handover update is `0374787fecd706bbd759b2f696cde8c5ec1bd77f`; GPT-6 Luna High accepted that exact SHA without actionable findings. This update is the containing commit; its own OID is provided by Git and cannot be embedded in its tree.
- No upstream is configured; no PR lookup was performed. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent.
- The superseded handover is preserved in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-turkic-lowercase.md); detailed run history is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile the ten third-party review items against the committed source, close the justified focus/input queue extraction, and continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work. This source slice applies inherited or `::placeholder`-overridden CSS `text-transform` to displayed input/textarea hints within the existing render bound.

## Review-item disposition

- Findings 1–6 are supported by code and deterministic tests: `OwnerFocusQueue` retains bounded FIFO transitions across producers and deactivation; malformed transformed shaped ranges fall back to original-source shaping; `TextTransformComponents` composes operations without changing the public enum; the 16 MiB identity fallback is deterministic and counted; Final_Sigma context crosses supported adjacent inline text with documented boundaries; collapsed-gap adjacency uses numeric equality with signed-zero and one-ULP coverage.
- Finding 7: the pointer-focus test waits for its correlated dispatch result before worker shutdown. The separate implicit-Enter race waits for the exact result ID in `85bffbd76857a56e8c12c721cffa2194f6487960`.
- Finding 8: superseded handovers are archived; the active handover and local links were refreshed and checked.
- Finding 9: six deferred-input lanes now use production `DeferredInputEventQueue` for the shared bound and FIFO storage. Event routing and replay remain in `interactive_demo.rs` because they apply demo page/control effects; that residual boundary is deliberate and should not grow without a separately justified extraction.
- Finding 10 remains unverified. CUA inventory listed `dev.acrolium.preview` as running, but `getApp("dev.acrolium.preview")` timed out after 60 seconds. No window, AX tree, screenshot or native pointer/keyboard/accessibility interaction was returned. No current-tree preview package was built for the placeholder slice. See the [source-bound attach record](../evidence/native-accessibility.md#current-source-preview-attach-attempt-bounded-turkic-lowercase-2026-11-06).
- The 16 MiB fallback policy remains deterministic identity output with a bounded diagnostic counter and no user-visible warning. The existing locale benchmark is synthetic workload characterization, not a performance claim.

## Changes and commits

- `1f053dc985636e457e49e3639caa1a5738faa5fe` was read and confirmed as an ancestor; it changes verification guidance only.
- `ff47c6ee97ed0d99960ca9442eae19c795abb352` — `docs: bind handover to reviewed evidence revision`; exact-SHA GPT-6 Luna High review accepted it.
- `0374787fecd706bbd759b2f696cde8c5ec1bd77f` — `platform: extract bounded deferred input queues`; exact-SHA GPT-6 Luna High review accepted it without actionable findings.
- This source and handover update adds placeholder transform cascade storage and bounded display transformation. Its own OID is the containing Git commit.

## Verification performed

- `DeferredInputEventQueue` tests passed 2/2 for saturation/FIFO order, front reinsertion, clear and reuse. The final full local gate also passed all 74 `acro-platform-macos` library tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed on this source state: workspace all-target check, unit/doc tests (one live HTTPS test ignored), `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed afterward.
- Focused placeholder tests passed for pseudo inheritance/override cascade, input full-width rendering, input/textarea pseudo transforms, 4,096-byte expansion fallback, textarea caret/geometry and interaction pointer mapping to offset zero. The red regression failed against the prior behavior as expected. An early pseudo-cascade check exposed the old property filter; a kana expectation was corrected to the checked-in Appendix G mapping; a geometry test exposed and then verified the empty textarea caret fix. The `--exact` invocation selected zero tests and is not counted as a pass.
- The focus-test rerun ledger records two passes in this batch: once within the full example suite and once in a direct 1/1 invocation. No performance benchmark is run or claimed for the queue or placeholder changes.
- Exact-SHA reviews are required before another commit. Do not stage `.gitignore`, `latest_code_20261030a.zip`, or `reference/`.

## Verification not performed

- No current-tree preview package, native window, AX tree, physical pointer/keyboard input, VoiceOver, clipboard, IME/composition or display-transition acceptance was verified. Windows/Linux runtime acceptance is also absent.
- No allocator/RSS or accessibility performance benchmark was run. Full CSS 3.0, ES2026, cross-platform and general-browser readiness remain unproven.

## Before/after observations

- Before: six demo-owned deferred event lanes each stored a `VecDeque<PlatformEvent>` and repeated the same capacity check. After: the macOS adapter's `DeferredInputEventQueue` owns that capacity/FIFO mechanic, and the demo uses it for Tab, radio, textarea, label, select-menu and implicit-submission input. Capacity and lazy `VecDeque` allocation remain unchanged.
- Demo-specific event classification, default application and replay remain local to `interactive_demo.rs`; the example remains large.
- Before: placeholder pseudo cascade dropped `text-transform`, and textarea hint line ranges could act like value offsets. After: layout uses the inherited/pseudo-computed transform on display-only hints, retains the original hint source and empty value offset, and falls back to the original 4 KiB prefix with a diagnostic if expansion would exceed the control render bound. The focused textarea pointer test maps to offset zero.
- The full gate and one direct focused run passed the named focus test. No focus assertion failure occurred in this batch. The exact rerun count and command are in the [archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-06-placeholder-transform-batch).

## Known limitations and risks

- `DeferredInputEventQueue` moves bounded storage mechanics and tests, not event policy or replay side effects. Do not move unbounded coordination into engine code.
- Non-empty live input and textarea values still render without `text-transform`; supporting them needs source-to-rendered caret, selection, multiline row and hit-offset translation. Placeholder locale-sensitive Turkish/Azerbaijani casing and transformed-placeholder native pixel capture also remain unverified.
- Lane saturation retains its prior log-and-drop behavior; owner-focus transition/deferred-input hard-cap exhaustion still stops the demo to avoid stale focus state.
- The public transform projection remains intentionally lossy for callers that need composed values; `StyleTree::text_transform_components` is the exact composed API.
- Native acceptance and broad standards conformance are still open. The worktree's `.gitignore` edit and untracked archive/reference paths are user-owned.

## Why work stopped

The placeholder transform slice is implemented, its expanded local gate passed, and the CUA attach attempt still does not expose a native preview. Continue the broader readiness goal with bounded source/test slices; live control values remain the next target.

## Next bounded target

Extend CSS `text-transform` to non-empty input and textarea values. Map the bounded rendered prefix back to source UTF-8 caret/selection offsets, including transformed expansions and contractions, and preserve textarea row, scroll and pointer-hit semantics plus original `.value` and copy data. Add deterministic regressions before changing behavior; keep the 4,096-byte render bound and transform-resource budgets. Then gather native pointer, keyboard and accessibility acceptance if the preview can be attached; otherwise append the exact tool failure and unresolved acceptance items to the source-bound record.

## Invariants and first actions

- Preserve the legacy `TextTransform` enum, composed phase order, original source/copy semantics, Unicode context bounds and transform-resource caps.
- Keep focus transitions correlated/FIFO and all deferred-input queues bounded. Do not claim native, cross-platform, performance or full CSS/ES readiness without evidence.
- Read [CSS text-transform evidence](../evidence/css-text-transform.md), [placeholder evidence](../evidence/css-placeholder.md), and [text-input render bounds](../evidence/text-input-render-bounds.md); use the accepted placeholder source/resource mapping as the before-state for live-value offset work.
- Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Do not add hosted CI, push or create a PR without explicit authorization.

## PR / CI constraints

- Do not create a new PR or push without explicit human authorization.
- Do not add hosted CI; `.github/workflows/` must remain absent.
