# Next Agent Plan

## Current checkpoint

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Latest source commit: `f8f8107f53efbbbc76ee71940ce35d947c6d6187` (`accessibility: deduplicate nested name references`), parent `ba7ca5571817685221c9283301ff6946b4412eef`. Exact-SHA GPT-6 Luna High review: ACCEPT; no tests run by reviewer. Local tests and the full gate are recorded below.
- Preserve the user-owned `.gitignore` change and untracked `latest_code_20261030a.zip` and `reference/`. `.github/workflows/` remains absent. No push or pull request was created.
- Superseded handovers and their provenance remain in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md); this file is the active checkpoint.

## Third-party static-review findings

Findings 1–9 were rechecked against the committed tree and addressed with deterministic coverage:

1. Focus transitions use bounded FIFO queues in `crates/acro-platform-macos/src/owner_focus.rs`, extracted from `interactive_demo.rs`. Tests cover mixed producers, saturation, reordering, stale results and window deactivation while a transition is pending.
2. Shaped-range mapping failure uses original-text identity fallback before flow output changes. Tests cover malformed, empty, mid-codepoint, out-of-range and ligature-expanded ranges.
3. The six public `TextTransform` variants remain intact. `TextTransformComponents` composes case, width and kana, including lowercase/full-size-kana, without a variant per combination.
4. Transform-budget exhaustion, including the 16 MiB rendered-resource cap, deterministically falls back to original text and increments the bounded `transform_budget_fallback_count()` diagnostic.
5. Final_Sigma context crosses adjacent CSS-visible inline DOM text resources with bounded traversal and resets at supported flow/atomic boundaries. Split/joined text, hidden/out-of-flow nodes, case-ignorable context, `<br>`, block and flex-item boundaries have regressions.
6. Collapsed-gap adjacency uses numeric coordinate equality. Deterministic tests cover signed zero and a one-ULP separation.
7. `pointer_focus_waits_for_transition_result_before_replaying_input` exposed a test shutdown race: its callback notification preceded worker task completion. A FIFO dispatch-result barrier fixed the cause. Full rerun chronology is below; earlier failures remain recorded in the archive.
8. Superseded handover sections are archived with provenance in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md); relative links were audited. This active handover is concise.
9. Focus/input queue logic is in the production owner-focus module with deterministic saturation and deactivation tests; the example no longer owns that queue.
10. Native acceptance remains unavailable. CUA initially listed Acrolium and `AcroliumPreview` as stopped. `cargo run -p acro-platform-macos --example interactive_demo` remained alive but logged LaunchServices/HIServices-XPC invalid-connection errors; CUA exposed no inspectable surface, `getApp(path)` returned `Invalid app`, and the process was stopped with Ctrl-C. Earlier binding by `dev.acrolium.preview` and `dev.acrolium.native-render` timed out. These observations do not prove the app cannot launch. No live native pointer or keyboard event delivery, accessibility-tree capture, VoiceOver, or clipboard acceptance was obtained. Windows/Linux runtime acceptance is also open.

## Accessibility snapshot follow-up

The bounded link/control snapshot's `aria-labelledby` work is in commits `8863ec86662346aab4f505a99790d1aa0c7f6ae4`, `ba7ca5571817685221c9283301ff6946b4412eef` and `f8f8107f53efbbbc76ee71940ce35d947c6d6187`. The first two exact reviews identified missing nested naming, hidden-subtree context and whole-name target deduplication. The final commit fixes those issues: ordered IDREF targets are deduplicated across one name computation, each independent computation clears its set, and hidden referenced context propagates through nested fallback. The final exact-SHA review accepted the change. The target set is bounded by the shared name-node budget and recursion by the reference-depth cap.

The snapshot remains a bounded platform-neutral projection, not a hierarchical accessibility tree or native bridge. CSS-hidden referenced content cannot be separated from off-screen/unrendered content without a computed-style visibility map. See [snapshot evidence](../evidence/accessibility-snapshot.md), [render architecture](../architecture/03-render-pipeline.md) and [testing strategy](../testing/00-testing-strategy.md).

## Verification and before/after

- After the final source change, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-interaction accessibility::tests` passed 9/9. The full local gate `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 on the exact source tree: workspace check and tests, 95 interaction tests, 302 interactive-demo tests, 2 native-render example tests, strict all-target Clippy, formatting and the no-CI guard passed. One environment-gated live HTTPS test was ignored. The reviewer did not run tests.
- The focus-test chronology: one focused pass preceded a 20-run stress loop that failed at iteration 4 on shutdown; after the FIFO completion barrier, 50/50 repetitions passed. In this follow-up, one `--exact` filter selected zero tests and is not a pass; a correctly qualified focused run passed 1/1. One deactivation-filter invocation yielded without a captured result, so it is not counted as a pass; the next exact filtered run passed 1/1. The focus test also passed in the completed 302-test example suites, including the latest full gate. Preserve all observations; a later pass does not erase an earlier failure.
- Focused tests for the other findings and formatting/diff/no-CI checks passed. No benchmark was run for this work, so no performance claim is made. The older Final_Sigma characterization has no matched baseline and is not evidence of improvement.
- Before the accessibility follow-up, `aria-labelledby` did not cover nested name sources or shared targets across nested traversals. It now applies bounded ordered traversal, hidden-reference fallback, embedded control values and whole-computation deduplication; the latest 9 focused tests and full gate passed.

## Stop reason and next bounded target

The reported static findings are addressed except native UI acceptance, for which no inspectable application surface was available. Continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work; do not claim completion.

### Next bounded target — `Iterator.concat` lazy opening and early close

The current wrapper smoke test in `crates/acro-script/src/lib.rs::runs_selected_es2026_intrinsics_through_the_runtime_api` concatenates arrays only. Add a separate deterministic `ScriptRuntime` regression for custom iterable protocol effects, grounded in [ECMA-262 2026 §27.1.3.2.1](https://tc39.es/ecma262/2026/multipage/control-abstraction-objects.html#sec-iterator.concat): `Iterator.concat` retrieves each source's `Symbol.iterator` method when called, but opens and steps inner iterators lazily. If the combined helper is closed while one source is active, it closes that source and must not open later sources.

Use two finite instrumented sources and an ordered call log. Assert method lookup order at construction; no iterator opens before the first `next()`; only the first source opens and yields; `return()` closes that active iterator exactly once; the second source is never opened; repeated `next()` calls after closing do not repeat source effects. Keep the test isolated to `ScriptRuntime` and finite work. Preserve source order, laziness, exactly-once close behavior, existing runtime memory/interrupt limits, and the boundary that external-page scripts remain disabled. First run `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-script iterator_concat_is_lazy_and_closes_only_the_active_source`; then run the crate suite and the full local gate at the end of this code batch. If the focused regression exposes a mismatch, patch only the narrow wrapper/engine cause. Stop this target when the regression and gates pass; do not infer full ECMAScript 2026 or browser integration from it.

## Constraints

- Keep focus, transform, document traversal, name computation and queue storage bounded.
- Keep `.github/workflows/` absent. Do not push or open a pull request without authorization.
- Preserve `.gitignore`, `latest_code_20261030a.zip` and `reference/`.
- Do not infer complete CSS 3.0, ES2026, native accessibility, comparative performance or production-browser readiness from these results.
