# Next Agent Plan

## Current checkpoint

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Latest source commit: `c34f427b2b472638c8ef9846b46d01c56582afda` (`test: verify async iterator close on rejection`), parent `4b57b61855c3376782b58cda56f9550a299d2934`. Exact-SHA GPT-6 Luna High review: ACCEPT; the reviewer did not run tests. The earlier `aria-labelledby` source commit `f8f8107f53efbbbc76ee71940ce35d947c6d6187` was also accepted. Local verification is recorded below.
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

## ES2026 runtime-path regressions

`ec395515f4250100bdb0ceaa167d1add4f848562` added a `ScriptRuntime` test for `Iterator.concat`; exact review rejected it because post-close `next()` was called after the call-log snapshot. `4b57b61855c3376782b58cda56f9550a299d2934` corrected the test to call it twice and assert no source effects; exact review ACCEPTED. `c34f427b2b472638c8ef9846b46d01c56582afda` adds `Array.fromAsync` mapper-rejection coverage and exact review ACCEPTED. The tests check `Iterator.concat` method lookup/lazy opening/active-source close and no later effects, plus `Array.fromAsync` rejection identity, one async-iterator pull, exactly one close and a drained bounded job queue. They exercise the trusted-fixture `ScriptRuntime` API only and do not establish full ECMAScript 2026 or page-script conformance. See [runtime feature evidence](../evidence/javascript-test262.md) and [JavaScript runtime architecture](../architecture/05-javascript-runtime.md).

## Verification and before/after

- After the final accessibility source change, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-interaction accessibility::tests` passed 9/9. After the two ES2026 runtime regressions, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-script` passed 260/260. The latest full local gate `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 on the exact source tree: workspace checks/tests, 95 interaction tests, 293 layout tests, 302 interactive-demo tests, 2 native-render example tests, strict all-target Clippy, formatting and the no-CI guard passed. One environment-gated live HTTPS test was ignored. The exact reviewers did not run tests.
- The focus-test chronology: one focused pass preceded a 20-run stress loop that failed at iteration 4 on shutdown; after the FIFO completion barrier, 50/50 repetitions passed. In this follow-up, one `--exact` filter selected zero tests and is not a pass; a correctly qualified focused run passed 1/1. One deactivation-filter invocation yielded without a captured result, so it is not counted as a pass; the next exact filtered run passed 1/1. The focus test also passed in the completed 302-test example suites, including the latest full gate. Preserve all observations; a later pass does not erase an earlier failure.
- Focused tests for the other findings and formatting/diff/no-CI checks passed. No benchmark was run for this work, so no performance claim is made. The older Final_Sigma characterization has no matched baseline and is not evidence of improvement.
- Before the accessibility follow-up, `aria-labelledby` did not cover nested name sources or shared targets across nested traversals. It now applies bounded ordered traversal, hidden-reference fallback, embedded control values and whole-computation deduplication; the latest 9 focused tests and full gate passed.
- Before the runtime regressions, wrapper tests sampled `Iterator.concat` with arrays and `Array.fromAsync` with successful sync/async inputs. They now also assert lazy iterator acquisition and close behavior, mapper-rejection closure, rejection identity and bounded job-pump completion.

## Stop reason and next bounded target

The reported static findings are addressed except native UI acceptance, for which no inspectable application surface was available. Continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work; do not claim completion.

### Next bounded target — `Array.fromAsync` next rejection propagation

The new mapper-rejection test does not cover rejection from an async iterator's `next()` promise. Add `array_from_async_propagates_next_rejection_without_closing` through `ScriptRuntime`, grounded in [ECMA-262 2026 §23.1.2.2](https://tc39.es/ecma262/2026/multipage/indexed-collections.html#sec-array.fromasync): preserve the rejection value from `Await(nextResult)` and verify this abrupt step does not call the iterator's `return()` method.

Use one finite instrumented async source whose `next()` rejects with a unique object and whose `return()` records calls. Catch the `Array.fromAsync` result and assert rejection identity, one `next`, no `return`, and a `QueueEmpty` job-pump result after the bounded pump. Preserve the current memory/interrupt limits and keep external-page scripts disabled. First run `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-script array_from_async_propagates_next_rejection_without_closing`; then run the crate suite and full local gate at the end of this code batch. If the regression exposes a mismatch, patch only the narrow wrapper/engine cause. Stop this target when the regression and gates pass; do not infer full ECMAScript 2026 or browser integration from it.

## Constraints

- Keep focus, transform, document traversal, name computation and queue storage bounded.
- Keep `.github/workflows/` absent. Do not push or open a pull request without authorization.
- Preserve `.gitignore`, `latest_code_20261030a.zip` and `reference/`.
- Do not infer complete CSS 3.0, ES2026, native accessibility, comparative performance or production-browser readiness from these results.
