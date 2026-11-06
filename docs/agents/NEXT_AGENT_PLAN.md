# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. The parent is `bb842a979b66ae98dab54b67c9024ceec8204aa8`; its exact-SHA GPT-6 Luna High review found missing host-language casing for placeholders and stale architecture scope text. This follow-up addresses both, adds locale-change invalidation, and is the containing commit; its own OID is provided by Git and cannot be embedded in its tree.
- No upstream is configured; no PR lookup was performed. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent.
- The superseded handover is preserved in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-turkic-lowercase.md); detailed run history is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile the ten third-party review items against the committed source, close the justified focus/input queue extraction, and continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work. This slice applies host-language-sensitive CSS `text-transform` to displayed input/textarea hints within the existing render bound and updates stale scope documentation.

## Review-item disposition

- Findings 1–6 are supported by code and deterministic tests: `OwnerFocusQueue` retains bounded FIFO transitions across producers and deactivation; malformed transformed shaped ranges fall back to original-source shaping; `TextTransformComponents` composes operations without changing the public enum; the 16 MiB identity fallback is deterministic and counted; Final_Sigma context crosses supported adjacent inline text with documented boundaries; collapsed-gap adjacency uses numeric equality with signed-zero and one-ULP coverage.
- Finding 7: the pointer-focus test waits for its correlated dispatch result before worker shutdown. The separate implicit-Enter race waits for the exact result ID in `85bffbd76857a56e8c12c721cffa2194f6487960`.
- Finding 8: superseded handovers are archived; the active handover and local links were refreshed and checked.
- Finding 9: six deferred-input lanes now use production `DeferredInputEventQueue` for the shared bound and FIFO storage. Event routing and replay remain in `interactive_demo.rs` because they apply demo page/control effects; that residual boundary is deliberate and should not grow without a separately justified extraction.
- Finding 10 remains unverified. At parent `bb842a979b66ae98dab54b67c9024ceec8204aa8`, CUA inventory listed `dev.acrolium.preview` as running, but `getApp("dev.acrolium.preview")` timed out after 60 seconds. No current follow-up preview package was built; no window, AX tree, screenshot or native pointer/keyboard/accessibility interaction was returned. See the [source-bound attach record](../evidence/native-accessibility.md#preview-attach-retry-2026-11-06).
- The 16 MiB fallback policy remains deterministic identity output with a bounded diagnostic counter and no user-visible warning. The existing locale benchmark is synthetic workload characterization, not a performance claim.

## Changes and commits

- `1f053dc985636e457e49e3639caa1a5738faa5fe` was read and confirmed as an ancestor; it changes verification guidance only.
- `ff47c6ee97ed0d99960ca9442eae19c795abb352` — `docs: bind handover to reviewed evidence revision`; exact-SHA GPT-6 Luna High review accepted it.
- `0374787fecd706bbd759b2f696cde8c5ec1bd77f` — `platform: extract bounded deferred input queues`; exact-SHA GPT-6 Luna High review accepted it without actionable findings.
- `bb842a979b66ae98dab54b67c9024ceec8204aa8` — `text: transform displayed control placeholders`; exact-SHA review found the two issues above.
- This follow-up adds Turkic host-language context for placeholder transforms, correct style invalidation when that context changes, deterministic Turkish/Azerbaijani regressions, and refreshed placeholder architecture/evidence docs. Its own OID is the containing Git commit.

## Verification performed

- `DeferredInputEventQueue` tests passed 2/2 for saturation/FIFO order, front reinsertion, clear and reuse. The final full local gate also passed all 74 `acro-platform-macos` library tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed on this source state: workspace all-target check, unit/doc tests (one live HTTPS test ignored), `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy. The direct `cargo clippy --workspace --all-targets -- -D warnings` confirmation exited 0. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- The new locale test first failed with `I` instead of `İ`; the style-equality test first showed a false equality after changing `lang=tr` to `lang=en`. After the fixes, the Turkish/Azerbaijani placeholder regression passed, all eight focused layout placeholder tests passed, and the focused style invalidation regression passed. No performance benchmark was run or claimed.
- The focus-test rerun ledger records one execution in this follow-up: it passed within the full `interactive_demo` 304/304 suite. See the [rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-turkic-placeholder-follow-up).
- Exact-SHA reviews are required before another commit. Do not stage `.gitignore`, `latest_code_20261030a.zip`, or `reference/`.

## Verification not performed

- No current follow-up preview package, native window, AX tree, physical pointer/keyboard input, VoiceOver, clipboard, IME/composition or display-transition acceptance was verified. Windows/Linux runtime acceptance is also absent.
- No allocator/RSS or accessibility performance benchmark was run. Full CSS 3.0, ES2026, cross-platform and general-browser readiness remain unproven.

## Before/after observations

- Before: six demo-owned deferred event lanes each stored a `VecDeque<PlatformEvent>` and repeated the same capacity check. After: the macOS adapter's `DeferredInputEventQueue` owns that capacity/FIFO mechanic, and the demo uses it for Tab, radio, textarea, label, select-menu and implicit-submission input. Capacity and lazy `VecDeque` allocation remain unchanged.
- Demo-specific event classification, default application and replay remain local to `interactive_demo.rs`; the example remains large.
- Before: placeholder transforms ignored host Turkish/Azerbaijani context and architecture text described only color/decorations. After: uppercase, capitalization and lowercase dotted-I use the host's supported locale context; changing that context invalidates the computed style, and both architecture descriptions match the implemented placeholder subset. Original placeholder source and empty-value hit/copy semantics remain covered by the prior tests.
- The full gate ran the named pointer-focus test once and it passed. The exact command and count are in the [archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-turkic-placeholder-follow-up).

## Known limitations and risks

- `DeferredInputEventQueue` moves bounded storage mechanics and tests, not event policy or replay side effects. Do not move unbounded coordination into engine code.
- Non-empty live input and textarea values still render without `text-transform`; supporting them needs source-to-rendered caret, selection, multiline row and hit-offset translation. Transformed-placeholder native pixels remain unverified.
- Lane saturation retains its prior log-and-drop behavior; owner-focus transition/deferred-input hard-cap exhaustion still stops the demo to avoid stale focus state.
- The public transform projection remains intentionally lossy for callers that need composed values; `StyleTree::text_transform_components` is the exact composed API.
- Native acceptance and broad standards conformance are still open. The worktree's `.gitignore` edit and untracked archive/reference paths are user-owned.

## Why work stopped

The placeholder locale correction passed the local gate, and CUA still cannot attach to the running preview. Continue the broader readiness goal with bounded source/test slices; live control values remain the next target.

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
