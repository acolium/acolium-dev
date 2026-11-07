# Archived next-agent handover history

Archived 2026-11-03 from `NEXT_AGENT_PLAN.md` at source HEAD `4cb15d8fca52f29859d942ec249880c43beadc85`. This file preserves the superseded handover sections and their provenance; status and continuation statements below are historical. The authoritative current state is in [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). Relative links remain valid from this directory; stale self-navigation wording is redirected to the current handover.

# Next Agent Plan

## Proportionate verification guidance — 2026-11-03

Updated `AGENTS.md`, `MASTER_AGENT_PLAN.md` and the browser architecture execution plan to require focused, risk-appropriate checks before each commit and the applicable broader gate at the end of a substantive code batch, rather than repeating expensive checks on every commit. Documentation-only and handover commits use applicable lightweight checks unless their content requires more; documentation tests remain part of the broader gate or run earlier when Rust documentation examples change. Checks are rerun when later changes can affect their scope, and unrun or deferred checks must be reported. No check or test was removed from `scripts/check-local.sh`.

This documentation-only session ran `git diff --check` and `./scripts/assert-no-ci.sh`; tests, Clippy, rendering and the full local gate were not rerun. The prior guidance commit is `a57b5c7b`; pre-existing uncommitted CSS and unrelated work remain in place. Stop reason: the requested agent instructions are updated. Next, inspect and resume the pending CSS composition work below while preserving public APIs and bounded resources. Keep external-page scripts and hosted CI disabled; do not push or create a PR without explicit authorization.

## Agent guidance — 2026-11-03

Updated `MASTER_AGENT_PLAN.md` with the opt-in Apple silicon macOS GPU-test runner command for the full local gate, its executable-path and custom-runner limitations, and the requirement to retain the applicable checks. The preceding implementation was committed as `2abfbe69315f837919307d1b1095ed997bd01a64` (`test: avoid macOS GPU test startup scan`); its measured results and verification are recorded below. The previously uncommitted CSS and unrelated work remain in place. This documentation-only session did not rerun tests, Clippy or rendering; `git diff --check` and the no-CI guard were run for the documentation change. Stop reason: the requested agent guidance is current. Next, inspect and resume the separately pending CSS composition work described below, preserving public APIs and bounded resource contracts. Keep external-page scripts and hosted CI disabled; do not push or create a PR without explicit authorization.

## macOS GPU test startup — 2026-11-03

The previously interrupted GPU suite was delayed before the test harness, not by a known hanging test. A macOS process sample showed AppKit's main-bundle initialization scanning the executable directory via `readdir`; the Cargo `target/debug/deps` wildcard exceeded the shell argument limit. On this machine, the unchanged 47-test GPU binary took 98.10 seconds on the first observed run and 19.35 seconds on a warm repeat from that directory, versus 5.42 seconds through a temporary hard link. These are single, uncontrolled observations. The machine also had approximately 18 GiB swap in use; its contribution was not isolated.

Added the opt-in `scripts/macos-gpu-test-runner.sh` and README command for Apple silicon macOS. It runs only `acro_gpu_wgpu-*` binaries through a hard link (or copy) in a temporary directory; other executables run directly, arguments and exit status are preserved, and isolation failure falls back to the original path. The executable path changes for that GPU binary; do not assume that is transparent for future tests that inspect their executable or bundle path. No source or test assertions were removed, no build cache was deleted, and no default Cargo runner was overridden.

With the runner, `cargo +1.95.0 test -p acro-gpu-wgpu --lib --locked -- --test-threads=1 --quiet` passed all 47 tests in 5.90 seconds including Cargo overhead. `cargo +1.95.0 test --workspace --locked --quiet` passed with the runner in 191.23 seconds; one existing test was ignored. `sh -n`, direct-executable success/failure forwarding, a GPU-named fixture with a spaced argument and exit status 37, and temporary-directory failure fallback passed. `git diff --check` and the no-CI guard passed. No Clippy, render or clean-build performance comparison was performed. Stop reason: the reported GPU startup delay now has a verified opt-in workaround; resume the pending CSS work below after checking its current state. Preserve existing uncommitted work and public/resource contracts; external-page scripts and hosted CI remain disabled, and no push or PR is authorized.

## Development verification loop — 2026-11-03

Documented package-scoped Cargo check and test commands in `README.md` for fast edit feedback, while retaining the existing complete local gate. On the existing worktree with warm artifacts, the full all-target workspace check took 0.45 seconds; the `acro-style` library tests passed 394 tests in 0.57 seconds, and the documented full package test passed in 8.87 seconds including doc tests. These are single observations, not controlled benchmarks or a claim that the compiler itself is faster. An earlier invalidated workspace check took 2m 47s. The default workspace test build also compiled normal examples, so the full gate was not changed: dropping that step could lose link-time coverage.

The workspace test run was interrupted after 88 seconds while the `acro-gpu-wgpu` test binary was still running; it did not pass or fail. No rendering, Clippy or performance benchmark was run in this session. The previously existing uncommitted CSS and other work was preserved. The target was limited to a safer fast iteration path; no engine or Cargo profile change was justified by the evidence. Resume the pending CSS composition work described below after confirming its current state. Preserve public APIs and resource bounds, keep external-page scripts disabled and hosted CI absent, and do not push or create a PR without explicit authorization.

## Workspace compilation check — 2026-11-03

On branch `codex/product-readiness-css-js-2026-10-23`, `cargo +1.95.0 check --workspace --all-targets --locked` passed with no errors or warnings in 2m 47s against the existing worktree. No compilation fix was needed. No tests, Clippy, rendering, or runtime verification were performed in this session. No source changes or commits were created for this check; the pre-existing uncommitted CSS work and unrelated files remain untouched.

The source HEAD before this handover was `baf5da6d3919bc4d6e60f31fc0ca62f37bdeda00` (`test: await focus worker completion`); its exact-SHA review status was not checked in this session. The prior handover below describes the remaining CSS composition and focus work, subject to verifying its assumptions against the current tree. Preserve the existing public API and bounded resource contracts, keep external-page scripts disabled and `.github/workflows/` absent, and do not push or create a PR without explicit authorization. Stop reason: the requested workspace check passed. Next bounded target: resume the separately pending CSS composition work described below after inspecting its current state and review evidence.

## Current handover — 2026-11-03 focus-transition worker completion

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; current `HEAD` is `cb0ccd9ff1fd868019da067e2f45a494dadf655e`. Exact-SHA GPT-6 Luna High review ACCEPTED it and `15183e4eb6436b882ff8e198a54f76408f626ad6` with no actionable findings. Source commit `e7491405684ae4889e53a3a8a8101322d089b6ef` was rejected for one P3 stale evidence value and had no source finding; `15183e4e` corrected it. The focus-worker completion test and the separate lowercase/full-size-kana feature are uncommitted. Commit only the test and this handover for the current test-fix commit; do not stage the CSS files in that commit. Record the test-fix commit's exact SHA/review in the next handover-bearing commit before another source commit.
- This is a local-only branch with no upstream. Do not push or create a pull request without explicit authorization.
- Preserve the unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`.
- Hosted CI is prohibited; `.github/workflows/` must remain absent.

### Completed target — deterministic focus-test completion barrier

`pointer_focus_waits_for_transition_result_before_replaying_input` previously notified the test from inside its dispatch callback, before the page worker completed that task's checkpoint. The test could therefore call `shutdown()` while the worker still owned a task. A test-only pointer-move task with a dispatch-result ID now acts as a FIFO completion barrier; the test waits for its published result before shutdown.

The focused test passed once, then a 20-run stress loop failed on iteration 4 at the shutdown assertion, after all event-order assertions had passed. The worker callback's event channel was not a completion signal. After the FIFO dispatch-result barrier, the focused test passed 50/50 repetitions. A prior `--exact` invocation selected zero tests because it omitted the `demo::tests::` prefix; it is not counted as a test pass.

### Separate uncommitted target — CSS Text Level 3 `lowercase full-size-kana`

The current worktree also contains uncommitted parser, style, text-resource, layout, selection/copy, documentation and native-capture changes for `lowercase full-size-kana`. They apply Unicode 17 lowercase, choose final sigma from the original text node, then use the CSS Text Level 3 Appendix G kana mapping, preserving source ranges and original copy. Test-first focused regressions and the full workspace, example, check, Clippy, render and native-pixel gates passed before the focus-test-only edit. This target is not ready to commit: the current third-party review identified that adding a `LowercaseFullSizeKana` public enum variant and another per-composition text-transform kind worsens the variant-per-combination design. Preserve the public enum shape and resolve a general composition representation before committing that slice.

### Verification performed

- The correctly filtered focus test passed once, failed at shutdown on iteration 4 of the first 20-run stress attempt, then passed 50/50 after adding the dispatch-result completion barrier. `cargo +1.95.0 fmt --all`, `git diff --check` and the focused test loop passed after the test edit.
- Before the focus-test edit, the separate CSS feature passed: focused style/text/layout/engine tests (2/2/1/1); `cargo +1.95.0 test --workspace --locked --quiet` (one existing live HTTPS test ignored); `check --workspace --all-targets`; `test --workspace --examples` (302 interactive-demo, 2 native-render); strict all-target Clippy; render smoke; native smoke (ten baselines, zoomed overlay and block-scroll probe; tracked evidence unchanged on the second run); formatting; diff check; and no-CI assertion.
- `CARGO_NET_OFFLINE=true ./scripts/package-preview-macos.sh` built and validated the ad-hoc signed preview bundle. `/usr/bin/open -n` failed with LaunchServices `-10822`; direct launch of the bundled executable with `--verify-interactions` succeeded and emitted startup/target diagnostics. CUA timed out attaching even while the Mac was unlocked and the app was running; live input, accessibility-tree observation and clipboard delivery remain unverified.
- The focused test-fix commit is pending exact-SHA GPT-6 Luna High review. Prior accepted commit outcomes remain as stated above. The currently uncommitted CSS source and evidence are separate from this test-fix commit.

### Verification not performed and known limits

- Third-party review disposition: (1) a single pending owner-focus task can overwrite/drop or be resent stale when saturated; combined producer/reordering/deactivation coverage is open; (2) transformed shaper ranges that fail source mapping return `InvalidTextMetrics`; safe fallback coverage is open; (3) general CSS transform composition is missing and the uncommitted variant worsens the design; (4) the 16 MiB identity fallback is silent; deterministic bounded diagnostics/decision are open; (5) Final_Sigma context is one text node with no adjacent-node regression; justify/test the boundary or extend it; (6) collapsed-gap position checks use exact float bits without a rounding-boundary regression; (7) the named focus test flake is reproduced and its test-only shutdown race is fixed as above; (8) the handover file still contains extensive superseded history; (9) focus queue logic remains in the 38k-line example and a small production coordinator appears feasible; (10) physical native acceptance and performance measurements remain unavailable/unclaimed.
- No allocation, latency or RSS benchmark was run; no performance improvement is claimed. Full CSS 3.0, ES2026 JavaScript and production-browser readiness remain open.

### Stop reason and next bounded target

The focus-test shutdown race now has a deterministic completion barrier and passed 50 repeated focused runs. Exact-SHA review of the test-fix commit is the remaining gate for that commit. Next, resolve the transform-composition concern and finish the separate uncommitted lowercase/full-size-kana slice without adding another public `TextTransform` variant; preserve existing public enum/struct compatibility and account for any sparse sidecar memory. Then address the queued-focus loss/race with a bounded production coordinator and saturation/reordering/deactivation coverage. Continue through the remaining review checklist, committing one coherent concern at a time and obtaining exact-SHA GPT-6 Luna High review before every following commit. Do not claim full CSS 3.0, ES2026 or browser readiness.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent and preserve the unrelated worktree files listed above.

## Historical handover — 2026-11-03 uppercase/full-width checkpoint (superseded)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; the parent at the start of this CSS slice was `4212e851fec8ed2626c76a93e148e26d26c36b75` (`docs: record focus transition review`), which exact-SHA GPT-6 Luna High review ACCEPTED. Source commit `67988fa9cfc665e244f56755a03441c941b699e8` contains the uppercase/full-width implementation. Its exact-SHA GPT-6 Luna High review rejected one P2 documentation-completeness finding and reported no source finding. This docs-only correction updates the architecture and test-strategy contracts; its own exact SHA and review outcome must be recorded in the next handover-bearing commit. The earlier source commit `d9430e92ebcef898a885d53f84d3e56374171dc6` has no source finding; its sole handover finding is recorded below.
- This is a local-only branch with no upstream. No push or new pull request is authorized.
- Preserve the unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`.
- Hosted CI is prohibited; `.github/workflows/` must remain absent.

### Completed target — combined CSS Text Level 3 `full-width full-size-kana`

CSS parsing and cascade accept `text-transform: full-width full-size-kana` in either keyword order, with output always applying the full-width mapping before the full-size-kana mapping. Thus `ｧ` becomes `ア`. The composed per-scalar path creates one rendered resource, maps preserved U+0020 to U+3000, and reuses existing rendered-text/crosswalk budgets and identity fallback. Layout measures the rendered output and applies the U+3000 advance to collapsed spaces. Original DOM text remains the source for script-visible content, selection offsets and copy.

Before this slice, standalone full-width and full-size-kana worked, but their supported CSS Text Level 3 composition was rejected. After it, either syntax order resolves to the same phase order; preserved and collapsed spaces, line measurement, byte ranges, selection and original-source copy are covered. Combinations with case-transform keywords remain unsupported.

### Commits created and exact-SHA review

- `a3fd370fb8878b8469ad5128a1be3ad32d633031` — `interaction: dispatch pointer focus events`; GPT-6 Luna High ACCEPTED.
- `10ce9fa0e24ab46e493d0395f0988f5ba1d4e7c9` — `interaction: verify window focus loss dispatch`; GPT-6 Luna High ACCEPTED.
- `2cd769e879f664cd407425f443f43f65c67e95e3` — `interaction: verify pointer link focus events`; review REJECTED one P2 because a counter did not prove click/focusin dispatch.
- `4a030d2000a5ca83465fc5e095bead57c5346adc` — `test: assert pointer link focus event order`; review REJECTED one P2 because tracing listeners were registered in the normal demo and could retain/append DOM trace state.
- `3db238eb194f64d01987ec681204ac34ed0a2a38` — `test: isolate pointer focus tracing`; GPT-6 Luna High ACCEPTED with no actionable findings.
- `8a02a2e173c4586c419c54e3ce1274b1c5d26de5` — `text: support CSS full-size kana transform`; GPT-6 Luna High ACCEPTED with no actionable findings. The reviewer verified the 58-entry table against Appendix G and confirmed sorted lookup, budget fallback, source ranges, layout, selection and copy behavior.
- `3e60292a1f2e24a734d9093e2ee6b96cf1a847a7` — `docs: hand over full-size kana transform`; GPT-6 Luna High REJECTED one P2 because the handover omitted its own commit and docs-only verification record. This revision records that review outcome.
- `5c7b78e089ea8d352b2d569dd5ebf6348b48a725` — `docs: record handover review evidence`; GPT-6 Luna High REJECTED one P2 because it used `HEAD` instead of recording its exact commit SHA. The docs-only checks (`cargo +1.95.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh`) passed before that commit; no tests, build, render or native interaction checks were run.
- `4c9e0b93c83d4cd847bc4bd584a0cb8fb04e1460` — `css: compose full-width and full-size-kana transforms`; GPT-6 Luna High REJECTED two P2 findings: replacing the public enum with a private-field newtype breaks enum variant imports and downstream matches, and the included handover incorrectly said the commit was uncommitted/future. The reviewer found no transform-behavior issue. Commit `0c9ff415` below preserves the enum API and corrects the recorded handover state.
- `0c9ff415986a225c703bf1e52d7296626e7f4e43` — `style: preserve TextTransform enum API`; GPT-6 Luna High REJECTED one P2 because the handover still called the correction pending and did not list this commit. The reviewer found no source-code issues: the public enum shape, existing variants, one-byte size, stable Debug output, parser behavior and compatibility regression were verified. This handover update records the exact SHA and review outcome.
- `d9430e92ebcef898a885d53f84d3e56374171dc6` — `interaction: preserve queued window focus order`; exact-SHA GPT-6 Luna High REJECTED one P2 because the handover described its changes as pending and omitted this exact SHA. The reviewer found no source-code issue and confirmed the test's queue/order assertions and neutral queue-pressure diagnostic. This revision records the exact SHA and review outcome.
- `4212e851fec8ed2626c76a93e148e26d26c36b75` — `docs: record focus transition review`; exact-SHA GPT-6 Luna High ACCEPTED. The 13-line handover correction records `d9430e92` and accurately directs review of this correction before the next source commit. `git diff --check` and `./scripts/assert-no-ci.sh` passed; no tests, build or render were run for this docs-only change.
- `67988fa9cfc665e244f56755a03441c941b699e8` — `style: support uppercase full-width text transform`; exact-SHA GPT-6 Luna High rejected one P2 because the architecture and testing strategy omitted the supported pair. The reviewer reported no source finding. This correction adds the missing phase-order, expansion/range, and test-inventory descriptions.

### Verification actually performed

- Test-first coverage for the transform failed against the old builder/style APIs. After implementation, focused composition tests passed in `acro-text`, `acro-style`, `acro-layout` and `acro-engine`; the `acro-style` text-transform parser/cascade tests passed. The post-review compatibility test `text_transform_keeps_public_enum_variant_glob_imports` was added first and failed to compile against commit `4c9e0b93` with `TextTransform is a struct, not a module`; after restoring the enum and adding the combined variant, all tests in `acro-style`, `acro-text`, `acro-layout` and `acro-engine` passed (796 total).
- `./scripts/check-local.sh` was attempted twice with Rust 1.95.0, offline dependencies and serial test threads. Both attempts passed workspace all-target checking and all workspace unit/doc tests, then stopped in the interactive-demo example suite on a different timing-sensitive test: first `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` timed out waiting for a worker snapshot; second `deferred_input_retries_in_order_and_preserves_final_text_selection` observed `Contended` where the test expected `Queued`. Each test passed in isolation. A separate `cargo test --workspace --examples --locked --quiet` passed (302 interactive-demo and 2 native-render tests); one live HTTPS workspace test was ignored.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` passed on Rust 1.95.0. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; render traces match fixtures.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed after the correction. The aggregate `./scripts/check-local.sh` did not pass because of the two example-test failures described above.
- The new `focus_transition_retries_after_both_page_queues_are_full` regression passed after driving window deactivation, reactivation, pointer input, resize and key input through queue saturation. It verified the deactivation transition and later pointer-driven restoration transition execute in order, and that the deferred platform events replay in their original order. The test output exposed a misleading `dropping` diagnostic for a focus task retained in the pending retry slot; the queue-full message now describes submission pressure without claiming loss.
- After this regression and diagnostic update, `cargo test --workspace --examples --locked --quiet` passed all 302 interactive-demo tests and 2 native-render tests. `cargo clippy --locked -p acro-platform-macos --example interactive_demo -- -D warnings`, formatting, `git diff --check` and `./scripts/assert-no-ci.sh` also passed. No render smoke was run because rendered output did not change.
- The exact-SHA reviewer confirmed HEAD `d9430e92ebcef898a885d53f84d3e56374171dc6`, found no source findings, and independently passed `git diff --check`. Its own focused-test attempt was interrupted during dependency compilation (exit 130); the local focused regression and full example suite described above passed.
- For this handover-only correction, `git diff --check` and `./scripts/assert-no-ci.sh` passed; no tests, build or render were run.
- Test-first CSS parser/cascade coverage failed before implementation because both keyword orders computed to `none`; the parser returned zero declarations for the pair. The new `acro-text` test first failed to compile because composed mapping methods did not exist. After implementation, the uppercase/full-width parser and style tests (2), text mapping/budget tests (2), layout/whitespace test (1), and engine selection/copy test (1) passed.
- `cargo test --workspace --locked --quiet` passed the full workspace unit and documentation suites; one live HTTPS test was ignored. The affected suites reported 390 `acro-style`, 67 `acro-text`, 280 `acro-layout`, and 65 `acro-engine` tests passing. Strict `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. `cargo test --workspace --examples --locked --quiet` passed 302 interactive-demo and 2 native-render tests.
- The native render app-bundle smoke first failed under the command sandbox with LaunchServices `-10822`, then passed outside the sandbox using the repository's documented recovery path. All ten existing visual baselines and renderer probes matched; tracked evidence was unchanged. Those frames do not contain the new uppercase/full-width sample.
- `cargo check --workspace --all-targets --locked` passed after checking every crate, example and test target. For the source and handover in this commit, `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that traces match fixtures. The native-render app-bundle smoke passed all ten existing pixel baselines outside the sandbox with tracked evidence unchanged; those captures do not contain the new transform sample.
- Exact-SHA review of `67988fa9cfc665e244f56755a03441c941b699e8` found no source issue. Its focused-test attempt printed passing counts for `acro-engine` (65), `acro-layout` (280), `acro-style` (390) and `acro-text` (67) before the reviewer interrupted the command, which did not exit cleanly; no other reviewer checks were run. Local complete workspace, example, Clippy, render, check, format and no-CI evidence is listed above.
- The 58-entry kana mapping is recorded as verified against the current [CSS Text Level 3 Appendix G](https://www.w3.org/TR/css-text-3/) in the preceding accepted source review. The phase order is recorded in the text-transform evidence.
- For this documentation correction, `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No tests, build or render were rerun for these documentation-only changes.

### Verification not performed

- The Mac is unlocked. CUA inventory shows Acrolium Preview and Acrolium native-render running, but `getApp` attachment to both timed out. No native pointer/keyboard interaction or accessibility-tree capture was obtained. The separate native-render smoke compared ten existing frames, none of which contains this CSS transform; no feature-specific native pixel comparison was obtained.
- No allocation, latency or RSS benchmark was run; no performance claim is made.

### Known limitations

- This is a bounded CSS Text feature, not full CSS Text Level 3 or CSS 3.0 conformance. Only `uppercase full-width` and `full-width full-size-kana` pairs are supported; lowercase/full-width, case/full-size-kana, and three-keyword combinations, `capitalize`, language-specific casing and remaining CSS behavior are still open. The W3C draft marks full-width and full-size-kana at risk. Preserving the enum shape retains legacy variant-import/pattern syntax; adding public enum variants may require downstream exhaustive matches to handle them.
- Native UI acceptance remains unverified because CUA could not attach to Acrolium Preview or the Acrolium native-render app.
- Adding `FullWidthFullSizeKana` and `UppercaseFullWidth` to the public enum may require downstream exhaustive matches to handle the new variants. Continue the active CSS 3.0 and ES2026 product-readiness goal; do not claim full browser readiness.

### Completed target — preserve queued owner focus transitions

`pending_tab_focus_transition` is a generic owner-focus retry slot. The queue-pressure regression now drives native window deactivation while page-worker and owner-task queues are full, then defers reactivation, pointer input, resize and key input. It asserts that the retained transition to no focus is acknowledged before later inputs replay, that the pointer default's focus restoration follows the pointer event, and that reactivation/input events replay in arrival order. A shared queue-pressure diagnostic no longer labels tasks as dropped because the owner-focus caller may retain and retry them.

**Invariants:** never silently lose or reorder an accepted focus transition when worker or owner queues are full. Deferred window deactivation/reactivation and later input must follow the accepted transition result. Reject stale transitions against document generation and owner-focus revision; clear pending work only when the corresponding generation has ended or its result proves it obsolete. Keep queue storage bounded and backpressure explicit. Preserve focus-visible state, related targets, and page-worker shutdown behavior.

**Before/after:** before this regression, queue pressure coverage exercised a manually changed focus target but did not cover a real window-deactivation transition followed by reactivation and subsequent inputs while retry was pending. After it, the test proves transition/result ordering, deferred-event order and successful draining for that path. Source behavior otherwise remains unchanged.

### Completed target — CSS `uppercase full-width`

The current W3C [CSS Text Level 3 §2.1](https://www.w3.org/TR/css-text-3/#text-transform-property) allows a case transform together with `full-width`; §2.1.2 orders case conversion before full-width. Acrolium now accepts `uppercase full-width` in either keyword order and maps each Unicode 17 uppercase result scalar through the full-width table without an intermediate string. Thus `ß` renders as `ＳＳ`. Preserved U+0020 maps to U+3000; collapsed gaps use the existing width-aware path. The transform shares existing rendered-text/crosswalk budgets and whole-source fallback. Original DOM source, selection ranges and copy remain unchanged.

**Invariants:** uppercase before full-width; no partial text mutation on budget or mapping failure; preserve source-to-rendered ranges for expansions and width mappings; measure transformed glyphs and preserved/collapsed spaces consistently; preserve all prior `TextTransform` enum variants and reject combinations outside the implemented subset; retain original script-visible and copied text.

**Recommended first actions:**

1. Obtain exact-SHA GPT-6 Luna High review of this documentation correction before another commit; then record its exact SHA and review outcome in the next handover-bearing commit. Only after that review, start the planned `lowercase full-width` source slice.
2. Verify the CSS Text grammar and order for `lowercase full-width`; the spec applies case before full-width and final-sigma context needs to remain source-based.
3. Add test-first parser, resource mapping/budget, layout whitespace/measurement, selection and copy coverage for Unicode lowercase expansions and final sigma.
4. Run focused crate tests, the full workspace/example gates, strict Clippy, render smoke, formatting, diff and no-CI checks. Inspect the complete diff, commit one coherent concern, then wait for exact-SHA review before another commit.

### Why this checkpoint stops

The uppercase/full-width implementation passed local workspace tests, strict Clippy, the example suite, render checks and native-render baseline smoke. Exact-SHA review found no source issue but identified missing architecture and testing-strategy descriptions. This docs-only commit records the correction; its exact-SHA review must finish before starting `lowercase full-width`. Keep the overall CSS 3.0 and ES2026 readiness goal active.

### Additional confirmed risks and deferred audits

- `merge_case_expansion_clusters` returns `InvalidTextMetrics` when a shaped source range cannot map through the crosswalk (`crates/acro-layout/src/lib.rs` near line 7617); malformed shaped-range and ligature coverage is absent. Define fallback behavior only with a deterministic reproduction and a safe invariant.
- Greek final-sigma casing context is resolved within one DOM text node. Budget exhaustion for transformed resources silently keeps original text without a surfaced diagnostic.
- A layout path compares exact float bit patterns for adjacent x positions (`crates/acro-layout/src/lib.rs` near line 7502); audit whether rounding differences can break the intended adjacency before changing it.
- `pointer_focus_waits_for_transition_result_before_replaying_input` has previously shown intermittent timing failure; it passed in the last aggregate test run, so no failure is claimed for this slice.
- `crates/acro-platform-macos/examples/interactive_demo.rs` is about 38,400 lines. Keep the next change scoped and extract only a directly testable queue contract.
- `NEXT_AGENT_PLAN.md` is roughly 3,300 lines / 584 KiB, mostly superseded handovers. Plan a separate documentation-only archival change that preserves the historical text and repairs relative links; do not combine it with the next focus fix.
- The native application remains unverified: the Mac is unlocked and Acrolium Preview is in CUA inventory, but attachment by bundle ID timed out and `open -b dev.acrolium.preview` could not resolve the bundle. Retry only if a reliable native launch/attach path becomes available; deterministic event tests remain available.

**Do not assume:** combined casing transforms, full CSS Text/CSS 3.0, full ES2026, native interaction or comparative performance have been established.

**PR/CI constraints:** do not push or create a pull request without explicit human instruction; keep `.github/workflows/` absent; preserve the unrelated worktree files listed above.

## Historical handover — trusted-fixture programmatic focus events (superseded 2026-11-03)

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Existing PR: none found for head `acolium:codex/product-readiness-css-js-2026-10-23` in connected GitHub search; local branch has no upstream.
- Head commit before this handover correction: `ae3becd15b7c25d65604cbce5722150de5582ebb` (`docs: record focus handover stop reason`).
- Preserve the existing `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`; they remain untouched.
- Hosted CI is prohibited; `.github/workflows/` must remain absent.

## Target pursued

Implement trusted focus events for programmatic focus changes in the trusted-fixture DOM runtime, preserving synchronous owner focus state and reentrant focus behavior.

## Completed

Trusted-fixture `Element.focus()` and `Element.blur()` dispatch the ordinary four-event focus sequence: `blur`, bubbling `focusout`, `focus`, bubbling `focusin`. Coverage includes initial entry, movement, leaving, related targets, trusted flags, capture/bubble phases, body fallback during old-target events, rejected/no-op requests and reentrant focus. If a blur listener redirects focus and immediately blurs the redirect, the old target's `focusout.relatedTarget` is `null`; a persistent redirect is reported as the related target. Native owner focus events remain unsupported.

## Commits created

- `487f0eaeaae1e5afb3682e22575cc4b51970b270` — `docs: correct render trace handover ledger`; exact-SHA GPT-6 Luna High review ACCEPTED.
- `af88a92c09e99e2b6b6029fd6dad4197d6c2bf2a` — `text: support bounded Unicode lowercase rendering`; exact-SHA review ACCEPTED.
- `c5df3a06608fe92983bfdc5090976023f3d2fc87` — `test: capture lowercase native rendering`; review REJECTED one P3 for stale render README metadata.
- `5e0b6b2675e2bb7b3aa9f9549ac542a2439ade3f` — `docs: refresh native author css capture summary`; exact-SHA review ACCEPTED and corrected that metadata.
- `774183b39b2ae9bb9de4ee68061bbc20edd9d611` — `interaction: dispatch trusted programmatic focus events`; review REJECTED one P2 about `document.activeElement` during the old-target blur handler.
- `9db9e7982e285aef3f29bf227bc5b563292e8215` — `interaction: order focus state around blur events`; review REJECTED one P2 because dedicated DOM focus evidence still said these events were unsupported.
- `fea83a7c69f226f9f4cccb6e8d63ebe4e4d18910` — `docs: align focus evidence with trusted dispatch`; exact-SHA review ACCEPTED and removed the stale claim.
- `ddd5a314250d8cf3277f969bd378c7d7af530188` — `interaction: dispatch bubbling focus transitions`; its review request initially used an invalid full SHA, then the reviewer resolved this exact commit from its short ID and REJECTED one reentrant redirect-then-blur related-target issue.
- `9cac63f0e84367d455c931d661e06e3a326b0662` — `interaction: clear redirected focusout targets`; exact-SHA review ACCEPTED and added the redirect-then-blur regression.
- `3b0ab9f65e90443f72da47de5fe48073fd04aa34` — `docs: hand over native keyboard focus target`; exact-SHA review REJECTED one P2 because it omitted existing-PR status.
- `8125b702ae16b7873966d899caeece4456d0a627` — `docs: record branch pull request status`; exact-SHA review REJECTED one P2 because it omitted an explicit stop reason.
- `ae3becd15b7c25d65604cbce5722150de5582ebb` — `docs: record focus handover stop reason`; exact-SHA review REJECTED three P2 handover omissions: current HEAD/commit record, checks for the handover commits, and before/after observations. This correction records them.

## Verification actually performed

- Test-first regression for redirect-then-blur failed against `ddd5a314`; after correction, `CARGO_NET_OFFLINE=true cargo +1.95.0 test --locked -p acro-script element_focus_and_blur_update_worker_state_synchronously -- --nocapture` passed.
- After `9cac63f0`, `RUST_TEST_THREADS=1 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0. Workspace checks, unit/doc tests, 292 interactive-demo tests, two native-render tests, example targets and strict Clippy passed. An earlier run hit an unrelated timing-sensitive worker wakeup test; isolated and final full reruns passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; render traces match fixtures.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The three handover correction commits (`3b0ab9f`, `8125b70`, `ae3becd`) changed only `docs/agents/NEXT_AGENT_PLAN.md`; staged diff checks passed before each commit. No tests/build/render checks were run for those documentation-only commits.
- Exact-SHA review outcomes are listed above. Reviewer evidence for `3b0ab9f`, `8125b70` and `ae3becd` also confirmed the focus source claims and PR search result.

## Verification not performed

- The user confirmed the Mac was unlocked. Acrolium Preview appeared in app inventory, but the CUA bridge returned `Invalid app` by display name and timed out attaching by bundle ID. No native pointer/keyboard interaction, screenshot, accessibility-tree capture or pixel comparison was obtained.
- No allocation, latency or RSS benchmark was run; no performance improvement is claimed.

## Before/after observations

- Before the focus source slice, trusted-fixture `Element.focus()` and `Element.blur()` updated owner focus state without dispatching FocusEvents. After it, those methods synchronously dispatch the bounded trusted four-event transition and preserve the body fallback while old-target events run; redirect-then-blur reports a null related target.
- Before the handover corrections, the plan omitted pull-request existence, a stop reason, the pre-correction head, checks for the documentation commits and an explicit before/after record. This version records the GitHub search/local upstream result, stop reason, current pre-correction head, actual documentation checks and source behavior comparison. No source behavior changed in the handover commits.

## Known limitations / risks

- Programmatic focus events are covered; native owner focus changes still do not dispatch FocusEvents. Focus options, scroll-to-view, shadow focus, accessibility focus and full HTML focus conformance remain unsupported.
- The broad CSS and JavaScript conformance goals remain active. This slice does not establish full CSS 3.0, ES2026 JavaScript or production-browser readiness.
- Native visual/input acceptance remains unverified because the CUA bridge could not attach, although the Mac was unlocked.

## Why this agent stopped

- Completed target: the bounded programmatic focus-event slice was implemented, verified and reviewed.
- Details: this checkpoint ended before the next bounded source slice, native Tab focus-event delivery. The CUA attachment failure limits native acceptance evidence but does not block deterministic worker-side work.

## Superseded native acceptance checkpoint 2026-11-04

Archived from `NEXT_AGENT_PLAN.md` before the 2026-11-05 live CUA check, at source HEAD `66736881b0579055f069dc48623aafdb3f21369e`. The superseded disposition said native acceptance was unavailable because the CUA bridge could not attach to an inspectable window; findings 1–9 were listed as addressed. Its next target was CSS Text Level 3 `text-indent: <length-percentage> each-line` for supported blocks and table cells, with first-line/forced-break, soft-wrap and inheritance regressions. The old acceptance statement is superseded by the live-app observations in the current handover; the prior `text-indent` target remains useful follow-on CSS work. Earlier verification and review provenance remain in the checkpoint above.

## Next bounded target

Implement trusted focus events after an accepted native keyboard Tab default changes focus. Cover page-element movement and entry/exit from browser chrome with null related targets. Queue the focus transition before replaying deferred Tab input. Exclude native pointer focus, radio-arrow focus, application-deactivation events and focus options.

## Invariants to preserve

- Canceled, stale, invalid and no-op Tab defaults dispatch no focus transition.
- Keep transitions bound to the current document generation and owner focus revision; never dispatch from a stale task.
- Queue blur/focus events before deferred keyup so receiving key events observe the accepted focus.
- `blur`/`focusout` see the fixture body's focus fallback; `focus`/`focusin` see the accepted page target.
- Programmatic `Element.focus()` remains synchronous, and the owner acknowledgement must not duplicate events.
- Keep transition/task storage bounded and preserve cancellation, reentrancy and worker shutdown semantics.

## Recommended first actions

1. Confirm that HEAD is the documented handover correction, then obtain its exact-SHA GPT-6 Luna High review before creating another commit.
2. Recheck `PendingTabDefault`/`CompletedTabDefault` in `crates/acro-platform-macos/examples/interactive_demo.rs`, the browser worker task queue/runner and trusted focus dispatch in `crates/acro-script`.
3. Add deterministic failing tests for Tab movement, page entry/exit, cancellation, stale completion, related targets, event flags and ordering against deferred input.
4. Run focused `acro-script`, `acro-browser` and interactive-demo checks, then the local gate, render smoke, formatting, diff and no-CI checks.

## Do not assume

- Do not assume native interaction or pixel/accessibility behavior was tested.
- Do not assume CSS 3.0, ES2026 JavaScript or production-browser readiness is complete.
- Do not assume the three documentation commits received tests/build/render checks; only staged diff checks and exact-SHA review were performed.

## PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` worktree state.

## Historical handover — 2026-11-03 (superseded: bidi collapsed-gap selection)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. HEAD before this handover correction is `69e80c5c` (`docs: hand over bidi gap selection fix`); the latest source/fixture commit is `c28227d5b5e0074cb8be0d108ee5e177808cd210` (`test: refresh render traces for text geometry`). This is a local-only branch; no push or pull request is authorized.
- Preserve the unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`; they remain untouched.
- Hosted CI is prohibited; `.github/workflows/` must remain absent.

### Target completed — bidi collapsed-gap selection

Text fragments and their scene hit regions now retain the resolved bidi run direction. When a selection starts at a fragment's logical source end and continues, selection geometry includes only the gap on that logical-end side: the leading visual gap for RTL and trailing visual gap for LTR. If that side has no spacing, an opposite-side gap is not highlighted. Collapsed-gap hit testing, caret mapping and original-source copy remain available in visual bidi order.

Before the correction, the two-sided RTL fixture highlighted both visual gaps; a one-sided RTL fragment could also highlight the visual-right gap when its logical-end gap was absent. The corrected implementation selects only the source-following gap when that side exists. Layout, interaction, paint and scene regressions cover the mixed-bidi run, both-sided RTL geometry and symmetric one-sided opposite-gap cases.

### Commits and exact-SHA review

- `c01368c17a512643614560f64c803412165b09e6` — `text: keep collapsed gaps interactive in bidi order`. GPT-6 Luna High REJECTED one P2 because the source-end selection included both visual-side gaps in a mixed-bidi run.
- `10e7d1986384deef3d4efecc9aa4704a3354822c` — `interaction: preserve bidi selection gap direction`. GPT-6 Luna High REJECTED one P2 because its fallback could highlight the opposite visual-side gap when the logical-end side had no spacing.
- `9a1000f18dd2415fa896a944b6ea55daec018720` — `interaction: ignore opposite-side selection gaps`. GPT-6 Luna High ACCEPTED; its review confirmed the RTL-leading/LTR-trailing-only rule and symmetric one-sided regression. The reviewer did not run tests.
- `c28227d5b5e0074cb8be0d108ee5e177808cd210` — `test: refresh render traces for text geometry`. GPT-6 Luna High ACCEPTED. The fixture-only change adds generated `direction`, `collapsed_spacing` and `leading_collapsed_spacing` fields; the reviewer did not independently rerun render smoke.
- `69e80c5c` — `docs: hand over bidi gap selection fix`. GPT-6 Luna High REJECTED one P2 because the handover incorrectly claimed that `c28227d5` renamed a text-decoration trace field. Exact parent-to-commit inspection confirmed the reviewer: there is no such rename in that commit.
- Review each new commit against its exact SHA before creating the following commit. This corrected handover commit must receive exact-SHA GPT-6 Luna High ACCEPT before starting the next source commit.

### Verification performed

- The new one-sided regression failed before the correction on the RTL opposite-gap assertion; after correction, `cargo +1.95.0 test -p acro-interaction --locked` passed all 85 tests.
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 after the correction. Workspace checks, unit/doc tests, example tests (including 292 interactive-demo tests and two native-render tests), and strict Clippy passed.
- `LC_ALL=C CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed: all checked-in traces match rendered output.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. A normalized comparison of the 18 trace files against their parent confirmed that the trace changes are limited to the current text-fragment schema fields.
- No performance benchmark was run; no performance improvement is claimed.

### Verification not performed and known limits

- The user confirmed that the Mac was unlocked. App inventory listed Acrolium Preview as running, but the CUA bridge returned `Invalid app` for its display name and timed out attaching by bundle ID; a native-render app attach also timed out. No native pointer/keyboard interaction, accessibility tree, screenshot or pixel comparison was obtained. Keep native acceptance unresolved.
- The bidi direction tag chooses the logical-end selection gap; it does not implement CSS `direction`, RTL inline progression or vertical writing. Broader CSS Text and ECMAScript conformance remain incomplete.
- No allocation, latency or RSS benchmark was run. The local macOS UI bridge issue does not prevent deterministic platform-neutral source work.

### Next bounded target — standalone Unicode lowercase text transformation

**First inspection:** confirm this handover matches HEAD after review. Recheck the current CSS Text Level 3 `text-transform` algorithm and applicable WPT cases, then inspect `crates/acro-style/src/css.rs`, `TextTransform` cascade handling, `crates/acro-text/src/lib.rs` transform/crosswalk budgets and `scripts/generate_unicode_uppercase.rs`. Verify pinned Unicode 17 `UnicodeData.txt`, `SpecialCasing.txt` and any required casing-property inputs from official sources before generating a checked-in table; preserve their hashes and license notice.

**Target and scope:** accept standalone `text-transform: lowercase` for ordinary DOM text and apply locale-independent Unicode 17 default lowercase mappings before shaping and line planning. Include the conditional Final_Sigma rule rather than treating every scalar independently. Preserve the existing `none|uppercase|full-width` and CSS-wide `initial|inherit|unset` behavior. Keep multi-keyword combinations, `capitalize`, `full-size-kana`, locale-tailored casing and editable values/placeholders unsupported.

**Invariants:** script-visible and copied text stays original; caret, selection and grapheme boundaries map back to source across length-changing mappings; transformed output and crosswalks obey existing resource/collection bounds and whole-resource fallback; lowercase does not change whitespace-collapse or line-break opportunities; existing uppercase/full-width behavior and generated mappings remain byte-stable.

**Evidence:** add parser/cascade and text-resource regressions first. Cover ordinary ASCII and non-ASCII mappings, one-to-many mappings, Final_Sigma context across case-ignorable characters, source/rendered mapping, memory bounds and whole-source fallback. Add layout measurement/wrapping and interaction caret/selection/copy cases for any changed grapheme boundaries. Run focused style/text/layout/interaction/engine tests, full local checks, render smoke, formatting, diff checks and the no-CI guard. Regenerate and verify data from pinned official Unicode inputs; do not make performance claims without a benchmark. Review each coherent source/docs/fixture commit with GPT-6 Luna High before creating the next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` worktree state.

## Historical handover — 2026-11-02 (superseded: bidi collapsed-gap selection)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; current head is this handover commit (its exact SHA is recorded in Git history). Preserved-space source commit: `56115a1a02da1c2211e3496cf1e69226abade3dd`. Its evidence correction is `8637d7e20e20f3ddb712805615be6a42337d65c6`. This is a local-only branch; no push or pull request is authorized.
- Preserve the pre-existing `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`. They remain unstaged and untouched.
- Hosted CI is prohibited; `.github/workflows/` must remain absent.

### Target completed — preserved whitespace in `text-transform: full-width`

Map preserved U+0020 spaces to U+3000 in the supported `white-space: pre|pre-wrap|break-spaces` modes. Existing printable-ASCII and 131 Unicode 17 width mappings remain active. The one U+0020 surviving collapse in `normal|nowrap|pre-line` remains the next behavior target.

### Implementation and before/after

- Before this slice, `text-transform: full-width` left U+0020 unchanged in every mode. `TextResourcesBuilder` now exposes a bounded full-width transform path that maps U+0020 to U+3000 while reusing existing source/rendered crosswalk and identity fallback budgets.
- Layout selects that path only for the existing whitespace-preserving modes. It retains original source for script-visible text, source ranges, caret mapping, selection and copy. Preserved-space rendering uses the transformed width for line wrapping.
- Tests cover all six supported `white-space` values, rendered/source range round trips, preserved-space wrapping, rendered-width link hit geometry, fallback carets, selection/copy and whole-resource budget exhaustion. Collapsing modes continue to retain U+0020 unchanged in this slice.

### Commits and exact-SHA review

- `56115a1a02da1c2211e3496cf1e69226abade3dd` — `text: map preserved full-width spaces`. GPT-6 Luna High REJECTED one P2: `docs/evidence/css-text-transform.md` still said preserved-space transformation was unsupported. The reviewer reported no runtime findings; `git show --check` and the focused `full_width` tests for `acro-text`, `acro-layout`, `acro-interaction` and `acro-engine` passed.
- `8637d7e20e20f3ddb712805615be6a42337d65c6` — `docs: clarify collapsed full-width space limit`. It narrows the remaining limitation to the U+0020 survivor in `normal|nowrap|pre-line`. Fresh GPT-6 Luna High exact-SHA review ACCEPTED with no findings and passed `git show --check`.
- A read-only GPT-6 Luna High standards audit confirmed that CSS Text 3/4 order whitespace phase I before `text-transform`, and defines preserved whitespace as whitespace not removed or collapsed. WPT 006 tests a single surviving U+0020 in the default collapsing mode and expects it to transform. The CSS Text definition implies that extra run members are collapsed to zero advance; a separate multi-space regression must verify that behavior. WPT 007 covers preserved spaces in `pre-wrap`.

### Verification performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` — passed after the final source change and evidence correction on Rust 1.95.0. It completed workspace checks, unit/doc tests, the 292-test interactive-demo example, the 2-test native-render example and strict Clippy.
- `CARGO_NET_OFFLINE=true cargo +1.95.0 test -p acro-interaction --locked full_width` — passed all 3 focused interaction tests after the final test-coordinate correction.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The correction reviewer passed `git show --check 8637d7e2`.
- No allocation, latency or RSS benchmark was run. The new transform reuses existing bounded rendering and crosswalk limits; no performance improvement is claimed.

### Verification not performed and known limits

- No native pointer, keyboard, copy, scroll or touchpad input, screenshot, accessibility tree or pixel comparison was obtained. The prior interactive-demo launch succeeded, but the available CUA bridge could not attach to the duplicate app bundles and logged a HIServices XPC error; this is recorded in the earlier handover below. Keep native acceptance unresolved.
- The implementation covers only a bounded CSS Text subset. CSS Text marks `full-width` at-risk; no full CSS Text/CSS 3.0, ECMAScript 2026, cross-platform or production-browser conformance claim follows.
- The current native input bridge limitation does not block platform-neutral work. No external-page script execution, hosted CI or PR publication was added.

### Next bounded target — transform the surviving collapsed U+0020

**First inspection:** confirm this handover matches HEAD after review. Inspect `layout_text`, `collect_cluster_metrics`, `Flow.pending_space_width`, text-source range mapping and existing collapse/wrap tests. Recheck the current [CSS Text 3 transform-order rule](https://www.w3.org/TR/css-text-3/#text-transform-property), [preserved-whitespace definition](https://www.w3.org/TR/css-text-3/#white-space-property) and WPT [collapsed-space case 006](https://github.com/web-platform-tests/wpt/blob/master/css/css-text/text-transform/text-transform-fullwidth-006.html). The WPT fixture contains one U+0020 in a `text-transform:full-width` span and expects it to become U+3000.

**Target and scope:** transform the one positive-advance U+0020 that survives a collapsible run under supported `white-space: normal|nowrap|pre-line` before line wrapping/measurement. Leave collapsed-away members at zero advance and retain the prior `pre|pre-wrap|break-spaces` behavior. Include the WPT 006 single-space case and a separate multi-space run that verifies only the survivor gains advance. Do not add `white-space` values or other `text-transform` values.

**Invariants:** preserve original DOM/script text, copy output, source-byte carets, selection order, line-break opportunities and whole-resource budgets. The collapsed-away source characters must not become visible or add advance. Follow CSS text-processing order when applying `word-spacing`. Exercise inherited and inline `text-transform` ownership; only expand cross-text-node/inline collapse coverage if the current flow can identify the surviving source character without rescanning or unbounded state.

**Evidence:** add a failing regression first. Verify transformed measurements and wrap behavior in `normal` and `pre-line`, no soft wrapping in `nowrap`, and source/copy/caret behavior for the surviving run. Keep preserved-mode tests green. Run focused `acro-text`, `acro-layout`, `acro-interaction` and `acro-engine` tests, then the full local gate, formatting, diff checks and no-CI guard. Inspect allocations and scratch retention; do not claim speedup without a benchmark. Obtain exact-SHA GPT-6 Luna High review of each commit before creating the next commit.

### Invariants and PR / CI constraints

- No `unsafe` Rust in engine crates; preserve bounded memory and thread ownership contracts.
- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent and preserve the unrelated `.gitignore`, archive and `reference/` worktree state.
- Do not start the next source commit until this handover commit receives exact-SHA GPT-6 Luna High ACCEPT.

## Historical handover — 2026-11-02 (superseded: KeyboardEvent plan)

### Target and repository state

- Completed target: add the trusted-fixture `KeyboardEvent` constructor and deliver trusted host keydown/keyup events as `KeyboardEvent` instances, preserving the bounded key and Shift fields and matching cancelability.
- Branch: `codex/product-readiness-css-js-2026-10-23`; current head: `28a28a58c6e61e6c2ed828e938c47800dd022253` (`docs: correct keyup cancelability references`). Source implementation is `970595bc63de2f7d5e98bb60ab67d96f9fb8457a`; behavior correction is `121469b100136912a459a122aad8eada70f0a14e`.
- This is a local-only branch. Do not push or create a pull request without explicit human instruction. Hosted CI is prohibited; `.github/workflows/` must remain absent.
- Preserve the unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`; they remain unstaged and untouched.

### Exact-SHA review ledger for the completed target

- `5539c35cc6a6b46901809a46fc14c9d39d41ccf0` (`docs: hand over keyboard event target`) received exact-SHA GPT-6 Luna High REJECT because its commit ledger misstated subjects/roles and its handover-recording instruction was ambiguous.
- `8f0b0545c85698023664e43e29dee6e1f10d20c1` (`docs: correct keyboard handover ledger`) corrected those points and received exact-SHA GPT-6 Luna High ACCEPT with no findings.
- `970595bc63de2f7d5e98bb60ab67d96f9fb8457a` (`script: add KeyboardEvent support`) received exact-SHA GPT-6 Luna High REJECT because trusted host keyup was incorrectly non-cancelable.
- `121469b100136912a459a122aad8eada70f0a14e` (`script: make host keyup cancelable`) made both host key event types cancelable and added `preventDefault()` coverage. Its exact-SHA review REJECTED two remaining stale cancelability statements in the architecture overview and evidence test summary.
- `28a28a58c6e61e6c2ed828e938c47800dd022253` (`docs: correct keyup cancelability references`) corrected those statements and received exact-SHA GPT-6 Luna High ACCEPT. The reviewer confirmed both documentation files now agree with UI Events that keyup is cancelable and that `preventDefault()` sets `defaultPrevented`; `git show --check` passed.
- Each commit was reviewed against its exact SHA before the next commit. The next handover must record its own exact SHA, review result and checks, and must also record that handover commit's exact SHA and review/check result before another handover commit is made.

### Completed source behavior and evidence

The trusted-fixture realm exposes `KeyboardEvent` directly under `UIEvent`, not under `MouseEvent`. Its constructor covers read-only, realm-local fields for key/code/location, modifier state, repeat and composition, the standard location constants, and `getModifierState()`. Dictionary conversion follows the Web IDL inheritance chain `EventInit` → `UIEventInit` → `EventModifierInit` → `KeyboardEventInit`, with inherited dictionaries first and members read lexicographically within each dictionary. `detail` is converted and `view` accepts only null because Window objects are unsupported. Constructed events stay untrusted and preserve instance identity through `Element.dispatchEvent()`.

Host fixture keydown and keyup are frozen, trusted `KeyboardEvent` instances. Both bubble, compose and are cancelable. The current host task carries a finite semantic key and Shift only; host events use empty `code`, standard `location`, false defaults for other modifiers, repeat and composition. Listener `preventDefault()` sets `defaultPrevented` for both key types. Host task records and routing are unchanged. Physical code/location mapping, other modifier transport, repeat and IME remain unsupported. See [KeyboardEvent evidence](../evidence/javascript-keyboard-events.md).

### Verification and before/after observations

- The new constructor and host-event tests first failed because `KeyboardEvent` was absent. After implementation, focused `acro-script event` tests passed all 46 selected tests on Rust 1.87 and Rust 1.95.
- For the keyup correction, the regression was changed first to expect `cancelable === true` and `defaultPrevented === true`; it failed against the old host event with observed `true,false`, then passed after the dispatcher change.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 after the final source correction. Workspace unit/doc/example tests and strict Clippy passed, including 253 `acro-script`, 191 `acro-browser`, 292 interactive-demo and two native-render example tests. The network-dependent live HTTPS test remains ignored by design.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed with traces matching fixtures. `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The final documentation-only follow-up also passed the focused host-key test, formatting, diff and no-CI checks.
- The Mac was confirmed unlocked. CUA inventory found Acrolium Preview running, but attaching to it timed out at 30 seconds and again at 60 seconds. No native current-head keyboard action, screenshot or accessibility tree was obtained; no native keyboard validation is claimed.
- Host dispatch now creates one frozen JavaScript event per delivered key and stores private fields in the existing realm-local weak maps. No task fields, per-node event fields or benchmark evidence were added. No performance improvement claim is made.
- Full UI Events, Web IDL, CSS Level 3, ECMAScript 2026, cross-platform and production-browser conformance remain incomplete. External-page script execution and actual focus/blur event dispatch remain unsupported.

### Why this handover is being written

The bounded KeyboardEvent slice is implemented, locally verified and exact-SHA reviewed after two corrective commits. The user's broader product-readiness goal remains active. Continue with another material interaction/API slice; do not claim full browser readiness.

### Planned next bounded target — `FocusEvent` constructor

**First inspection:** confirm this handover still matches repository HEAD and worktree; read the current JavaScript runtime architecture, DOM architecture, testing strategy, performance charter and script-focus evidence. Inspect the existing `UIEvent` constructor, same-generation Element wrapper conversion and stale-wrapper tests. Verify the current UI Events `FocusEvent` IDL and Web IDL dictionary algorithm before relying on their inheritance or field order.

**Target and scope:** expose a bounded `FocusEvent` constructor inheriting directly from `UIEvent`, with read-only branded `relatedTarget`. Follow `FocusEventInit : UIEventInit` dictionary conversion after the inherited Event and UI members. Accept `null` and a live same-generation Element wrapper as `relatedTarget`; reject unsupported EventTarget values and stale wrappers. Preserve the existing `detail` conversion and null-only `view` boundary. Constructed events remain untrusted and continue through the existing synchronous synthetic dispatch path.

**Invariants:** preserve `Event`/`UIEvent` behavior, all host focus ownership and acknowledgement semantics, listener bounds, propagation, trust, queue capacity and document-generation checks. FocusEvent construction must not change focus state or trigger activation. Store related target identity in realm-local weak state; do not retain per-node fields or add unbounded storage.

**Evidence:** add test-first coverage for prototype/instanceof/tag and brand checks, defaults, `relatedTarget` null/live/stale/unsupported values, Web IDL inherited getter order and conversion stop behavior, and synthetic dispatch as the same untrusted FocusEvent instance. Run focused `acro-script` tests on Rust 1.87 and Rust 1.95, the full local gate, formatting, diff and no-CI checks. No rendering or native focus claim is needed for this constructor-only slice. Inspect the complete diff, commit one coherent source/evidence change, then get an exact-SHA GPT-6 Luna High review before another commit.

**Non-goals:** trusted host focus/blur/focusin/focusout dispatch, changes to `Element.focus()`/`blur()` or owner handoff, focus options, scrolling, shadow focus, Window/EventTarget expansion, accessibility integration, and full UI Events/Web IDL/HTML focus conformance.

**Stop condition:** complete the bounded constructor with deterministic evidence and exact-SHA review. Before stopping, update and commit this handover with the source SHA, review and checks, before/after observations, remaining verification limits and the next bounded target. Do not push/open a PR; keep hosted CI absent and preserve unrelated worktree entries.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` state.

## Historical handover — 2026-11-02 (superseded: CustomEvent plan)

### Repository state and review ledger

- Branch: `codex/product-readiness-css-js-2026-10-23`. Source commit `29fa67d9fa3bccf3727afaa4f1b20efe0a2af081` (`script: add synthetic Event dispatch`), parent `8b1845c5d542daed8b944f76e6c2c786dbbcdea1`, received exact-SHA GPT-6 Luna High ACCEPT with no actionable findings. The reviewer checked bounded event names/listeners, propagation and cancellation, reentry/reuse, stale wrappers, host compatibility and synthetic default isolation. Its independent `acro-script` suite passed 243 tests, `acro-browser` passed 191 unit tests and integration tests, and exact parent-to-commit diff checks passed.
- The prior source checkpoint `af90034adf5db9a371b23c1fdb0ced159e8241de` (`style: resolve font-relative letter spacing`) remains accepted and is documented in the historical handover immediately below.
- This is a local-only branch with no pull request. Hosted CI is prohibited; `.github/workflows/` must remain absent. The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain unstaged and untouched.

### Completed source checkpoint — synthetic `Event` dispatch

The trusted-fixture runtime now exposes a base `Event` constructor and synchronous `Element.dispatchEvent()` over its bounded capture/target/bubble path. Event flags default to false, listener type names are arbitrary case-sensitive strings capped at 128 UTF-8 bytes, and registrations retain the shared 64-listener-per-document-generation bound. Synthetic dispatch is untrusted, supports cancellation and completed-event reuse, and does not run control, form or navigation defaults. See [synthetic Event evidence](../evidence/javascript-synthetic-event-dispatch.md). This is a bounded DOM API slice, not full DOM/WebIDL, ES2026 or browser conformance.

### Verification and observations

- Four new source tests failed in the test-first run before implementation. After implementation, the focused `event_` selection passed 19 tests and `cargo +1.95.0 test --locked -p acro-script` passed all 243 tests.
- The final serial `./scripts/check-local.sh` run completed workspace all-target checks, workspace unit/doc/example suites, all 292 interactive-demo tests and both native-render example tests without failure output. The terminal exit code was not retained. A direct strict workspace Clippy rerun exited 0. `./scripts/render-smoke.sh`, `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The exact-SHA reviewer independently ran the locked `acro-script` suite (243 passed), the `acro-browser` suite (191 unit tests plus integration tests) and parent-to-commit diff checks. No browser interoperability run, benchmark or performance improvement claim was made.
- The Mac was unlocked. `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` rebuilt and validated the package at source head `29fa67d9fa3bccf3727afaa4f1b20efe0a2af081`; `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned success and app inventory listed Acrolium Preview running. CUA app attachment timed out twice after 30 seconds. An AppleScript accessibility query returned macOS error `-10822`. No screenshot, accessibility tree or pointer/keyboard action was obtained, so native interaction/appearance remain unverified. See [native interaction evidence](../evidence/native-interaction-2026-10-25.md).
- The implementation reuses the current bounded path and storage conventions. It adds no per-node event field or unbounded event-name storage. No allocation or latency benchmark was run.

### Why this is a checkpoint

This bounded JavaScript DOM slice is implemented, locally verified and exact-SHA reviewed. Native window interaction remains unavailable through the desktop bridge. Continue the broad `/goal`; do not claim full CSS 3.0, ES2026 or browser readiness.

### Planned next bounded target — `CustomEvent`

**Target:** add the `CustomEvent` constructor and `detail` property as a small compatible extension of the newly supported `Event` surface, then dispatch it through the existing `Element.dispatchEvent()` path.

**Scope:** implement `new CustomEvent(type, init)` with the existing bounded DOMString conversion and `EventInit` flags, `detail` defaulting to `null`, and a read-only `detail` getter that returns the original JavaScript value. Preserve normal subclass/prototype identity (`CustomEvent.prototype` inherits from `Event.prototype`) and brand checks; keep any private detail storage realm-local. Support primitives and object identity without copying or stringifying. Reuse the existing 128-byte event-name and 64-listener caps and dispatch/default isolation. Update the runtime architecture, testing strategy, roadmap and evidence only for behavior covered by tests.

**Invariants:** custom events remain untrusted and use the same bounded path and listener semantics as base Events; completed events remain reusable, in-progress reentry remains rejected, and synthetic dispatch never triggers host defaults. Do not introduce a per-node cache, per-listener event allocation or unbounded native storage. Do not change host event dispatch, listener ordering, generation ownership, or the runtime interrupt budget.

**Evidence:** add tests first for constructor-required behavior, defaults and all EventInit flags, null/undefined handling, primitive/object `detail` identity, read-only behavior, prototype/`instanceof` relationships, invalid brands, dispatch/cancelation, repeated dispatch, and synthetic activation-default isolation. Run focused `acro-script` and `acro-browser` checks, full local checks, render smoke, formatting, diff and no-CI guards; compare behavior to the base Event path. Inspect the full diff, commit the isolated source slice, then obtain an exact-SHA GPT-6 Luna High review before another commit. No native verification or performance claim is needed for this wrapper-owned contract.

**Non-goals:** `MouseEvent`/`PointerEvent` or other specialized constructors, `Document`/`Window` EventTargets, event-handler attributes, shadow DOM/composed paths, user activation, external-page scripts, full DOM/WebIDL conformance or full ES2026 conformance.

**Stop condition:** complete and exact-SHA review this bounded source slice, then update and commit this handover with its verification/review result and the next bounded target before further implementation. That next handover must also record this handover commit's exact SHA and its review/check result.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` state.

## Historical handover — 2026-11-02 (superseded: synthetic Event dispatch plan)

### Repository state and review ledger

- Branch: `codex/product-readiness-css-js-2026-10-23`. Source commit `af90034adf5db9a371b23c1fdb0ced159e8241de` (`style: resolve font-relative letter spacing`), parent `106439600b60767f67bda85288d8099e239a1f0f`, received exact-SHA GPT-6 Luna High ACCEPT with no actionable findings. The reviewer checked parsing/cascade, final font and root bases, bounds/fallback, layout and interaction geometry, tests, docs, performance claims and scope. It independently passed focused `letter_spacing` tests, render smoke, formatting, no-CI, `git show --check` and parent-to-commit diff checks; it did not run native verification.
- The prior handover correction `106439600b60767f67bda85288d8099e239a1f0f` recorded the rejected evidence gap from `428a5ca5d28604b5365f521d9c348a2b160c2d8c` and received exact GPT-6 Luna High ACCEPT. It requires explicit pointer-to-caret mapping in tracked shaped text and selection source-range geometry across tracked gaps.
- Handover commit `f1f1901ae623023e92925244afdd5e1f65140f9b` was REJECTED by its exact GPT-6 Luna High review: the trace used a 16px root rather than the claimed 20px root, the next scope did not expand the listener type allowlist for arbitrary event names, and the native package run was not bound to the reviewed source SHA. This correction fixes each finding and adds matching next-slice tests.
- Earlier accepted source checkpoints remain recorded below. This is a local-only branch with no pull request. Hosted CI is prohibited; `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain unstaged and untouched.

### Completed source checkpoint — font-relative letter-spacing

The inherited CSS Text Level 3 `letter-spacing` subset now accepts signed standalone `em`/`rem` lengths and bounded `calc()` sums/differences containing absolute, `em` and `rem` terms. Relative values resolve from the declaration element's final font size and the root's final computed font size before inheritance, producing computed pixels bounded to ±4096px. The existing computed `f32` field is reused; percentages and unsupported calculation syntax remain ignored. Shaped/fallback tracking, wrapping, link gaps, pointer-to-caret mapping and selection source geometry are covered. Broader CSS Text/CSS 3.0 conformance remains open; see [letter-spacing evidence](../evidence/css-letter-spacing.md).

### Verification and observations

- Test-first parser/cascade, layout, scene and integration regressions were observed failing before implementation for ignored `1EM`, relative values remaining zero, unchanged wrapped advances/link gaps, and missing shaped caret/selection spacing. `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout -p acro-scene -p acro-interaction letter_spacing -- --nocapture` passed 11 focused tests.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed and the relative `em`, `rem` and mixed `calc()` trace matches the checked-in fixture.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 on the final source tree, including workspace checks, unit/doc/example tests, strict Clippy and local policy gates. All 292 interactive-demo tests and both native-render example tests passed. The live HTTPS test remains ignored by design.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The source commit reviewer independently passed focused tests, render smoke, formatting, no-CI and exact diff checks.
- The Mac was unlocked and `package-preview-macos.sh` rebuilt/validated the package at the preceding source checkpoint `ca264f932f52086cc9c1a4367db8fb5b74feab24`; no native package run was made against `af90034adf5db9a371b23c1fdb0ced159e8241de`. A signed temporary app started with `--verify-interactions`, and direct launch emitted the route/scene/target map. CUA saw the process but app attachment timed out at 30 and 60 seconds; display-name lookup returned `Invalid app`. No screenshot, accessibility tree or native pointer/key action was obtained. See [native interaction evidence](../evidence/native-interaction-2026-10-25.md).
- The render fixture's 12px paragraphs resolve `.5em` to 6px, `.25rem` to 4px from the 16px initial root size, and `calc(.5em + .25rem)` to 10px; the 20px font size is on a containing `div`, not the root. Separately, the integration regression sets the HTML root to 20px and a span to 12px, resolving the same calculation to 11px; shaped width and pointer/selection geometry include that internal gap. No letter-spacing performance benchmark, native pixel capture or browser interoperability run was performed.

### Why this is a checkpoint

The bounded font-relative letter-spacing increment is implemented, fully locally verified, render-smoke checked and exact-SHA reviewed. Native interaction remains unverified because the CUA bridge cannot attach to the launched app. Continue the broad `/goal`; do not claim full CSS 3.0, ES2026 or browser readiness.

### Planned next bounded target — synthetic `Event` and `dispatchEvent()`

**Target:** add a bounded `Event` constructor and synchronous `dispatchEvent()` on existing supported Element wrappers. This advances the Master Plan's staged general event-dispatch target. The current runtime already has bounded generation-scoped listeners and capture/target/bubble dispatch, but [Event evidence](../evidence/javascript-event-is-trusted.md) records that public Event instances and `EventTarget.dispatchEvent()` are absent. The authoritative contract is the [WHATWG DOM Standard EventTarget dispatch algorithm](https://dom.spec.whatwg.org/#dom-eventtarget-dispatchevent) and [event propagation model](https://dom.spec.whatwg.org/#concept-event-dispatch).

**Scope:** support `new Event(type, init)` with the existing DOMString conversion subset, including the empty string; default-false `bubbles`, `cancelable` and `composed` flags; read-only `type`, dispatch metadata and trust; and `Element.dispatchEvent(event)` for the existing element wrapper subset. Preserve the repository's current unpaired-surrogate rejection. Permit arbitrary case-sensitive listener type strings, including the empty string, in `addEventListener()` and `removeEventListener()`; cap each type at 128 UTF-8 bytes before storage and reuse the current per-document-generation 64-listener cap and dispatch path. Honor `bubbles`, cancellation return value, current target and phase cleanup. `Event` instances belong to their QuickJS realm rather than one document generation; validate the dispatch receiver's generation, allow a completed event to be reused on a current element, and reject a stale element wrapper. Update the runtime architecture, testing strategy, event evidence, roadmap and performance notes only to match tested behavior. Reconcile the roadmap's stale synthetic-click claim that reset/submit button defaults throw; current runtime/evidence documents bounded support for those defaults.

**Invariants:** Event private state remains inside its QuickJS realm; listener registrations remain document-generation scoped. Synthetic dispatch always sets `isTrusted` false and never invokes host defaults, control activation, navigation or user activation; a dispatch-in-progress Event cannot be reentered; event names, path length and callback work remain within existing bounds; current host/user-agent event trust/default paths, listener ordering, once/passive/removal semantics and interrupt budget remain unchanged. No new unbounded cache, retained per-node event field or unbounded event-name storage.

**Evidence:** test-first coverage for defaults/explicit flags and DOMString conversion; empty, over-limit and unsupported unpaired-surrogate types; custom event types, empty listener types, case-sensitive separation, removal and shared listener-cap enforcement; capture/target/bubble order; cancelability and dispatch return value; `target`, `currentTarget` and `eventPhase` before/during/after dispatch, with target retained and current target/phase reset after dispatch; listener add/remove/once and duplicate identity; reentrant and repeat dispatch; stale element receiver rejection and completed Event reuse; path bounds; and synthetic `click` dispatch that produces no checkbox/reset/submit/navigation default. Add a browser-task regression if required to prove host defaults remain separate. Run focused locked `acro-script` and `acro-browser` tests, full local checks, render smoke, formatting, diff and no-CI guards. Inspect the full diff and obtain exact-SHA GPT-6 Luna High review before another commit. No native verification or external-browser claim is needed for this worker-owned contract.

**Non-goals:** `CustomEvent`, `MouseEvent`/`PointerEvent` or other specialized constructors, `Document`/`Window` EventTargets, event-handler attributes, shadow DOM/composed paths, user activation, external-page scripts or full DOM/WebIDL conformance.

**Stop condition:** complete this bounded source slice with deterministic green evidence and exact-SHA review, then update and commit this handover with the source/review result and next bounded target before any following implementation commit.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` state.

## Historical handover — 2026-11-02 (superseded: font-relative letter-spacing plan)

### Repository state and review ledger

- Branch: `codex/product-readiness-css-js-2026-10-23`. Source commit `ca264f932f52086cc9c1a4367db8fb5b74feab24` (`style: resolve font-relative word spacing`), parent `f58966542e0e9b787ddcdcdc3da0f573c0c9857d`, received exact-SHA GPT-6 Luna High ACCEPT with no actionable findings. The reviewer checked grammar and bounds, final-font/root-font resolution, computed-pixel inheritance, fallback and importance, collapsed-gap wrapping, inline boundary width, link hit geometry, fixture/trace, docs and performance limits. It independently passed focused style/layout/scene tests, render smoke, formatting, diff checks and the no-CI guard; it did not run the full local gate, native pixel capture or benchmark.
- Handover commit `428a5ca5d28604b5365f521d9c348a2b160c2d8c` (`docs: hand over font-relative word spacing`), parent `ca264f932f52086cc9c1a4367db8fb5b74feab24`, received exact-SHA GPT-6 Luna High REJECT because its planned letter-spacing evidence requested generic interaction-geometry tests while the invariants explicitly included caret and selection geometry. This correction makes direct caret-mapping and selection-geometry tests mandatory.
- Handover commit `f58966542e0e9b787ddcdcdc3da0f573c0c9857d` records the previously accepted relative `tab-size` increment and native text-entry result. Source commit `03a3357ca42a08378d2692d47d23ec4b26f3ddf1` received exact-SHA GPT-6 Luna High ACCEPT. Earlier exact reviews remain in historical handovers below.
- The branch is local-only with no pull request. Hosted CI is prohibited; `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain unstaged and untouched.

### Completed source checkpoint — font-relative word-spacing

The inherited `word-spacing` subset accepts signed standalone `em`/`rem` and bounded `calc()` sums/differences containing absolute lengths, `em` and `rem`, while retaining `normal`, unitless zero and signed absolute lengths/calculations. Relative values resolve from the declaration element's final font size and the document root's final computed font size before descendants inherit the computed pixel value. Resolved values remain within ±4096px; invalid and out-of-range values preserve the existing fallback behavior. The existing computed `f32` field is reused. Collapsed gaps, wrapping, cross-inline pending-gap width and scene hit geometry are covered. Broader whitespace semantics and full CSS Text Level 3 support remain outside this increment; see [word-spacing evidence](../evidence/css-word-spacing.md).

### Verification and observations

- Test-first parser, style, layout and scene regressions failed before implementation for mixed-case 2EM, a relative computed value remaining zero, layout retaining the old bb position, and scene gap width remaining 24px instead of 56px. The new positive/negative spacing, relative wrapping and interactive link-gap regressions pass.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 on the final source tree, covering workspace all-target checks, unit/doc/example tests and strict Clippy; 292 interactive-demo tests and two native-render example tests passed. The network-dependent HTTPS test remains ignored by design. `./scripts/render-smoke.sh`, `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The exact reviewer independently passed focused style/layout/scene tests, render smoke, formatting, diff checks and the no-CI guard. It did not rerun the full local gate.
- After the user confirmed the Mac was unlocked, `package-preview-macos.sh` rebuilt and validated the branch package. A temporary copy received a unique diagnostic bundle identifier and ad-hoc signature. LaunchServices started it with `--verify-interactions`, and direct executable launch emitted the initial route, scene and diagnostic target map. CUA inventory showed the app running, but attachment by bundle ID timed out after 30 seconds and 60 seconds; display-name lookup returned `Invalid app`. No screenshot, accessibility tree or native pointer/key action was obtained. The direct diagnostic process was stopped with Ctrl+C. This is a UI-bridge limitation and provides no native interaction acceptance; details are in [native interaction evidence](../evidence/native-interaction-2026-10-25.md).
- No word-spacing-specific native pixel capture, browser interoperability comparison, runtime benchmark, allocator/RSS measurement or performance improvement claim was made. Full CSS Level 3, ECMAScript 2026, cross-platform behavior, external-page scripts and production-browser readiness remain incomplete.

### Why this is a checkpoint

The bounded relative word-spacing increment is implemented, fully locally verified, render-smoke checked and exact-SHA reviewed. The native app package built and emitted its diagnostic startup trace, but CUA could not attach, so native interaction remains unverified. Continue with another bounded CSS Text gap; do not treat this checkpoint as full CSS, ES2026 or browser readiness.

### Planned next bounded target — font-relative letter-spacing

**Target:** extend the inherited CSS Text Level 3 `letter-spacing` subset with signed standalone `em`/`rem` lengths and bounded `calc()` sums/differences containing absolute, `em` and `rem` lengths. Current relative values are explicitly unsupported in [letter-spacing evidence](../evidence/css-letter-spacing.md). The W3C definition is inherited `normal | <length>` with an absolute-length computed value ([CSS Text Level 3](https://www.w3.org/TR/css-text-3/#letter-spacing-property)).

**Scope:** read `docs/evidence/css-letter-spacing.md`, `docs/architecture/03-render-pipeline.md`, `docs/testing/00-testing-strategy.md` and `docs/performance/00-performance-charter.md`; inspect the `letter-spacing` parser, cascade resolution, shaping and layout paths. Add failing parser, computed-style and shaping/layout regressions first. Resolve `em` from the declaration element's final computed font size and `rem` from the root's final computed font size before inheritance. Update the render fixture/trace and evidence, architecture, performance and roadmap docs only with verified claims.

**Invariants:** preserve `normal`, unitless zero, signed absolute lengths/calculations, inheritance, source order, importance, ±4096px resolved bounds, line-edge suppression, shaping-cache separation, required-cluster behavior, optional-ligature handling and adjusted wrapping/hit/caret/selection geometry. Reject percentages, unsupported operators, nested calculations, malformed syntax and term counts above 20. Reuse the current computed `f32` tracking representation; add no retained per-node state, unbounded cache, per-character allocation or per-frame scratch.

**Evidence:** test-first parser/cascade coverage for mixed/case-insensitive absolute/em/rem values, normal/zero preservation, final-font order, root basis, computed-pixel inheritance, bounds, malformed/overflow fallback and term limits. Shaping/layout/paint/scene tests must confirm changed tracked advances and wrapping, pointer-to-caret mapping within tracked shaped text, and selection geometry/source-range mapping across tracked gaps, with no new line-edge spacing. Update render fixture/trace, run focused style/layout/paint/scene tests, render smoke, the full local gate, formatting, diff checks and no-CI guard. Inspect the full diff and obtain exact-SHA GPT-6 Luna High review before another commit.

**Non-goals:** redesigning typographic character segmentation, RTL inline flow, cursive shaping, writing modes, editable values/placeholders, unrelated CSS Text properties, external-page JavaScript, native keyboard/IME acceptance, pushing or opening a PR, and hosted CI.

**Stop condition:** finish this bounded slice with deterministic green evidence, then update this handover with exact commit/review state before any following implementation commit. Keep the broad product-readiness goal active; make no full CSS, ES2026 or browser-readiness claim.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` state.
- This handover commit cannot record its own hash/review; record those in the next handover update before another implementation commit.

## Historical handover — 2026-11-01 (superseded: calculated border radii)

- Source commit `b499aad43c9719de5b74d48a5846f63ec5feb3ff` (`style: support calculated border radii`), parent `1f5fb830520c252281c16b17aeeee350ed2c6006`, received exact GPT-6 Luna High ACCEPT. The reviewer checked parser bounds/tokenization, final element/root font bases, fallback, layout/hit geometry, docs and fixture wiring; it independently ran two focused style tests, one layout test, render smoke and `git diff --check`.
- Handover commit `1f5fb830520c252281c16b17aeeee350ed2c6006` and source commit `2d2c26b38adc4a35dd4f119008106d473966ea9a` received exact GPT-6 Luna High ACCEPT reviews.
- Handover commit `6ba0ae9061419e793fb4b070e09137a237c985a4`, parent `b499aad43c9719de5b74d48a5846f63ec5feb3ff`, received exact GPT-6 Luna High REJECT because it omitted its own commit/check record and did not specify the following calculation's term/operator bounds. Correction commit `5a5e4ece7ba769d8e53eecb9dc2f4edd1f87466a` recorded the rejection, bounded the next target and received exact GPT-6 Luna High ACCEPT.

## Historical handover — 2026-11-01 (superseded: font-relative border widths)

### Repository state and review ledger

- Branch: `codex/product-readiness-css-js-2026-10-23`; source HEAD before this handover commit: `28637e0705f98386563b8385deabeeede81690ec` (`style: support font-relative border widths`), parent `13fb1a98b6aaf007794ae4d94976943d8eebe000`.
- `28637e0705f98386563b8385deabeeede81690ec` received exact-SHA GPT-6 Luna High ACCEPT with no actionable correctness or scope findings. The reviewer passed `git show --check`, reran focused style/layout tests and render smoke, and confirmed the unrelated worktree state stayed untouched.
- The preceding font-relative spacing source commit `aec18340b63139af09fd53e62deb937dec88f0b8` and handover commit `13fb1a98b6aaf007794ae4d94976943d8eebe000` also received exact-SHA GPT-6 Luna High ACCEPT reviews; earlier exact reviews are recorded below.
- The branch is local-only. Hosted CI is prohibited and `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain unstaged and untouched.

### Completed source checkpoint — font-relative border widths

Standalone ASCII-case-insensitive `em` and `rem` now work in `border-width`, its four physical width longhands, and the width component of `border` and the four physical side shorthands. `em` resolves from the element's final computed font size; `rem` resolves from the document element's computed font size. Existing absolute widths keep the compact four-value candidate; relative shorthand widths expand into four physical candidates and resolve into the existing computed border widths. Negative nonzero widths are rejected, and overflowing declarations preserve an earlier representable value. No computed-style field or per-node cache was added. See [relative border-width evidence](../evidence/css-relative-border-widths.md).

### Verification and observations

- Before implementation, the parser regression showed that `border-top-width: 1EM` was ignored. The updated parser, cascade and layout tests pass. The render fixture resolves the four widths to 10px, 40px, 30px and 80px, producing a 180px by 80px border box and the recorded paint strips.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 for workspace all-target checks, unit/doc/example tests and strict Clippy. The 292 interactive-demo tests and the example tests passed. The network-dependent live HTTPS test remained ignored. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and `scripts/render-smoke.sh` passed.
- The exact-SHA reviewer independently reran 2 focused style tests, 1 layout test and render smoke; all passed. No CSS-native pixel capture, external-browser comparison, parser/style benchmark, allocator/RSS measurement or performance improvement claim was made. The relative shorthands retain three additional side candidates; this cost was not benchmarked.
- In the unlocked Acrolium Preview, a fresh CUA probe clicked and focused the fixture text input, but Command+A plus `typeText("Keyboard probe")` and a printable `pressKey("x")` left its value unchanged. `paste("Committed probe")` did update the value and fixture status. Reload restored the original fixture state. These are synthesized automation observations; physical keyboard delivery and IME commits remain unverified.
- Full CSS Level 3, ECMAScript 2026, cross-platform behavior, external-page scripts and production-browser readiness remain incomplete.

### Why this is a checkpoint

The bounded border-width slice is implemented, locally verified and exact-SHA reviewed. The active product-readiness goal continues. The native text-entry observation is not enough to diagnose a physical-keyboard or IME defect, so the next target remains a deterministic CSS contract with explicit unsupported syntax.

### Planned next bounded target — font-relative border radii

**Target:** add standalone ASCII-case-insensitive `em` and `rem` lengths to the `border-radius` shorthand's horizontal and vertical lists and to all four physical corner-radius longhands. Resolve `em` from the element's final computed font size and `rem` from the document root's computed font size. `border-radius` already supports absolute lengths, percentages, elliptical pairs, CSS-wide values and overlap normalization; its evidence explicitly lists relative units as unsupported ([border-radius evidence](../evidence/css-border-radius.md), [font-relative lengths](https://www.w3.org/TR/css-values-3/#font-relative-lengths)).

**Scope:** `crates/acro-style` parsing and cascade, preserving percentage values for layout-time resolution; deterministic parser/style/layout/paint coverage; a render fixture and trace using the existing smoke harness; and relevant architecture, testing, performance, roadmap and evidence docs. Read the border-radius evidence, style architecture, testing strategy and performance charter before editing.

**Invariants:** preserve absolute lengths, percentages, unitless zero, slash-axis syntax, one-to-four shorthand expansion, one/two-value corner longhands, CSS-wide initial/unset/inherit, cascade ordering and importance, overlap normalization, paint and hit geometry. Relative values must resolve before entering retained computed-style radius values; malformed, negative, non-finite or overflowing declarations remain ignored atomically. Do not add per-node state or per-frame allocation.

**Evidence:** establish failing parser/style or layout regressions first. Cover case-insensitive mixed `em`/`rem`, both axes and all physical corner longhands; root and descendant font bases; final font-size ordering; percentage preservation; shorthand expansion; negative rejection; overflow fallback; source order and importance; and resulting layout, paint and hit geometry. Run focused style/layout/paint tests, render smoke, full `scripts/check-local.sh`, formatting, diff and no-CI checks. Make one source/evidence commit and obtain its exact-SHA GPT-6 Luna High review before another commit.

**Non-goals:** logical corner properties, `calc()`, CSS variables, animation, broader border-radius conformance, external-page style behavior and native pixel/cross-browser claims.

**Stop condition:** complete this slice with deterministic green evidence, inspect the full diff, commit it and obtain exact-SHA review before another commit. Continue the active goal with the next bounded readiness gap; do not claim full CSS, ES2026 or browser readiness.

### PR / CI constraints

- Do not push or create a pull request without explicit human instruction.
- Keep `.github/workflows/` absent.
- Preserve the unrelated `.gitignore`, archive and `reference/` state.

## Historical handover — 2026-10-31 (superseded: border-color reset checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Current head before this handover: `fed68e857819d7625bf4c95b848100e291e12c60` (`style: reset border colors with css-wide keywords`), parent `1df86ce88676a033fe4ae93e27b629977a6dee2d` (`docs: hand over outline css-wide resets`).
- The branch is local-only; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — `border-color: initial|unset`

Exact case-insensitive `initial|unset` values now work on `border-color` and its four physical side-color longhands. The shorthand resets all four colors to `currentColor`; a side longhand resets only its selected color. The resets preserve border widths, styles and geometry. The existing current-color representation is reused without adding retained style fields, caches or layout allocations. See [CSS border shorthand evidence](../evidence/css-border-shorthand.md) and [CSS border box-model evidence](../evidence/css-border-box-model.md).

### Commits and exact reviews

- `fed68e857819d7625bf4c95b848100e291e12c60` (`style: reset border colors with css-wide keywords`) received an exact GPT-6 Luna High review with no actionable findings. The reviewer passed `git show --check` and independently ran the focused offline tests (6 style/parser and 2 paint).
- Prior exact commit reviews and the historical targets remain recorded below.

### Verification actually performed

- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-paint border_color -- --nocapture` passed: 6 style/parser tests and 2 paint tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` completed successfully. Strict Clippy and workspace unit/doc tests passed, including 302 `acro-style`, 78 `acro-paint`, 232 `acro-layout`, 290 interactive-demo and 2 native-render example tests. One live HTTPS test was ignored by design.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` exited 0 and all seven render traces matched. `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and `git show --check fed68e85` passed.
- In unlocked Acrolium Preview on `fixture://local/index.html#picture`, CUA clicks and key actions produced focus/caret feedback, but CUA `typeText` and paste attempts did not visibly insert characters in the text input or textarea; a listbox click/arrow probe also left its visible selection unchanged. The fixture was reloaded afterward. These automation observations do not establish physical macOS IME delivery, which remains unverified.
- No native CSS pixel capture or border-color performance benchmark was run.

### Before/after observations and limits

- Before this target, exact `border-color: initial|unset` values were ignored. They now resolve to `currentColor` on all sides or the selected side while preserving unrelated border fields; deterministic paint coverage confirms rectangular and rounded output without box-size changes.
- Full CSS Level 3, ECMAScript 2026, cross-platform behavior, external-page scripts and production-browser readiness remain incomplete. Broader CSS-wide border values and physical native text input remain outside this evidence.
- No retained state or known material runtime risk was added. Native CSS pixel output and parser/style throughput remain unmeasured.

### Why this is a checkpoint

This bounded CSS-wide border-color reset slice is implemented, covered through parser, cascade and paint tests, locally green and reviewed. Continue the active `/goal`; product readiness remains incomplete.

### Next bounded target — explicit `border-color: inherit`

Support exact case-insensitive `inherit` on the `border-color` shorthand and four physical side-color longhands. CSS Cascading and Inheritance Level 3 defines explicit inheritance as the parent's computed property value, while CSS Backgrounds and Borders Level 3 defines border colors as non-inherited by default with initial `currentColor` ([CSS Cascade `inherit`](https://www.w3.org/TR/css3-cascade/#inherit), [border-color definition](https://www.w3.org/TR/css-backgrounds-3/#border-color)).

**Scope:** `border-color: inherit` copies the parent's four computed border colors; a side-color `inherit` copies only that side's computed color. If the element has no parent element, use the initial `currentColor` value. Do not add `inherit` to `border`, `border-top`, `border-right`, `border-bottom`, `border-left`, `border-width` or `border-style` in this slice.

**Invariants:** existing `initial|unset`, explicit colors, `currentColor`, one-to-four-value expansion and current cascade behavior remain unchanged; inherited colors do not copy the parent's widths/styles or the child's text color; source order and `!important` remain authoritative; no retained per-node field or unbounded scratch is added.

**Acceptance:** parser tests accept exact case-insensitive `inherit` and reject malformed extensions/unsupported properties; style tests verify parent computed colors, parent `currentColor` resolution, selected-side isolation, the root initial-value fallback, field isolation, source order and importance; paint coverage confirms inherited colors reach rectangular and rounded borders without changing geometry. Read the relevant style architecture, testing and performance contracts before editing, run focused tests, the full local gate, render trace smoke, formatting, diff and no-CI checks, and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: background shorthand inherit checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Current head before this handover: `0bfcb876d1c6559087abcb6b3a5ae8874e93d762` (`docs: clarify background shorthand support`), parent `16e63329bb6d3f9712becfd6055a6f6dae2e256c` (`docs: record background inheritance contract`).
- The feature source commit is `2df6d1052299d9a50eb396264be00a2a10c5f4e8` (`style: inherit background color explicitly`), parent `c670ee093772f0a102a078263a5538d7f632e60e`.
- This remains a local-only branch; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — `background-color: inherit`

Case-insensitive `background-color: inherit` now uses the parent's finalized computed background color. Default backgrounds still do not inherit, and the longhand leaves the child’s `background-clip` unchanged. Source order, `!important`, and `currentColor` resolution remain on the existing cascade paths. A stack-local style-pass field carries the parent background; no retained per-node state or layout geometry was added. Parser, cascade, sibling-default, nested-parent and paint tests cover the behavior. See [CSS background shorthand evidence](../evidence/css-background-shorthand.md).

### Commits and exact reviews

- `2df6d1052299d9a50eb396264be00a2a10c5f4e8` (`style: inherit background color explicitly`) had no implementation findings in its exact GPT-6 Luna High review. The reviewer found the render-pipeline architecture document missing the new inheritance contract; `16e63329bb6d3f9712becfd6055a6f6dae2e256c` and `0bfcb876d1c6559087abcb6b3a5ae8874e93d762` record and correct that documentation.
- The exact review of `16e63329bb6d3f9712becfd6055a6f6dae2e256c` found wording that could incorrectly imply CSS grammar rejects `background: inherit`; the next docs commit corrected it to say the value is unsupported in Acrolium's current subset.
- `0bfcb876d1c6559087abcb6b3a5ae8874e93d762` received a fresh exact GPT-6 Luna High review with no findings; `git show --check` passed.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed, including workspace tests/doc tests, strict Clippy, 290 interactive-demo tests, two native-render example tests, formatting and the no-CI guard. One live-network test was ignored by design.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-paint background_color` passed (3 style/parser tests and 1 paint test); the exact source-commit reviewer independently repeated it.
- The first focused build exposed a test-only comparison between owned string wrappers and `&str`; the assertion was changed to borrow the stored strings, then the focused tests and full local gate passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched all render trace fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- Manual native interaction check in Acrolium Preview on `fixture://local/index.html#picture`: dragging across “Image selection” selected the visible text range, and focusing the multiline textarea then pressing Shift+Right extended its visible selection. This confirms pointer and keyboard text selection on the local demo fixture only; it does not establish broad browser input compatibility.
- No native CSS pixel capture or performance benchmark was run for this slice.

### Before/after observations and limits

- Before this work, `background-color: inherit` was ignored. It now copies the parent's computed background on a winning declaration while unstylized siblings remain transparent. The supported background shorthand is unchanged.
- Full CSS Level 3, ECMAScript 2026, cross-platform behavior, external-page scripts and production-browser readiness remain incomplete. `background: inherit` and background layers remain unsupported in the current subset.
- No retained style state or known material runtime risk was added. Native CSS pixel output and parser/style throughput remain unmeasured.

### Why this is a checkpoint

Explicit longhand background inheritance is implemented, covered through paint, locally green and reviewed. Continue the active `/goal`; product readiness remains incomplete.

### Next bounded target — `background: inherit`

Support the CSS-wide `inherit` keyword on the `background` shorthand. Per CSS Cascade Level 3, a CSS-wide value on a shorthand applies to its subproperties; the CSS Backgrounds and Borders Level 3 shorthand includes `background-clip` as well as `background-color` ([cascade shorthand rule](https://www.w3.org/TR/css3-cascade/#inherit), [background shorthand](https://www.w3.org/TR/css-backgrounds-3/#background)). Acrolium should inherit the represented background color and clip from the parent’s finalized computed style. Keep unsupported image/layer subproperties outside this implementation.

**Scope:** `background` parsing and cascade application for one exact case-insensitive `inherit` value, with deterministic style and paint tests. Do not add other background values or CSS-wide keywords in this slice.

**Invariants:** normal `background` colors, `currentColor`, `none`, `initial`, `unset`, and `background-color: inherit` keep their behavior; shorthand `inherit` copies both represented parent fields through normal source order and importance; backgrounds remain non-inherited by default; no new retained per-node storage or cache is added.

**Acceptance:** parser tests accept only exact `background: inherit`; style tests verify parent computed color/clip, default sibling behavior, source order and both `!important` outcomes; paint tests verify the inherited child fill and clip use existing geometry. Run focused tests and the full local gate, render trace smoke, formatting, diff and no-CI checks. Record native/performance limits and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: background-color inherit checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head before this handover: `a7547ee241b395185e5400be9149691b0088ff7e` (`style: support color inherit`), parent `dfdedcdde4718df38dc691d9660c40ac6cf1b395` (`docs: fix CSS color evidence link`).
- The branch remains local-only; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — explicit `color: inherit`

Case-insensitive `color: inherit` uses the parent element's computed color through the existing cascade scratch. It overrides user-agent link blue when it wins, obeys source order and `!important`, and participates in the supported placeholder path. The `ComputedStyle` representation and render geometry remain unchanged. Deterministic style and paint tests cover parser behavior, the cascade, placeholder override priority and text output. Evidence is recorded in [CSS Color 3 colors](../evidence/css-rgb-colors.md).

### Commits and exact reviews

- `63597db39f5e097b42d47cadc7476018edd9b43a` (`docs: hand over currentColor color work`) recorded the preceding `color: currentColor` checkpoint. Its exact GPT-6 Luna High reviewer found one broken evidence link; `dfdedcdde4718df38dc691d9660c40ac6cf1b395` corrects it.
- `dfdedcdde4718df38dc691d9660c40ac6cf1b395` (`docs: fix CSS color evidence link`) received a fresh exact GPT-6 Luna High review with no findings. `git show --check` passed and the reviewer verified the link target is tracked.
- `a7547ee241b395185e5400be9149691b0088ff7e` (`style: support color inherit`) received a fresh exact GPT-6 Luna High review with no actionable findings. The reviewer independently passed `git show --check` and the focused offline tests (4 `acro-style`, 1 `acro-paint`).

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed: strict Clippy, workspace tests/doc tests, 290 interactive-demo tests, two native-render example tests, formatting and the no-CI guard.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-paint color_inherit` passed. After the full gate, a stronger placeholder assertion was tried with an incorrect sparse-override expectation and failed; the test was corrected to assert the engine's intended no-override result when the inherited placeholder color equals the control color, and the focused test passed. Only its diagnostic message changed after the full gate.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched trace fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No native CSS pixel capture or performance benchmark was run. A prior native preview `Command+A` selection responded; a physical `Shift+Arrow`/drag probe was inconclusive.

### Before/after observations and limits

- Before this target, `color: inherit` was ignored. It now inherits the parent's finalized color while remaining in the ordinary cascade; currentColor behavior is unchanged.
- CSS-wide color keywords beyond explicit `inherit` and `currentColor`, full CSS Level 3, ECMAScript 2026, external-page scripts, cross-platform behavior and production-browser readiness remain incomplete.
- No per-node storage or known material runtime risk was added. Native acceptance and parser/style performance remain unmeasured.

### Why this is a checkpoint

The `color: inherit` slice is implemented, tested, locally green and independently reviewed. Continue the active `/goal`; Acrolium is not product-ready yet.

### Next bounded target — `background-color: inherit`

Accept case-insensitive `background-color: inherit` and use the parent's computed background color. Keep background non-inheritance as the default, so only elements with an explicit winning `inherit` declaration receive their parent's color. Use per-element style-pass scratch and the existing computed background field; do not add inheritance to the `background` shorthand in this slice.

**Scope:** `background-color` parsing and cascade resolution, with deterministic style and paint tests. Exclude `background: inherit`, other CSS-wide keywords, new background layers or images, and external-page scripts.

**Invariants:** ordinary background colors, `currentColor`, shorthand resets and source/importance ordering remain unchanged; explicit inherit reads the parent's finalized computed background; sibling backgrounds remain transparent unless styled; no retained per-node state, cache or layout geometry is added.

**Acceptance:** parser tests cover case-insensitive inherit; style tests cover parent inheritance, non-inheriting siblings, source order and both `!important` outcomes; paint tests confirm inherited color reaches the existing box fill. Run focused tests and the full local gate, formatting, diff and no-CI checks. Record native/performance limits and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: currentColor on color checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head before this handover: `4280fc39c2b7c3aa4e89d07e3e8287b9ca579b05` (`style: honor currentColor on color`), parent `0c085a4a4fdf081d36e25ffb880d134179022f67`.
- Local-only branch; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- Unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — `color: currentColor`

Case-insensitive `color: currentColor` follows CSS Color Level 3's special rule and uses the inherited computed text color after the full cascade. It can override a link's user-agent blue, honors source order and importance, and uses the originating control's computed color in the supported placeholder path. Resolution uses per-element stack-local cascade scratch; no retained `ComputedStyle` field, layout geometry or cache was added. The paint regression confirms resolved text color reaches paint output. See [CSS Color 3 color evidence](../evidence/css-rgb-colors.md).

### Commits and exact reviews

- `95f13e0a98f184ac4f70c195e985159983f1f43a` (`test: cover keyboard page text selection`) added host-level keyboard selection coverage; its fresh GPT-6 Luna High review found no findings and passed the focused test and diff check.
- `9c0f8d0eb39aad4abb1cd49f1dec21be7f10c2c5` (`style: support solid background shorthand`) added the bounded shorthand. Its exact review found no implementation findings, passed focused tests and `git show --check`, and identified a stale handover; `6eafa4a06730e37f1e7e5c5cefd9922e944d2756` updated it before the next code commit.
- `6eafa4a06730e37f1e7e5c5cefd9922e944d2756` (`docs: hand over background shorthand work`) received a fresh exact GPT-6 Luna High review with no findings.
- `7bbf4137c50977cf673b2d36f204659e0b55131c` (`style: resolve currentColor backgrounds`) received a fresh exact review with no actionable findings; its focused tests and `git show --check` passed.
- `0c085a4a4fdf081d36e25ffb880d134179022f67` (`docs: hand over currentColor backgrounds`) received a fresh exact review with no findings.
- `4280fc39c2b7c3aa4e89d07e3e8287b9ca579b05` (`style: honor currentColor on color`) received a fresh exact review with no actionable findings. Its reviewer independently passed `git show --check` and the focused tests (10 `acro-style`, 3 `acro-paint`).

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on the final source and documentation state, including workspace tests/doc tests, 290 interactive-demo tests, strict Clippy, formatting and the no-CI guard.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-paint current_color` passed; the exact commit reviewer independently repeated it successfully.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The native preview responded to `Command+A` by selecting rendered page text. A physical `Shift+Arrow`/drag selection probe was inconclusive. No native CSS pixel capture or performance benchmark was run for these style changes.

### Before/after observations and limits

- Before this target, `color: currentColor` was rejected. It now resolves to the inherited color after cascade resolution, including on anchors with a user-agent link color and in the supported placeholder path.
- Other `color` CSS-wide keywords, broader color syntax, and full background layers remain incomplete. Full CSS Level 3, ECMAScript 2026, cross-platform and production-browser readiness are not established. External documents remain script-free.
- No material implementation risk was found by the exact reviewer. Native CSS rendering and physical keyboard acceptance remain unverified; no performance impact is claimed.

### Why this is a checkpoint

The bounded `color: currentColor` behavior is implemented, covered through style and paint, locally green and reviewed. Continue the active `/goal` with the next bounded CSS case below. Product readiness remains incomplete.

### Next bounded target — explicit `color: inherit`

Accept case-insensitive `color: inherit` and use the parent element's computed color, including when the target's user-agent style supplies a different color such as the default link blue. Keep it in the existing ordered cascade so source order and `!important` determine whether it wins. Limit this slice to the inherited `color` property.

**Scope:** `color` declaration parsing, computed-style application and relevant style/paint tests. Exclude `initial`, `unset`, `revert`, other CSS-wide keywords, new color syntax and external-page scripts.

**Invariants:** ordinary specified colors and `color: currentColor` keep their behavior; winning `inherit` uses the parent's finalized computed color and overrides the target's user-agent color; no per-node storage, layout geometry or renderer state is added.

**Acceptance:** parser tests cover case-insensitive `inherit`; cascade tests cover parent inheritance, a link's user-agent color, source order and both `!important` outcomes; style-to-paint coverage confirms the inherited result reaches text output. Run focused tests and the full local gate, formatting, diff and no-CI checks; accurately record native/performance limits; obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: background currentColor checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head before this handover: `7bbf4137c50977cf673b2d36f204659e0b55131c` (`style: resolve currentColor backgrounds`), parent `6eafa4a06730e37f1f7e5c5cefd9922e944d2756`.
- Local-only branch; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- Unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — resolve `currentColor` for backgrounds

`background-color` and the bounded solid-color `background` shorthand now accept case-insensitive `currentColor`. A per-element style-pass scratch value defers resolution until the element's cascade finishes, then uses its computed `color`. The shorthand still resets modeled `background-clip` to `border-box`; source order, longhand overrides and importance remain intact. Background colors do not inherit, while child current colors use inherited text color. Root/body canvas propagation consumes the resolved value. No retained per-node state or layout geometry was added. See [CSS background shorthand evidence](../evidence/css-background-shorthand.md).

### Commits and exact reviews

- `95f13e0a98f184ac4f70c195e985159983f1f43a` (`test: cover keyboard page text selection`) added host-level keyboard text selection coverage. Its fresh GPT-6 Luna High review found no findings and independently passed its focused test and diff check.
- `9c0f8d0eb39aad4abb1cd49f1dec21be7f10c2c5` (`style: support solid background shorthand`) added the bounded shorthand. Its exact reviewer found no implementation findings, passed focused tests and `git show --check`, and found the then-stale handover; commit `6eafa4a06730e37f1f7e5c5cefd9922e944d2756` updated it before the next code commit.
- `6eafa4a06730e37f1f7e5c5cefd9922e944d2756` (`docs: hand over background shorthand work`) received a fresh exact GPT-6 Luna High review with no findings; the reviewer confirmed branch ancestry, evidence, verification limits and the bounded next target.
- `7bbf4137c50977cf673b2d36f204659e0b55131c` (`style: resolve currentColor backgrounds`) received a fresh exact GPT-6 Luna High review with no actionable findings. The reviewer independently passed `git show --check` and the focused current-color tests.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on the final code and documentation state, including workspace tests/doc tests, example tests (290 interactive-demo tests), strict Clippy, formatting and the no-CI guard.
- One earlier full-gate attempt had a timeout in `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint`; that isolated test passed on retry, and the subsequent complete gate passed.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-paint current_color` passed 10 matching tests: eight style and two paint tests. The exact commit reviewer reran the same command successfully.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- The native preview responded to `Command+A` by selecting rendered page text. A physical `Shift+Arrow`/drag selection probe was inconclusive. No native CSS background pixel capture or performance benchmark was run.

### Before/after observations and limits

- Before this follow-on, both supported background properties rejected `currentColor`. They now resolve it after the final element color is known and feed the existing computed-style, canvas and paint paths.
- Background layers/images, gradients, position/size/repeat/origin/attachment, `inherit`/`revert`, and broader color syntax remain outside the subset. Full CSS Level 3, ECMAScript 2026, cross-platform, and production-browser readiness are not established. External documents remain script-free.

### Why this is a checkpoint

The bounded background current-color behavior is implemented, tested through canvas and paint, locally green and reviewed. Continue the active `/goal` with the next CSS Color Level 3 case below. Overall product readiness remains incomplete.

### Next bounded target — `color: currentColor` behaves as inheritance

Accept `currentColor` on the `color` property and apply [CSS Color Level 3's special rule](https://www.w3.org/TR/css-color-3/#currentcolor) that it behaves as `inherit`. Resolve it to the parent element's computed text color even when a user-agent style such as a link color would otherwise set a different initial element color. Preserve normal source order and `!important`; the winning `color: currentColor` declaration must override user-agent color and use the inherited color. Keep parsing case-insensitive and avoid retained per-node storage.

**Scope:** the `color` declaration parser and style cascade, including the existing supported placeholder-color path where applicable. Do not add other CSS-wide keywords, new color syntaxes, or external-page scripts.

**Invariants:** ordinary explicit colors keep existing behavior; `currentColor` on `color` resolves from the inherited parent color rather than the element's UA color; later cascade winners and importance decide the declaration; placeholder color behavior remains isolated; no `ComputedStyle` fields or renderer geometry are added.

**Acceptance:** parser tests cover case-insensitive `currentColor`; cascade tests cover inherited parents, a link's UA color, source order, `!important` and supported placeholder styling; paint or style-to-render coverage confirms the inherited color reaches text output. Focused tests, the full local gate, formatting, diff and no-CI checks pass. Record native/performance limits accurately and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: background shorthand checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head before this handover: `9c0f8d0eb39aad4abb1cd49f1dec21be7f10c2c5` (`style: support solid background shorthand`), parent `95f13e0a98f184ac4f70c195e985159983f1f43a`.
- Local-only branch; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- Unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target completed — solid-color CSS background shorthand

The CSS Backgrounds and Borders Level 3 `background` shorthand now accepts one color supported by the existing color parser, plus `none`, `initial` and `unset`. Supported declarations update the computed background color and reset the modeled `background-clip` value to `border-box`; source order, longhand overrides and `!important` use the existing cascade. Compound and layered values, gradients, `currentColor`, and unsupported components are rejected atomically. The end-to-end paint test confirms a solid shorthand reaches the border-box fill without content-box inset storage. No computed-style field, retained sidecar, cache or layout geometry was added. See [CSS background shorthand evidence](../evidence/css-background-shorthand.md).

### Commits and exact review

- `95f13e0a98f184ac4f70c195e985159983f1f43a` (`test: cover keyboard page text selection`) added host-level keyboard text selection coverage. Its fresh GPT-6 Luna High review found no findings and independently passed its focused test and diff check.
- `9c0f8d0eb39aad4abb1cd49f1dec21be7f10c2c5` (`style: support solid background shorthand`) added the parser, cascade, paint coverage and evidence. Fresh exact GPT-6 Luna High review `/root/review_background_shorthand_9c0f8d0e` found no implementation findings, independently passed `git show --check` and the three focused tests, and identified the stale handover that this commit updates.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed, including workspace checks/tests, doc tests, example tests and strict Clippy.
- The focused offline Rust 1.87.0 background shorthand tests passed: one paint test and two style tests. The exact commit reviewer independently reran them successfully.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. No hosted CI configuration exists.
- The native preview was open and responded to `Command+A` by selecting rendered page text. A physical `Shift+Arrow`/drag selection probe was inconclusive. No native CSS shorthand rendering check, pixel capture, or performance benchmark was run; the feature has deterministic parser, cascade and paint-command coverage.

### Before/after observations and limits

- Before the feature, the `background` declaration was ignored. Afterward, supported solid colors and reset values reach the existing computed background and paint paths, and reset the modeled clip to the border box.
- Background images, gradients, repeat/position/size/origin/attachment components, CSS-wide `inherit`/`revert`, and `currentColor` remain unsupported. Full CSS Level 3, ECMAScript 2026, cross-platform, and production-browser readiness are not established. External documents remain script-free.

### Why this is a checkpoint

The solid-color shorthand is implemented, covered across parsing/cascade/paint, locally green, and reviewed. Continue the active `/goal` with the next bounded CSS target below. Overall product readiness remains incomplete.

### Next bounded target — resolve `currentColor` for backgrounds

Support `currentColor` in `background-color` and the supported solid-color `background` shorthand. Keep the current shorthand subset and reset behavior; resolve the value against each element's final computed `color` after the cascade so declaration order does not change the result. Keep resolution transient to the style pass without adding retained per-node storage. Add parser, cascade/inheritance, importance/order and paint tests; verify the rendered background uses the resolved color, including the existing root/body canvas propagation path where practical.

**Scope:** `acro-style` background-color/shorthand parsing and computed-value resolution, with `acro-paint` coverage for the resulting color. Keep layers, images, gradients, CSS variables, broader `currentColor` semantics and external-page scripts out of scope.

**Invariants:** shorthand still resets modeled clipping to `border-box`; later winning longhands and importance determine the final background; `currentColor` resolves from the final computed element color; background remains non-inherited; invalid compound shorthand values stay atomic; no per-node memory or layout geometry is added.

**Acceptance:** focused parser/style/paint tests cover computed-color resolution, order, inheritance and shorthand reset. The full local gate, formatting, diff and no-CI checks pass. Record benchmark/render/native verification limits accurately. Commit this concern separately and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-31 (superseded: text-selection checkpoint)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head before this handover: `d8d72bd94ad5fa2590d8c469ec23ab46af18e334` (`test: keep zoomed selection outlines visible`), parent `7e31afe2eb46146ba021665257a4a173235fe926`.
- Local-only branch; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- Unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target pursued — preserve text and image selections through reflow

Same-document viewport resize now retags text and image selections into the new scene generation, keeps their semantic node and text offsets, rebuilds selection outlines, and preserves copying. Resizes still cancel pending pointer presses. Page zoom already used the same-document restyle path; deterministic tests now prove that behavior through a real reflow: the selected text changes from one line to multiple lines, and a responsive image narrows at 1.25× zoom. Both tests check that controller selections remain copyable, outlines remain nonempty, and the visible scene outline equals the controller geometry.

### Commits and exact reviews

- `fc2c6271fbbcead397e6bc48c1f644bc972b2d7f` (`docs: hand over two-axis fixed link flow`) recorded the previous checkpoint and received a fresh exact GPT-6 Luna High review before the next commit.
- `b67f8d5109b3609a49f1de6de6c51eb7b90288ef`, `65a9bc7a7cd640943bc1ea5dda98b3025c256295`, `8c9d6de7f942194cd43b820e7d1e0b7e3dfac49f`, `91df36e7c0089bc9f4573bbf414d6d53b51abf9f` and `c89476a262f4cbd44ab75109e56501eacb529a96` added fixed-link page-zoom pointer routing, visible keyboard focus, zoomed focus geometry, keyboard activation, and a derived focus traversal bound. Each exact commit received fresh GPT-6 Luna High review before the next commit.
- `bd94be621828a63cbd0eef618aa9316944e97d5d`, `884afa68c077d76744ab55150ea45138deba281d`, `1136be63b5e230ae784fc2e8e11f2a44839e1678` and `821e8fa0697705c23ffbfa5c165194acf7694369` covered fixed-link behavior, focus retention and press cancellation during resize. The review of `884afa68` found held-Space cancellation coverage missing; `1136be63` added it. Each exact commit was reviewed before the next commit.
- `a2cd7ceb547b1db3e90d5482529447786382df72` (`test: account for scene transform GPU buffers`) corrected the native render smoke capacity formula to count three 16-byte scene transforms. Fresh exact review `/root/review_transform_gpu_smoke_20261031` found no findings.
- `188fc4492859ede7d31ab1c70c8963b6276569e3` (`interaction: preserve selections on viewport resize`), parent `a2cd7ceb547b1db3e90d5482529447786382df72`, preserves same-document text/image selection and retags it through resize. Fresh exact review `/root/review_resize_selection_188fc449` found no actionable findings and confirmed the focused resize tests.
- `5da97ddb9d192a4f366ed33a9740fcf256a04da4` (`test: preserve selections through page zoom`) began zoom selection coverage. Its review `/root/review_zoom_selection_tests_5da97ddb` found that the fixtures did not force reflow and that nonempty-only outline checks could miss stale geometry.
- `c81bac2255ef06165621c5843bf42b61e4c3f58d` (`test: assert page zoom selection reflow`), parent `5da97ddb9d192a4f366ed33a9740fcf256a04da4`, made text and image geometry responsive. Review `/root/review_zoom_reflow_assertions_c81bac22` found the text fixture still needed an explicit line-count assertion.
- `24a676cd61162186df32260887fdf502ed9a8437` (`test: assert wrapped text after page zoom`), parent `c81bac2255ef06165621c5843bf42b61e4c3f58d`, asserted the text starts on one line and wraps after zoom. Review `/root/review_text_wrap_zoom_24a676cd` confirmed wrapping and found that controller geometry also needed to be compared with the visible scene overlay.
- `7e31afe2eb46146ba021665257a4a173235fe926` (`test: match scene with zoomed selections`), parent `24a676cd61162186df32260887fdf502ed9a8437`, added scene/controller outline equality. Review `/root/review_visible_zoom_selection_7e31afe2` asked for explicit nonempty-after-zoom assertions.
- `d8d72bd94ad5fa2590d8c469ec23ab46af18e334` (`test: keep zoomed selection outlines visible`), parent `7e31afe2eb46146ba021665257a4a173235fe926`, added those assertions. Fresh exact review `/root/review_zoom_outline_survival_d8d72bd9` found no findings; the reviewer independently passed both focused tests and `git show --check`.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on the final source tree: 289 interactive-demo tests, workspace tests and doctests, both native-render tests, strict Clippy and formatting.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-platform-macos --example interactive_demo viewport_resize` passed all six matching resize tests.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-platform-macos --example interactive_demo selection_survives_page_zoom` passed both text and image cases.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The native render smoke passed after the smoke-capacity correction in `a2cd7ceb`; it was not rerun after the later interaction-state changes. The packaged preview had passed ad-hoc signature verification earlier in the session.

### Before/after observations and limits

- Before the resize change, text and image selection controllers were cleared on viewport resize. Afterward, node/offset identity, current scene-generation tags, copy output and visible outlines survive; pending gestures remain canceled.
- Page zoom reflow tests now show one-to-many text lines and a narrower responsive image while keeping their selection state and visible overlays current.
- Native preview interaction previously confirmed actual Tab focus and Enter activation of a fixed link. Native physical image-selection persistence across resize was inconclusive and is not claimed. No current-head native pointer selection check was performed.
- This work does not establish CSS Level 3 or ECMAScript 2026 conformance, cross-browser acceptance, or overall product readiness. External documents remain script-free.

### Why this is a checkpoint

The bounded selection-retention slice is implemented, tested and reviewed. Continue the active `/goal`; Acrolium is not ready yet. Stop this slice here so the required handover is current and committed.

### Next bounded target — keyboard selection of rendered page text

Add a host-level regression through `DemoModel::event` that places a caret in rendered page text, extends it with Shift+Arrow input, and copies the selected text through the existing keyboard/clipboard path. Prefer a wrapped or Unicode fixture so the test proves text-position and grapheme-boundary behavior through the application event route, not only the controller API. If the regression exposes a defect, fix only the event routing or selection update needed for this supported page-text path.

**Scope:** the `interactive_demo` page-text selection path with no focused text input or address field. Reuse the existing key event and text selection controller. Keep editing controls, IME, DOM event semantics, accessibility APIs and unrelated CSS parsing out of scope.

**Invariants:** focused text controls and the address field retain their current key handling; Shift extends from the existing anchor without splitting UTF-8 or grapheme clusters; copy returns the selected page text; the scene overlay matches current selection geometry; key selection does not rebuild the document or alter navigation/focus ownership.

**Acceptance:** a deterministic demo test sends pointer caret placement, Shift+Arrow and Copy through the host event path, then checks the selected range, copied text and visible outline. Focused tests, the full local gate, format/diff and no-CI checks pass. Commit the one concern and obtain a fresh exact GPT-6 Luna High review before any next commit.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — 2026-10-30 (superseded)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Implementation head before this handover: `08a8a5844d3ddb994d1c1768a86f7cf1240881de` (`interaction: preserve fixed link across two-axis scroll`), parent `1cfee6190de818c0e1061c7a2d1a1b2130ca3f21`.
- The branch is local-only; no pull request is attached. Hosted CI remains prohibited and `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target pursued and completed — viewport-fixed percentage insets and two-axis pointer flow

The bounded direct-root `position: fixed` block subset accepts finite physical and supported logical percentage insets. Horizontal insets resolve against viewport width and vertical insets against viewport height on each layout. Results outside the finite `f32` range fall back atomically to static flow, including negative underflow. Fixed text can be dragged/copied after both document scroll axes move, and a fixed external link remains in keyboard focus traversal and activates with Enter after page scroll. Intrinsic sizing, nested fixed descendants, arbitrary containing blocks, transforms, containment, sticky positioning and general stacking/`z-index` remain unsupported.

### Commits and exact reviews

- `5c73cb25907ad65043660db8474df6dc18acde64` (`render: add viewport-fixed scene and interaction path`), parent `5831f4b93a116ff3ee471f16692a96cce45fcecc`, added the fixed command/hit section and viewport-coordinate interaction path. Fresh GPT-6 Luna High exact review `/root/review_viewport_fixed_core` found no actionable findings. Native physical input remained unverified.
- `4092640ffa99afc2ce98b6cf36967ffe6ef8e625` (`render: support bounded viewport-fixed blocks`), parent `5c73cb25907ad65043660db8474df6dc18acde64`, added style sanitization, viewport-anchored layout, fixed paint ordering, scene hits, fixture trace and evidence. Fresh GPT-6 Luna High exact review `/root/review_fixed_feature_commit` found no actionable implementation findings; its P2 handover-staleness finding is resolved by this update. That reviewer did not rerun tests.
- `87fe9a08038b006c99b61e52cd04c2522eb12872` (`docs: hand over viewport-fixed support`), parent `4092640ffa99afc2ce98b6cf36967ffe6ef8e625`, recorded the previous checkpoint and percentage-inset target. Fresh GPT-6 Luna High exact review `/root/review_fixed_handover_commit` passed with no findings.
- `01a4680c3e13ef56c3dd9e9f0384388c02349035` (`style: resolve fixed percentage insets`), parent `87fe9a08038b006c99b61e52cd04c2522eb12872`, added percentage parsing/resolution, axis-specific viewport bases, layout fallback tests, render trace/hit coverage, benchmark evidence and docs. Fresh GPT-6 Luna High exact review `/root/review_fixed_percentage_commit_01a4680` found a P2: very large finite negative percentages could cast to `-inf` and produce `InvalidTextMetrics` instead of fallback. The finding was reproduced and corrected in the next commit.
- `1c2e63c169a583b21bacd50c0b0e596dbadbf2fd` (`style: reject negative percentage overflow`), parent `01a4680c3e13ef56c3dd9e9f0384388c02349035`, bounds both ends of the computed `f64` result before `f32` conversion and covers positive overflow and negative underflow in style/layout tests. Fresh GPT-6 Luna High exact review `/root/review_percentage_underflow_fix` found no actionable findings; it independently inspected the diff and ran `git show --check`, but did not rerun tests.
- `53786ef3b353dda92ac528763edd0e25d93d871e` (`docs: hand over percentage inset support`), parent `1c2e63c169a583b21bacd50c0b0e596dbadbf2fd`, recorded the percentage slice and selection/copy target. Fresh GPT-6 Luna High exact review `/root/review_percentage_handover` passed, including ancestry, evidence and next-target scope.
- `03b2ffe4af1fe7d23047541ae93f1301d21b507d` (`interaction: cover fixed text drag selection`), parent `53786ef3b353dda92ac528763edd0e25d93d871e`, extends the fixed-text hit/caret test to drag across text under nonzero vertical document scroll, copy `fixed`, and assert the overlay remains viewport-fixed at y=0. Fresh GPT-6 Luna High exact review `/root/review_fixed_text_drag_commit` passed with no findings; it independently ran the focused test and exact diff check.
- `237fca4317e9d8847c586c007deef7f144827cda` (`interaction: cover horizontal fixed text scroll`), parent `03b2ffe4af1fe7d23047541ae93f1301d21b507d`, extends the same deterministic regression to nonzero horizontal as well as vertical scroll. Fresh GPT-6 Luna High review `/root/review_fixed_horizontal_scroll_commit` confirmed the hit and copy behavior, and suggested asserting the horizontal overlay origin too; that test-coverage note is addressed below.
- `c16f08cea76a9373273eae0f0cb0516d77aab0aa` (`interaction: assert fixed selection viewport origin`), parent `237fca4317e9d8847c586c007deef7f144827cda`, asserts x=0 for both collapsed caret and dragged selection overlays. Fresh GPT-6 Luna High exact review `/root/review_fixed_overlay_origin_assertions` passed and confirmed it closes the prior review's coverage note.
- `ee167d4e3d7d48918377f719176f0b54ad44073f` (`docs: hand over fixed text interaction`), parent `c16f08cea76a9373273eae0f0cb0516d77aab0aa`, recorded the exact reviews/evidence and the keyboard-link target. Fresh GPT-6 Luna High exact review `/root/review_fixed_interaction_handover` passed with no actionable findings.
- `4767781215569fe927e1c75f865fd40ad5ab820a` (`interaction: test scrolled fixed link keyboard flow`), parent `ee167d4e3d7d48918377f719176f0b54ad44073f`, loads a script-free external page with a fixed link and tall content, scrolls by 80px, verifies the link remains at (24,40), sends Tab through host focus traversal and Enter through host activation, and checks the validated `https://example.test/keyboard` request. Fresh GPT-6 Luna High exact review `/root/review_fixed_link_keyboard_flow` passed; the reviewer independently ran the focused test and diff check.
- `814dd6bbe2a7aeb5b315a0c6761519cc7c7b77f5` (`interaction: test fixed link pointer activation`), parent `f4d974e14974c897a9750547055d0e55936264ee`, covers primary pointer press/release on a fixed external link after an 80px scroll using normal window coordinates and asserts the validated `https://example.test/pointer` request. Fresh GPT-6 Luna High exact review `/root/review_fixed_link_pointer_activation_814dd6bb` found no actionable findings and independently passed the focused test and commit checks.
- `d55b21522c1ce20217df23e638f1ea7e88eee6c1` (`interaction: preserve fixed link drag cancellation`), parent `814dd6bbe2a7aeb5b315a0c6761519cc7c7b77f5`, presses a scrolled fixed link, moves outside it, and verifies release neither activates the link nor creates an external load. Fresh GPT-6 Luna High exact review `/root/review_fixed_link_drag_cancel_d55b2152` found no actionable findings and independently passed the focused test and `git show --check`.
- `50b1f7f06be7564573906ff1a7929eea0810c707` (`interaction: prioritize fixed link hits after scroll`), parent `c9813e5bf0dbceeded768db2140604e1334d3416`, places a normal-flow link beneath a direct-root fixed link after an 80px scroll and verifies a normal window-coordinate click activates the fixed link's validated destination. Fresh GPT-6 Luna High exact review `/root/review_fixed_link_overlap_50b1f7f0` found no actionable findings and independently passed the focused test and `git show --check`.
- `08a8a5844d3ddb994d1c1768a86f7cf1240881de` (`interaction: preserve fixed link across two-axis scroll`), parent `1cfee6190de818c0e1061c7a2d1a1b2130ca3f21`, uses 1400px-wide and 1400px-tall in-flow content to scroll both page axes by 80px, then clicks the fixed link through normal window coordinates and checks the validated HTTPS destination. Fresh GPT-6 Luna High exact review `/root/review_fixed_link_two_axis_08a8a584` found no actionable findings and independently passed the focused test and `git show --check`.

### Verification, before/after and limits

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed after the underflow correction and again after the fixed-text overlay assertions: workspace tests/doctests, 76 `acro-interaction` tests, 273 interactive-demo tests, example tests, strict Clippy and formatting completed without failure. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed after the underflow correction and again after the final overlay assertions; render traces matched fixtures. The focused layout regression for axis bases and fallback passed. The final resolver test is included in the passing full gate.
- For `47677812`, the focused `interactive_demo` test passed. The first full-gate attempt found a formatter-only line wrap; `cargo +1.87.0 fmt --all` corrected it, then the final `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with 274 interactive-demo tests, workspace tests/doctests, examples, strict Clippy and formatting. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched all traces; final format, diff and no-CI checks passed.
- For `814dd6bb`, the focused fixed-link pointer test passed. The full local gate passed with 275 interactive-demo tests, and render smoke matched fixtures. Format, diff and no-CI checks passed.
- For `d55b2152`, the focused fixed-link drag-cancellation test passed. The final `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with 276 interactive-demo tests, workspace tests/doctests/examples and strict Clippy. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched fixtures; format, diff and no-CI checks passed.
- For `50b1f7f0`, the focused overlapping-link test passed. The final `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with 277 interactive-demo tests, workspace tests/doctests/examples and strict Clippy. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched fixtures; format, diff and no-CI checks passed.
- For `08a8a584`, the focused two-axis pointer test passed and render smoke matched fixtures. The first full-gate run failed once when the unrelated `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` test timed out waiting for a worker snapshot after the other 277 demo tests passed. That test passed alone, and an unchanged full-gate rerun passed with 278 interactive-demo tests, workspace tests/doctests/examples and strict Clippy. The timing cause is unknown. Format, diff and no-CI checks passed.
- The percentage feature recorded fixed-position benchmark results in `docs/evidence/fixed-positioning.md`; the overflow-only correction did not rerun benchmarks. Before the percentage slice, supported fixed insets were absolute lengths only; afterward, physical/logical percentages resolve with the proper viewport axis and invalid positive or negative extremes fall back to static flow. Existing fixed paint and scene hit traces remain unchanged apart from the planned fixture updates.
- Before the interaction slice, fixed-text coverage asserted only a collapsed caret. Afterward, the test presses at (1,5), drags/releases at (41,5), copies `fixed`, and verifies both caret and selection overlays have viewport origin (0,0) while document scroll is (120,120). The render traces remain unchanged. The controller-level scene is synthetic and page zoom is not part of this regression.
- Before the host-level keyboard test, external-link keyboard coverage used a normal-flow link and directly focused it with the link controller. Afterward, a loaded external document scrolls through `DemoModel::event`; real Tab events reach its fixed link at unchanged viewport geometry and Enter produces the validated navigation request. The page is script-free and no network request is sent.
- The native preview interaction attempt is recorded in [native interaction evidence](../evidence/native-interaction-2026-10-25.md). Packaging and signing succeeded, but LaunchServices returned `kLSServerCommunicationErr (-10822)`; CUA listed the process as running but timed out binding to its window, so no screenshot, accessibility tree or input action was observed. No native pixels or current-head physical pointer/keyboard behavior are claimed.
- This work does not establish CSS 3.0 or ES2026 conformance, cross-browser acceptance, native acceptance, or overall product readiness. External documents remain script-free.

### Why this is a checkpoint

The fixed percentage-inset slice, overflow correction, fixed-text drag/copy evidence, scrolled fixed-link keyboard activation, pointer activation, drag cancellation, topmost overlap routing and two-axis pointer behavior are implemented and reviewed. Continue the active `/goal`; do not mark Acrolium ready. The next bounded target adds non-unit page zoom to fixed-link pointer input.

### Next bounded target — fixed link pointer input with page zoom

Extend the script-free external-link interaction coverage with a direct-root fixed block link and wide/tall in-flow content. Apply 1.5× page zoom through `PlatformEvent::PageZoom`, scroll both page axes through `PlatformEvent::Scroll`, then send primary pointer press/release through the normal demo event path using the fixed link's scaled window-space position. Assert the CSS hit geometry remains at its authored viewport position, both document axes are scrolled, and activation resolves to the expected validated HTTPS URL. If this deterministic test exposes a defect, fix only the smallest zoom, scroll or pointer-routing integration issue that preserves existing link security and cancellation rules.

**Scope:** focus on the `interactive_demo` external-page test harness, page zoom, two-axis page scrolling and fixed-link pointer down/up activation. Use the current in-memory external response helpers and enough width and height for both scroll ranges; do not add network access, scripts or changes to URL validation. Keep keyboard focus, text selection, fixed inset parsing and unrelated controls out of scope.

**Invariants:** fixed link geometry remains in page CSS viewport coordinates; the hit test and rendered fixed transform apply page zoom without applying document scroll; a primary click requires press/release on the same current target and uses the existing validated navigation boundary; external documents remain script-free; flow-link activation, drag cancellation, overlap precedence and history behavior remain unchanged.

**Non-goals:** native OS input/pixel acceptance while LaunchServices remains unavailable, link focus ring redesign, editable fixed controls, arbitrary fixed containing blocks, scripts, cross-origin navigation expansion or broader CSS/ES conformance.

**Acceptance and stop condition:** a deterministic demo test proves the fixed link remains hittable at 1.5× page zoom after both axes scroll, a primary click through scaled window coordinates activates it, and only its expected validated HTTPS request is produced. Focused demo tests, the local gate, render smoke, format/diff and no-CI guard pass. Native attempts are not required unless the launch path becomes viable. Commit this one concern and obtain a fresh exact GPT-6 Luna High review before another commit. Record exact hashes, review and evidence in the next handover.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Keep the unrelated `.gitignore`, archive and `reference/` changes unstaged and out of commits.

## Historical handover — logical inset longhands (superseded)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Current source head: `59b74ee4703ec6e914d5af15a49cbc6118675453` (`style: support logical inset longhands`), parent `bb5b535c612aa5bcda56e4d36e37b026ef5cb9d5`.
- This is a local-only development branch. No pull request is attached. Hosted CI remains prohibited; `.github/workflows/` must remain absent.
- The unrelated `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/` remain untouched and unstaged.

### Target pursued and completed

Added the logical `inset-block`/`inset-inline` one/two-value shorthands and all four logical inset longhands using the existing `auto`, finite absolute-length and spaced absolute-length `calc()` grammar. Under the current horizontal-tb, LTR model, block start/end map to top/bottom and inline start/end map to left/right; omitted shorthand end values repeat their start. Atomic rejection, ordinary source order and `!important` remain intact. The absolute-position fixture exercises these mappings through relative and absolute layout. Its updated trace changes only the stylesheet source line; computed geometry and paint remain unchanged.

### Commits and exact reviews

- `aa091b3330aa44b917e1398dd2c1970faa2335ac` — `style: support logical inset shorthands`, parent `2d07374618c838c0087b702c0b7e89f752330a5b`. Fresh GPT-6 Luna High exact review `/root/review_logical_inset_commit_aa091b33` found no actionable findings. The reviewer confirmed parser limits/atomic rejection, mapping, cascade/importance, absolute side metadata and fixture geometry; focused style tests, render smoke, diff/show checks and no-CI check passed.
- `bb5b535c612aa5bcda56e4d36e37b026ef5cb9d5` — `docs: hand over logical inset longhands`, parent `aa091b3330aa44b917e1398dd2c1970faa2335ac`. Fresh GPT-6 Luna High exact review `/root/review_logical_inset_handover_bb5b535c` found no actionable findings; it verified the recorded head/review, next-target scope, W3C section link, exact docs diff, formatting, no-CI guard and unrelated-worktree exclusions.
- `59b74ee4703ec6e914d5af15a49cbc6118675453` — `style: support logical inset longhands`, parent `bb5b535c612aa5bcda56e4d36e37b026ef5cb9d5`. Fresh GPT-6 Luna High exact review `/root/review_logical_inset_longhands_59b74ee4` found no actionable findings. The reviewer confirmed all four mappings, existing value grammar, cascade/importance, absolute edge metadata, fixture trace and scope docs; focused tests, render smoke, exact diff check and no-CI check passed.

### Verification and limits

- Before the logical shorthand slice, `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style --locked` passed 271 tests; after shorthands it passed 273. Before logical longhands, it passed 273; after longhands, it passed all 275 tests. The `logical_inset_longhands` filter passed both new parser/cascade tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed workspace tests/doctests, all 273 interactive-demo tests, both native-render example tests, strict Clippy, formatting and the no-hosted-CI guard. One live HTTPS test remains intentionally ignored because network access is required.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed. The absolute-position trace changed on one stylesheet-source line only; all 77 other lines, including computed style and geometry, are byte-identical. The source-preserving CSS scan reported balanced input and `lexical_status: OK`; its conservative grammar status was `UNKNOWN`. Rust 1.87 formatting, `git diff --check`, `git show --check` and `./scripts/assert-no-ci.sh` passed.
- Native visual rendering and physical macOS input were not verified for these slices. An earlier authorized demo attempt reported that the desktop was locked and could not be unlocked automatically.
- The positioning feature remains bounded: percentages, `direction`, `writing-mode`, intrinsic/auto sizing, margins, replaced/table targets, static intermediaries, general stacking/`z-index`, fixed/sticky positioning, transforms and inline positioning remain unsupported. This checkpoint does not establish complete CSS, ES2026, native acceptance or product readiness.

### Why this is a checkpoint

The logical shorthand and longhand targets and their exact reviews are complete. Continue the `/goal`; do not mark Acrolium product-ready or complete. The next target adds a bounded viewport-fixed block path so fixed content stays anchored and interactive while the document scrolls.

### Next bounded target — viewport-fixed blocks

Support fixed-size, non-replaced block elements whose parent is the document's `html` or `body` element, anchored to the initial viewport fixed containing block. Reuse the finite absolute-length/`auto` inset subset and require explicit finite width and height. Keep fixed subtrees out of document flow and page scroll extents. CSS Positioned Layout Level 3 defines fixed boxes as viewport-anchored and independent of document scrolling ([specification](https://www.w3.org/TR/css-position-3/)).

Plan two independently reviewed implementation commits. First add a dedicated fixed-content command section and hit-test range, separate from the browser-chrome viewport overlay. Give fixed paint and fixed text-selection rectangles the page-zoom transform with page scroll set to zero; draw fixed content after page content, both page and fixed selection overlays above their content, and browser chrome last. Preserve fixed-versus-page coordinate metadata through selection construction and make every scene hit-test path use viewport coordinates for the fixed range. Preserve the existing chrome overlay limits. Then connect `position: fixed` style resolution and viewport-based layout to that render path, excluding fixed geometry from flow and scroll extents while retaining its paint and interaction order.

Before implementation, inspect style sanitization and absolute inset sidecars, layout containing-block traversal, retained scene scroll transforms, clip/hit-coordinate mapping, the current absolute fixture and native-render evidence. Reuse the current page paint commands, image/text resources and clip contexts in the fixed range; keep fixed geometry within the viewport scissor. Do not claim support for fixed-subtree opacity groups, nested block scrollports, transforms/containment, nested fixed descendants, percentages, intrinsic sizing, sticky positioning or general stacking/`z-index`. Add deterministic tests for range validation/order, zoom-centered transforms, fixed and page hit targets under nonzero scroll, fixed text selection and caret transforms, root viewport anchoring, flow/scroll-range exclusion, clipping, resize/zoom invalidation and paint/hit order. Capture and compare a render trace or native frame when available; explain every non-source geometry change. Run focused crate tests, the full local gate, render/native smoke when available, format/diff checks and the no-CI guard.

### Invariants and recommended first actions

- Preserve absolute-position containing-block and padding-edge coordinates; keep viewport-fixed geometry finite and independent from page scrolling.
- Keep both absolute and fixed subtrees out of parent normal flow and flex allocation; absolute content may extend supported scroll ranges while fixed content must not.
- Keep paint order, scene hit order, clipping, selection rectangles, visible extents and scroll ranges consistent across the dedicated fixed-content and browser-chrome layers.
- Keep fixed painting and hit regions in the same viewport coordinate space across scroll, resize and zoom; reject or fall back atomically for unsupported tree shapes.
- Keep external documents script-free and do not add network behavior. Native acceptance requires an unlocked desktop.
- Review every exact commit with a fresh GPT-6 Luna High sub-agent before creating the next commit. Fix findings in their own commits, each with its own fresh exact review.
- At the next handover, record this handover commit's exact hash/review/check result and all intervening implementation evidence.

### PR / CI constraints

- Do not push or create a pull request without explicit authorization.
- Keep `.github/workflows/` absent.
- Leave the unrelated `.gitignore` addition, untracked archive and `reference/` directory untouched and unstaged.


## Historical checkpoint — before reset-button work (superseded)

- Branch: `codex/product-readiness-css-js-2026-10-23`. Current source head is `7b3f1a584fa3244e9e8dcfd0ca25fafc89128363`; the preceding indeterminate commit `468753f905d02471f887af65ef18ed1390309a1d` is historical, based on radio commit `203606cec17c5ca15be55c39b4ab8929f0c00f34`. The parent radio commit had a clean fresh exact GPT-6 Luna High review `/root/review_203606c` against `82aeafcb4767d28184c3be896c426eb1d05d6b7d`.
- Fresh exact review `/root/review_indeterminate_468753f` of `468753f905d02471f887af65ef18ed1390309a1d` found one P1 at `crates/acro-dom/src/lib.rs:4001`: checkbox pre-activation accepted radio inputs, so host radio clicks ran both pre-activation paths, potentially clearing radio indeterminateness and canceling an already-selected radio to unchecked. The reviewer ran all focused DOM, script and browser package tests plus the exact diff check; these passed but did not cover the host already-selected-radio case.
- Correction commit `afdc5a5a569429c385367b52cbf2151530f2e877` (`dom: keep radio clicks out of checkbox activation`), parent `468753f905d02471f887af65ef18ed1390309a1d`, restores checkbox-only gating and adds DOM and host-runner regressions for the P1. Fresh exact GPT-6 Luna High review `/root/review_afdc5a5` found no actionable P0–P3 issues. The reviewer passed the exact diff check, focused regressions, all 135 `acro-dom` tests, and all 183 `acro-browser` unit tests plus its integration suite.
- Both focused regressions and the final full local gate passed on the radio-click correction tree. The selector-API feature and its documentation correction also passed their recorded full gate/review sequence. The latest full gate and render smoke passed after the author-style feature below.
- Handover commit `c5382cbba6182dcd3ba6eda579e0470bf775eb7f` (`docs: record indeterminate correction review`), parent `afdc5a5a569429c385367b52cbf2151530f2e877`, received fresh exact review `/root/review_c5382cbb`. The reviewer passed `git diff --check` and found one P2: the handover omitted this documentation commit's own commit/review record. This follow-up records that finding and review; no code tests were run because the reviewed change is documentation-only.
- Handover follow-up commit `c7340aba446cf15373802d7d68b3256d052e0209` (`docs: record handover review correction`), parent `c5382cbba6182dcd3ba6eda579e0470bf775eb7f`, records the prior handover review finding. Fresh exact GPT-6 Luna High review `/root/review_c7340aba` found no actionable findings; `git diff --check` and `git show --check` passed.
- Selector-API feature commit `37e6e8b5109d964cb3e353af4c90553027de4bce` (`dom: add indeterminate selector matching`), parent `c7340aba446cf15373802d7d68b3256d052e0209`, adds live trusted-fixture `:indeterminate` matching for indeterminate checkboxes, unchecked radios whose group has no checked member, and `<progress>` without a `value` attribute. It covers all six DOM selector APIs, `:not()`, live state and static query results; indeterminate checkboxes also stop matching `:checked`. Focused DOM/script tests and the full local gate passed. Fresh exact review `/root/review_37e6e8b5` found one P2: runtime and selector evidence docs still described this matching as unsupported. The reviewer passed both focused tests and exact diff checks. Documentation correction `a635d7d8f2f756a1e9090c83e57b1d91a876c68` updates the selector/runtime architecture and evidence; its clean exact review is recorded below. This handover records the feature/correction commits and their review history.
- Documentation correction commit `a635d7d8f2f756a1e9090c83e57b1d91a876c68` (`docs: clarify indeterminate selector support`), parent `37e6e8b5109d964cb3e353af4c90553027de4bce`, updates the architecture and evidence docs, adds `docs/evidence/indeterminate-selectors.md`, and records the feature review finding. Fresh exact GPT-6 Luna High review `/root/review_a635d7d8` found no actionable issues, verified the standards links and local Markdown destinations, and passed `git diff --check` and `git show --check`. Documentation checks `./scripts/assert-no-ci.sh` and `cargo fmt --all -- --check` passed. No tests were rerun because this commit changes documentation only.
- Handover commit `fdd8f453b1fba8a74b6405c3e17cf43b9124e451` (`docs: record selector correction review`), parent `a635d7d8f2f756a1e9090c83e57b1d91a876c68`, records the reviewed documentation correction and the next stylesheet target. Fresh exact GPT-6 Luna High review `/root/review_fdd8f453` found one P2: it omitted its own commit/review/check record or a current-HEAD label. The reviewer independently passed `git diff --check`, `git show --check`, `./scripts/assert-no-ci.sh` and `cargo fmt --all -- --check`, confirmed `.github/workflows/` is absent, and ran no tests. The next handover records the finding and review outcome; at this checkpoint no product code had changed since the selector documentation correction.
- Handover follow-up `681dad308066e4769f8b25d8b14d401046f69c12` (`docs: record selector handover review finding`), parent `fdd8f453b1fba8a74b6405c3e17cf43b9124e451`, records that P2 and the prior handover review. Fresh exact GPT-6 Luna High review `/root/review_681dad30` found no actionable findings and passed diff/show checks, formatting, the no-CI guard and `.github/workflows/` absence. No tests were run for this documentation-only commit.
- CSS author-style commit `c06a81790fbc3257509ed8532f08dc10e9068752` (`style: match indeterminate controls`), parent `681dad308066e4769f8b25d8b14d401046f69c12`, adds `:indeterminate` to the stylesheet selector parser and matcher; keeps indeterminate checkboxes out of `:checked`; covers live checkbox, radio-group and `<progress>` state, specificity, case-insensitive parsing and `:not()`; and proves a changed label color reaches `DrawText`. It adds a focused style benchmark and evidence. Fresh exact GPT-6 Luna High review `/root/review_c06a8179` found no actionable P0–P3 findings and passed the three focused style/parser/render tests, formatting, no-CI guard and commit check.
- Handover commit `c7805e5c1c0e2681d8532d46cc3054d2d47d2c81` (`docs: record indeterminate style review`), parent `c06a81790fbc3257509ed8532f08dc10e9068752`, received fresh exact GPT-6 Luna High review `/root/review_c7805e5c`. It found one P2: its next target incorrectly proposed HTTPS navigation already implemented in `interactive_demo.rs` (`submit_address`, typed `ExternalLoadAction::Submit`, asynchronous loader, stale-completion handling and Back-to-fixture restoration). The review passed `git show --check`, parent-to-commit diff checks, formatting, the no-CI guard and `.github/workflows/` absence. This handover corrects the target and marks that navigation slice complete.
- Handover correction commit `98300611aca0b1429ee747e01c3a482c3c040174` (`docs: correct navigation handover target`), parent `c7805e5c1c0e2681d8532d46cc3054d2d47d2c81`, records the completed HTTPS navigation slice. Fresh exact GPT-6 Luna High review `/root/review_98300611` found no actionable P0–P3 findings, passed exact diff/show checks, formatting and the no-CI guard, and verified `.github/workflows/` is absent.
- Handover commit `679ab645` (`docs: record explicit button click review`), parent `266726e2`, records the reviewed button click slice. Fresh exact GPT-6 Luna High review `/root/review_handover_679ab645` found no actionable P0–P3 findings and passed exact diff/show checks, formatting and the no-CI guard; `.github/workflows/` is absent.
- Handover correction `2a5c0caf` (`docs: preserve input popover click defaults`), parent `679ab645`, records that input-button popover target/action attributes remain outside the synthetic-click subset. Fresh exact GPT-6 Luna High review `/root/review_handover_2a5c0caf` found no actionable P0–P3 findings and passed exact diff/show checks, formatting, the no-CI guard and the absence of `.github/workflows/`.
- Handover commit `7469dfae` (`docs: record input button click review`), parent `7b3f1a58`, records the input-button feature and its exact review. Fresh exact GPT-6 Luna High review `/root/review_handover_7469dfae` verified its recorded feature history, checks and next target, and passed exact diff/show checks, formatting, the no-CI guard and `.github/workflows/` absence. It found one P2 because the text described that completed commit as pending; this follow-up corrects the status.
- **Completed bounded target — explicit button click:** feature commit `266726e2` (`script: dispatch clicks for explicit buttons`), parent `98300611aca0b1429ee747e01c3a482c3c040174`, allows trusted-fixture `HTMLElement.click()` to dispatch the existing untrusted synthetic click for enabled `<button type="button">` elements without command or popover action attributes. Tests cover event metadata/order, cancellation, same-element reentry, disabled-fieldset early return, and rejection of submit/reset/command/popover buttons without form side effects. Runtime/evidence/roadmap/testing/performance docs describe the subset and dynamic-attribute mutation limit. Fresh exact GPT-6 Luna High review `/root/review_click_button_266726e2` found no actionable findings. It passed the 222-test `acro-script` suite, diff/show checks, formatting and the no-CI guard. The author full local gate had also passed on this source tree before commit.
- **Completed bounded target — input button click:** commit `7b3f1a584fa3244e9e8dcfd0ca25fafc89128363` and exact review `/root/review_input_button_7b3f1a58` are recorded above. The source tree and required handover are current; this section’s detailed verification list is the feature-tree gate evidence above.
- **Verification:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-script` passed all 223 unit tests. The first full-local-gate attempt hit the existing timing-sensitive `demo::tests::listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` worker-snapshot timeout (267/268 interactive-demo tests passed); the exact test passed in isolation, and the complete rerun `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed workspace tests, doctests/examples, strict Clippy, formatting and no-hosted-CI policy. The rerun included 268 interactive-demo tests, 50 macOS platform tests (one live HTTPS test ignored for requiring network access) and both native-render example tests. `git diff --check`, `cargo fmt --all -- --check` and the no-CI guard passed before this handover edit and must be repeated afterward. Rendering was unchanged, so render smoke was not run.
- **Before/after and limits:** explicit input-button state clicks formerly threw `NotSupportedError`; they now dispatch one frozen, untrusted generic click with synthetic pointer defaults and no form or popover default. Existing checkbox/radio activation remains unchanged. Other input activation states still throw, and listeners that change type or action attributes during dispatch may require an unsupported default. Physical native pointer/keyboard interaction, browser interoperability and accessibility behavior remain unverified.
- **Next bounded target:** extend script-initiated `HTMLElement.click()` to run the bounded form-reset default for `button` and `input` reset buttons. Preserve disabled-control early return, same-element reentry suppression and the untrusted click event before defaults; a canceled click must skip reset, and cancellation of the subsequent reset event must skip resetting controls. Reuse the existing bounded form-reset algorithm, avoid submission/constraint validation, and preserve the current checkbox/radio path. Before editing, verify reset-event trust and activation order against the [HTML button activation behavior](https://html.spec.whatwg.org/multipage/form-elements.html#the-button-element), [HTML input reset state](https://html.spec.whatwg.org/multipage/input.html#reset-button-state-(type=reset)) and [HTML form reset algorithm](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#resetting-a-form); inspect `form.reset()`'s current event path and preserve or correct it according to that evidence. Add deterministic coverage for the supported reset states, form ownership, click cancellation, reset cancellation, absence of input/change/submit events and mutation/unsupported-action boundaries. Update focused evidence/runtime/testing/roadmap docs; run focused script tests, the full local gate, formatting, diff checks and no-CI guard. Rendering is not expected to change. The native interaction probe was retried after the user authorized application runs; CUA again reported the Mac locked, so no physical input was observed.
- **Native-interaction evidence and limits:** application runs are authorized. The most recent CUA app-inventory attempts reported that macOS was locked and automatic unlock failed; no native app interaction was observed. The user was asked to unlock manually. Continue source-level work independently, and retry the native interaction smoke once the desktop is available. Do not report deterministic tests as physical-device acceptance.
- **Invariants and limits:** HTTPS main-document loading already runs off the UI thread, is request/generation checked, and keeps fetched pages script-free. Preserve those boundaries and the existing resource/history limits. Hosted CI remains prohibited; keep `.github/workflows/` absent. The branch is local; do not push or create a PR without explicit authorization.
- The branch remains local. Do not push or create a pull request without explicit authorization. Keep `.github/workflows/` absent. No current pull request is attached to this branch.
- The unrelated `.gitignore` addition, untracked `latest_code_20261030a.zip`, and untracked `reference/` directory remain untouched and must stay out of commits.
- Review every exact commit with a fresh GPT-6 Luna High sub-agent before creating the next commit. Correct actionable findings in a separate commit and review that correction before continuing.

## Completed bounded target — script-requested focus in the trusted fixture

Trusted-fixture Element wrappers expose zero-argument `focus()` and `blur()`. Calls update worker-local focus state synchronously, so same-task `document.activeElement` and `:focus` reads observe the requested target; the UI changes native interaction focus only after generation-scoped candidate validation and owner acknowledgement. The bounded worker handoff coalesces at task checkpoints, rejects stale and duplicate acknowledgements, honors newer native focus revisions, and wakes on owner drain or shutdown. Supported default-type text inputs join the programmatically focusable targets.

The first feature commit received findings for stale acknowledgement state and omitted-input-type handling; the separate correction fixes both and received a clean exact review. Tests cover same-task focus/blur state, worker acknowledgement ordering and shutdown, and rendered owner validation. The full local gate passed on the corrected tree. This remains a trusted-fixture subset: focus/blur events, options, scroll-to-view, shadow focus, accessibility integration and full HTML focus behavior are unsupported. The public `PageWorkerDispatchResult` gained a `focus_request` field before 1.0; downstream exhaustive struct literals may need a source update.

## Completed bounded target — trusted-fixture `Event.isTrusted`

The trusted-fixture dispatcher's frozen event records now expose `isTrusted`. Current host/user-agent click, double-click, keyboard, pointer, text-edit and form-reset paths explicitly set it to `true`; the dispatcher's internal default is `false`, so a future synthetic path must opt into untrusted behavior. The evidence, architecture and testing notes are in `docs/evidence/javascript-event-is-trusted.md`, `docs/architecture/05-javascript-runtime.md`, and `docs/testing/00-testing-strategy.md`.

The focused click-listener and click/double-click metadata tests each passed. The complete local gate passed on the final slice after one initial transient timeout; details are recorded above. Those tests verify the fixture host-dispatch contract only. The separate generic-element click slice is described below; full `HTMLElement.click()` activation, user activation, physical input evidence and browser interoperability remain unsupported.

## Completed bounded target — script-initiated generic-element click dispatch

The wrapper dispatches one synchronous, untrusted synthetic click on generic elements with no modeled activation behavior. It applies the disabled-form-control early return and same-element click-in-progress guard, uses the specified synthetic pointer defaults, and does not synthesize pointerdown/up/move. Known activation targets throw `NotSupportedError` before dispatch so their defaults are not silently omitted. This remains a constrained fixture subset, not complete `HTMLElement.click()` compatibility. See `docs/evidence/javascript-element-click.md`.

Three focused `acro-script` tests pass. The first focused run exposed a dispatcher cleanup scope bug (`failed` was declared inside the `try` block while `finally` read it); the variable now lives in the dispatcher's outer scope. The full local gate passed as recorded above. No render smoke is needed because this change does not affect rendering.

## Completed prerequisite — checkbox cancellation after type mutation

`Document::cancel_checkbox_activation` now applies the HTML canceled-activation branch for the input's current type. A current checkbox restores the captured pre-activation checkedness, a current radio is unchecked because checkbox pre-activation captured no prior radio-group member, and other current types receive no checkedness rollback. Type changes away and back to checkbox still restore the original value. Radio rollback reuses the checkedness mutation/revision path and its existing exhaustion fallback.

Before this change, the token rejected every non-checkbox current type, leaving canceled checkbox→radio activation with the wrong checkedness. Three focused DOM regressions now cover checkbox→text, type-away-and-back, checkbox→radio, and revision exhaustion. Fresh exact review of `6dfd6de406384805fa7ed849f1f12b4c969ae78c` found no actionable findings.

**Verification:** `CARGO_NET_OFFLINE=true cargo test -p acro-dom canceled_checkbox_activation` passed three matching tests, and `CARGO_NET_OFFLINE=true cargo test -p acro-dom canceled_checkbox_to_radio` passed the revision-exhaustion regression. `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed workspace checks/tests and doctests, 268 interactive-demo tests, both native-render example tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The full `acro-dom` suite reported 127 passed. No renderer smoke or native-input check was needed for this DOM-only behavior.

## Completed bounded target — synchronous checkbox activation for script clicks

The [HTML checkbox activation algorithm](https://html.spec.whatwg.org/multipage/input.html#checkbox-state-(type=checkbox)) toggles checkedness before click listeners, applies canceled activation based on the input's current type, and, if the checkbox is connected when activation runs, fires bubbling/composed `input` followed by bubbling `change`. It also clears indeterminate state before dispatch and restores it on cancellation; that state was outside this checkedness-only slice and is implemented in the later target below. HTML fires generated events as user-agent events, so their default `isTrusted` is true; the DOM's legacy `click()` exception makes only the synthetic click untrusted ([DOM event trust and firing](https://dom.spec.whatwg.org/#dom-event-istrusted)). `Document::pre_activate_checkbox` and `cancel_checkbox_activation` now provide revision-aware checkedness state for this path; `PageTaskRunner` already uses them around host-dispatched clicks. Extend synchronous script `click()` only for the modeled checkedness portion of checkbox inputs. Keep radio activation, submit/reset defaults, label forwarding, navigation and other activation behaviors rejected until each has its own complete contract.

**Result:** this commit adds synchronous checkbox activation to trusted-fixture `Element.click()`. Click listeners observe pre-activated checkedness. Cancellation applies the input's current-type rollback rule; an uncanceled connected checkbox or radio after click dispatch receives trusted `input`, then trusted `change`. The click remains untrusted. Connectivity is checked once after click listeners, preserving `change` after target removal by an `input` listener. Disabled and same-element reentrancy guards remain in effect. Click interruption restores pre-activation checkedness; interruption during automatic events propagates without rolling back an uncanceled activation.

**Non-goals for this commit:** direct radio activation and group rollback, checkbox `indeterminate` state (added in the later target below), focus changes, user activation, label forwarding, submit/reset/navigation, pointer phases, general `Event`/`PointerEvent` instances, external-page scripts and changes to host pointer/keyboard paths.

**Evidence:** deterministic `acro-script` tests cover pre-activation visibility, cancellation rollback, absence of automatic events on cancellation, trusted input/change metadata and order, disconnection/removal/reconnection timing, type changes during click listeners, listener exceptions, reentry and interrupted dispatch. Focused checkbox tests passed (7), the disabled-control boundary test passed (1), and `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` exited 0, including the workspace, examples, strict Clippy, formatting and no-hosted-CI guard. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` also passed. No render smoke, native GUI/input or cross-browser run was performed for this runtime-only change. Fresh exact review `/root/review_82aeafc` against parent `6dfd6de406384805fa7ed849f1f12b4c969ae78c` found no actionable findings before the next target began.

**Stop condition:** this commit implemented and verified its checkedness-only subset. The later indeterminateness target below completes that state and its activation rollback; other checkbox activation behaviors remain bounded as listed here.

## Completed bounded target — synchronous radio activation for script clicks

Trusted-fixture `Element.click()` now activates direct radio inputs through the document's `RadioActivation` token. Click listeners observe the target selected and its previous group member unchecked. Canceled activation follows the input's current type: radios restore the captured member only while it remains in the current group (otherwise the target is cleared), checkboxes restore target checkedness from before radio pre-activation, and other types receive no checkedness rollback. An uncanceled connected current checkbox or radio emits trusted `input` then trusted `change`; disconnected targets emit neither. Click interruption restores radio-group selection, listener exceptions do not cancel activation, and disabled controls return before dispatch.

**Evidence:** `CARGO_NET_OFFLINE=true cargo test -p acro-dom` passed all 129 tests. The prior full `acro-script` package run passed 216 tests; the final group-mutation regression and expanded disabled-radio boundary passed individually. The subsequent full workspace test/doctest phase passed with all radio changes present. Focused coverage includes radio pre-activation and event metadata/order, current-type rollback, name/group mutation, disabled and disconnected targets, current-checkbox defaults, listener exceptions and interruption. `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` advanced through formatting, the workspace all-target check, workspace tests/doctests and example tests into final strict Clippy. The same strict command, `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -- -D warnings`, then exited 0. The no-hosted-CI assertion ran at the start of the full gate. No renderer smoke, native GUI, physical-input or cross-browser verification was performed for this runtime-only slice. Fresh exact GPT-6 Luna High review `/root/review_203606c` of `203606cec17c5ca15be55c39b4ab8929f0c00f34` against `82aeafcb4767d28184c3be896c426eb1d05d6b7d` found no actionable P0–P3 findings. It reran the DOM and script radio tests, the disabled-control boundary test, and `git diff --check`; all passed before this following slice began.

## Completed bounded target — checkbox `indeterminate` state and activation rollback

`input.indeterminate` is now a document-owned boolean on every HTML input, independent of type and checkedness. False reads and writes do not allocate; true values use a lazy one-bit-per-node sidecar capped at 8 KiB for the 65,536-node document maximum. Sidecar length/capacity is included in `DomMemoryStats`, and cloned documents own independent copies. Effective property writes advance one mutation revision.

Checkbox pre-activation now toggles checkedness and clears indeterminateness under one revision before listeners run. Canceled activation restores both values when the input's current type is checkbox; current-type radio cancellation follows the radio rule. Radio pre-activation leaves indeterminateness untouched, while a canceled radio activation whose target changes to checkbox restores the captured value. Form reset preserves indeterminateness. The shared document token serves host pointer/keyboard activation and script `.click()`.

**Feature-commit verification:** DOM tests `input_indeterminate_state_is_lazy_bounded_revisioned_and_snapshot_owned`, `checkbox_activation_clears_and_canceled_activation_restores_indeterminateness`, `canceled_checkable_activation_restores_indeterminateness_by_current_type`, `checkbox_activation_and_rollback_keep_both_states_atomic_at_revision_limit` and `form_reset_preserves_input_indeterminateness` passed; the complete `acro-dom` suite passed 134 tests. Script tests for property conversion, canceled restoration and uncanceled clearing passed (3 focused); all 220 `acro-script` tests passed. The browser host checkbox test passed, and the original browser package passed 182 unit plus 37 integration tests. The original feature tree's full local gate passed workspace tests/doctests, 268 interactive-demo tests, both native-render example tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-dom -p acro-script -p acro-browser --locked --quiet` also passed those DOM/script/browser package tests. Review found the host radio edge case below.

**P1 correction verification:** `CARGO_NET_OFFLINE=true cargo test -p acro-dom checkbox_pre_activation_ignores_checked_radio_state --quiet` and `CARGO_NET_OFFLINE=true cargo test -p acro-browser canceled_click_on_selected_radio_preserves_indeterminateness --quiet` both passed. The correction's final `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed all workspace checks/tests/doctests, 183 browser unit tests, all 37 browser integration tests, 268 interactive-demo tests, both native-render example tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. Fresh exact review `/root/review_afdc5a5` found no actionable P0–P3 findings and independently passed the exact diff check, focused regressions, all 135 `acro-dom` tests and all 183 `acro-browser` unit tests plus integration tests.

**Before/after and limits:** before the checkbox-state work, indeterminateness was not represented and host/script checkbox activation could not clear or restore it. It is now observable and revisioned across host and script paths. DOM selectors and author stylesheets match live `:indeterminate` state, with a render test proving authored text color reaches paint. The full local gate and render smoke passed. Native checkbox appearance, accessibility behavior, physical input and cross-browser conformance remain unverified. The first full-gate run found two Clippy size warnings in snapshot outcome enums because `Document` grew; both snapshot enums retain by-value moves under narrow documented allowances to avoid one extra allocation per document update, and the final full gate passed.

**Review correction and next target:** feature `37e6e8b` received a P2 for stale selector documentation; correction `a635d7d8` and handover correction `681dad30` were exact-reviewed clean after separate handover updates. Handover `fdd8f453` received a P2 for omitting its own commit/review/check result, recorded by `681dad30`. Author-style commit `c06a8179` then completed the planned selector and paint slice and received a clean exact review. Continue with the static HTTPS user-navigation target above; preserve its strict stale-response, fixture-history, no-remote-script and no-subresource invariants. Keep the branch local and `.github/workflows/` absent.

## Previously completed bounded target — absolute-length `calc()` sums

The shared CSS parser accepts bounded sums and differences of supported absolute lengths in declarations using the common length parser. Parser, style, cascade, layout and property regressions cover arithmetic, term limits, malformed input, constraints and computed geometry. `0cb0e577582dac0c109bccaf07a66c0dc30fc7d5` received a fresh exact GPT-6 Luna High review with no actionable findings. Its full local gate and render smoke passed. Native GUI and pixel capture were not performed for that CSS slice.

## Completed target — optional event-to-present observation

**Target and changes:** `df6157888c6dc503ff11efc64d8af3837d7e36e4` adds the opt-in `--measure-event-to-present` probe to the macOS interactive demo. It captures handler-entry timestamps for eligible user/platform events and pairs them with the first successful submitted WGPU frame whose model visual fingerprint changed. The fingerprint includes scene and overlay revisions, scroll, zoom, logical/physical viewport size and scale. Samples use a fixed 256-entry ring; a pending event expires after five seconds. Shutdown prints only numeric counts and nearest-rank p50/p95/p99 values. Probe work is opt-in and keeps formatting/output off input and render callbacks.

The first fresh GPT-6 Luna High exact review found a P2 coverage gap: six event-loop deferral paths returned before preserving a probe timestamp. `7ac06abff3f95f0efa5df34bc5a76f9f56382b38` corrects this conservatively: deferred eligible inputs are counted as `deferred_inputs`, any pending sample that could become ambiguous is discarded and counted as `unpaired_inputs`, and later replay cannot create a falsely delayed sample. A fresh GPT-6 Luna High exact review of the correction found no actionable findings.

**Verification actually performed:** four focused probe tests passed on `df61578`; after the correction, the five focused probe tests passed. `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on `7ac06ab`, including workspace tests/doctests, all 265 interactive-demo tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched all render traces on `df61578`. The native WGPU smoke passed ten visual baselines plus zoom, block-scroll and single-axis clipping probes on `df61578`; tracked evidence stayed unchanged. The correction changes only probe accounting, and the full local gate passed again afterward. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

**Verification not performed, limits and stop reason:** a `cargo run --example interactive_demo -- --measure-event-to-present` process started, but CUA could not attach to its standalone executable or expose a window. Stopping it reported HIServices connection errors. No native input was exercised and no probe samples were collected. Probe-disabled/enabled overhead was not compared, so there is no latency, overhead or process-footprint claim. The measured endpoint, if later collected, is the WGPU `present()` call after queue submission; it is not OS input-to-photon latency. Deferred inputs and samples that could be misattributed are explicitly reported and excluded.

**Before/after:** before `df61578`, the interactive demo had no event-to-frame correlation. It now has an opt-in bounded numeric probe with deterministic pairing/lifecycle tests and explicit deferred-input exclusions. Native renderer baselines and render traces remained unchanged in the smoke runs.

The next target from this event-probe checkpoint, opacity renderer recovery, is completed and reviewed below. The current bounded target is listed after the completed opacity renderer and interaction work.

## Parallel architecture/performance handoff — completed 2026-10-29

**Target:** integrate the seven-file browsing-context and multitab measurement scaffold from `/reference/acrolium_architecture_handoff_20261029`, with no unsupported browser-runtime claims.

**Changes and commits:** Each commit below was made on this branch with only its stated paths staged and received a fresh exact review.

- `916fed02` added browsing-context/agent-isolation architecture. Its review found no architecture/specification issue and flagged the shared handover update. `a983865b` recorded that initial handover; its exact review found it stale after later SharedWorker clarifications, so this entry supersedes it.
- `f128a59d` and `a9e50ff5` refined SharedWorker matching. The review chain identified missing non-closing-scope and secure-context checks; `a9e50ff5` added both and passed exact review.
- `b9e47529` added platform-specific memory/latency methodology; exact review found no actionable issue.
- `7ad3fe00` added offline fixture generation and tests; four tests passed and exact review found no actionable issue.
- `46d1c238` added JSONL metric comparison; exact review found negative latency durations were accepted. `1028e682` rejected negative `ms`, `us`, and `ns` values, added coverage, and passed exact review.
- `cd53f8b9` added the execution plan; exact review found its SharedWorker review history incomplete. `d292f8b2` corrected the record and passed exact review.
- `b0a5d2c8` corrected the logged generator command to reflect the required temporary `--out` argument; exact review found no actionable issue.
- `3a62634c` recorded verification from the parallel opacity workstream; exact review found no actionable issue.

**Verification:** package checksums and `git apply --check` passed against the then-current `77e5f0f0` branch. The combined fixture/comparator suite passed all 11 tests. Two fixture-generator runs to distinct temporary directories matched byte-for-byte across 16 files; manifest SHA256 was `a5cf858bf1447c5eebefd124098c46f9035c503581fb7fa37d7fc7a3e8cd75f5`. Comparator CLI checks passed for sparse-tail suppression and controlled unit-mismatch rejection; negative `ms`, `us`, and `ns` samples are rejected. The methodology, generator and corrected comparator passed exact reviews. The parallel opacity workstream separately reports its full `check-local.sh`, render smoke and native RGB smoke passed; these are not multitab runtime evidence.

**Before/after, limits and stop reason:** the repository now has a reviewed browsing-context contract and repeatable measurement/test scaffolding. It still has no live multi-tab/window/frame/worker lifecycle: the `acro-profile` tab ledger is accounting, and generated scenarios are only fixture inputs. This architecture work changed no Rust runtime behavior and did not measure process-tree memory, reclamation or multitab latency. Further behavior changes are not justified until those browser contexts exist and matched correctness, OS-memory and latency evidence can be collected.

**Next bounded architecture target at the scaffold checkpoint:** run an observational, matched single-page macOS process-tree and input-to-paint baseline through the existing demo, worker and snapshot paths. The current B2/B3/B4 status and continuation are recorded below. Do not build a fake tab-count harness or make memory/performance claims from fixture counts or ledger totals. Preserve the active opacity target above. Keep this branch local, leave `.github/workflows/` absent, and do not create an unapproved PR or rewrite shared history.

## Architecture/performance continuation — B2/B3/B4 checkpoint (2026-10-30)

**Target and source checkpoint:** continue the local architecture/performance handoff through bounded instrumentation and a trustworthy single-page baseline. The B3 evidence/correction checkpoint is `79a431d2` (`docs: clarify root-only vmmap sample`). This handover is being prepared on `codex/product-readiness-css-js-2026-10-23` at peer HEAD `c7cdf30f` (`docs: fix opacity evidence anchors`); its own commit will follow that exact source state. No browser-runtime or cross-platform memory behavior was added by this workstream.

**Completed commits and exact reviews:**

- `c38181f4` completed A2 comparator hardening. Its 14 tests pass, ordinary finite output remains byte-identical to the earlier implementation on representative inputs, and its fresh exact review found no actionable findings.
- `8614a906` added the B1 source ownership and measurement-gap note. Its fresh exact review found no actionable findings against parent source `26b50738`.
- `3b6c29d0` added the B3 external macOS process-tree sampler, tests and methodology updates. It uses `/usr/bin/footprint` with the exact root PID and documented child-targeting flag, validates root identity, records per-process footprint and separate RSS/virtual readings, and leaves unavailable values null. `vmmap` is a root-only cross-check. Its fresh exact review ended with no actionable findings after direct outside-sandbox execution resolved a help-text-only concern.
- `0abb40a4` added a test asserting the exact root PID, child-tree flag and byte format in the sampler invocation. Its fresh exact review found no actionable findings.
- `11787b96` clarified that `ea9ff156` was the latest standalone handover-only commit before the renderer work; its fresh exact review found no actionable findings.
- `79a431d2` corrected the B3 evidence note to say that the smoke child retained its footprint and `ps` row and that the sampler does not invoke `vmmap` for children. Its fresh exact review found no actionable findings.

**Verification and environment:** freshly on source HEAD `c7cdf30f`, `python3 -B -m unittest scripts.test_generate_multitab_fixtures scripts.test_compare_multitab_metrics scripts.test_sample_macos_process_tree -v` passed all 26 tests. The handoff bundle checksum audit, `git diff --check`, source-reference line checks, and `./scripts/assert-no-ci.sh` also pass on macOS 14.7.1 / Darwin 23.6.0 arm64 with Python 3.13.2, Cargo 1.95.0 and rustc 1.95.0. Inherited from the B3 work, both sampler files passed `py_compile`; an outside-sandbox sampler smoke against a temporary two-process Python tree returned `status: available`, two process rows and a 13,552,448-byte process-tree footprint with a separate root `vmmap` reading. A sandboxed task-owned `footprint` attempt returned status 66 with `Operation not permitted`; the sampler preserves required-tool and root-identity failures as unavailable/null. The B3 docs' relative links resolve and exact documentation diffs pass `git show --check`. No Rust build, browser smoke, Acrolium process sample or latency benchmark was run in this continuation. These checks validate the local tool contract only; no Acrolium process was sampled and no raw browser baseline was saved.

**B2 and B4 status, before/after and limits:** At this checkpoint, B2 runtime probes were deferred and `--verify-interactions` emitted synchronous per-event diagnostics. The current handover's completed probe section records the subsequent optional event-entry-to-WGPU-present instrumentation and its deferred-input correction. That establishes a bounded correlation mechanism, not a latency distribution: the CUA bridge could not attach to the launched demo, no native interaction samples were collected, and probe-disabled/enabled overhead was not compared. No matched cold/warm runs, interaction p95/p99, process-tree sample or post-close footprint exists. No Phase C optimization or performance claim follows. The process-tree sampler is an external observation tool and adds no browser polling; it does not collect pressure notifications or establish GPU/driver accounting.

No Phase C optimization is justified. Snapshot-copy cost remains a hypothesis; renderer capacities and the synthetic `ProfileMemoryLedger` are not evidence of process reclamation or user-visible latency improvement. The D phases still require a measured baseline and a written threat model. The E/F multi-context and platform targets remain unsupported by live runtime capability.

**Why this checkpoint stopped:** B3 is usable and tested, but there was no source-bound event-to-present distribution or Acrolium process sample. The later bounded probe is recorded above; the enabled/disabled overhead study and runtime samples remain unavailable, so B2/B4 latency and process-footprint conclusions are still unproven.

**Next bounded architecture target at the scaffold checkpoint:** the optional privacy-safe event-to-present instrumentation target is now implemented and exact-reviewed as recorded above. No latency or process-footprint collection is justified until probe-disabled/enabled overhead can be compared on the same fixture workload and native pairing can be observed. The current code target is the rejected-opacity-frame/pending-resize lifecycle described above. Keep process-tree footprint, RSS, virtual size, renderer allocations and GPU/driver estimates separate; do not infer multi-tab behavior from fixtures or accept a Phase C optimization without matched correctness, memory and latency evidence.

**Opacity compositor implementation:** `7b70ee4` adds ordered nested WGPU targets and premultiplied source-over group composition, keeps zero-opacity groups out of visible target allocation and draw work, places each group outline before its composite, and retains the no-opacity render path. Native evidence checks the hidden zero-opacity area, the unaffected green sibling, a nested overlap, and child/parent outline pixels. The source commit's exact review found no renderer issue; the reviewer did not rerun tests or native rendering. This agent ran the full local gate and both smoke scripts described in the opacity checkpoint below.

**PR/CI constraints:** keep the branch local; do not push, create a PR or enable hosted CI. Keep `.github/workflows/` absent and do not rewrite shared history.

## Target completed — expose Stop for a pending external main-document load

The existing Reload toolbar slot now displays Stop while an external main-document request is pending. Pointer activation and focused Enter activation cancel the pending request, clear its pending history action and loading status, keep the attempted URL visible, preserve the committed page/history and reject a late response by request identity. The slot returns to Reload when idle. Linked-resource requests and navigation policy are unchanged.

## Target completed — Command/Control+L focuses the address field

`48142d9d` maps Command+L on macOS (and Control+L through the command/control abstraction) to browser-owned address focus. It selects the full current value, clears page focus and transient toolbar press state, accepts committed replacement text without navigating until Enter, and keeps navigation/history unchanged. The focused shortcut never becomes a page-worker task; unmodified L remains ordinary text input.

## Commits and exact reviews

- `4ba34874c8dcf8ccb421bbd541b05dbb0978a713` — `browser: expose Stop for pending external loads`. Fresh GPT-6 Luna High exact review by `/root/stop_commit_review_4ba3487` against `6fd22b6ce0dddc4bcd6b6c120f9d82b075dca848` found no actionable findings. The reviewer checked toolbar labels and activation, pending-state cleanup, cancellation dispatch, late-response rejection, documentation and tests; it ran `git diff --check` but did not run tests.
- `48142d9d4701d125e0c7b2ec8ad835aeafa78b75` — `browser: add address focus shortcut`. Fresh GPT-6 Luna High exact review by `/root/review_address_shortcut_48142d9` found no actionable source issues and passed `git diff --check`; its P2 finding was that the handover was stale after this commit. This correction records the review and the next target.
- `916fed028f759a7a75c1883641322df554a0668d` — `architecture: specify browsing context and agent isolation`. Fresh GPT-6 Luna High exact review by `/root/review_arch_a` against `77e5f0f0d3fa553256cc16ef0feb10ca037b72cc` found no architecture/specification issue and passed the exact diff check; it found that this handover needed to record the new contract and current source head. Our exact read-only review by `/root/review_shared_architecture_916fed` also found that the SharedWorker summary omitted constructor-URL matching; `f128a59d` and `a9e50ff5` corrected the specification summary.
- `a983865b` — `docs: hand over architecture scaffold review`. It records the `916fed0` architecture document and an in-progress separate scaffold workstream; its untracked files remain outside our opacity commits.
- `f128a59d` — `architecture: include shared worker constructor URL`. Fresh GPT-6 Luna High review by `/root/review_shared_worker_fix_f128a59` found that the summary still omitted the non-closing-scope and secure-context checks.
- `a9e50ff5` — `architecture: complete shared worker matching contract`. Fresh GPT-6 Luna High exact review by `/root/review_shared_worker_contract_a9e50ff` confirmed the lookup, compatibility and secure-context conditions against the current WHATWG HTML Standard, with no actionable findings.
- `514a60dc` — `docs: plan bounded opacity implementation`. Fresh GPT-6 Luna High exact review by `/root/review_handover_514a60d` found no actionable findings and verified its sole handover path, exact diff check, branch constraints and target paths. A separate read-only design review by `/root/opacity_implementation_design_review` found that full-viewport targets at the 64 MiB cap reject viewports above 16,777,216 pixels even at depth one, and that rejection must precede all renderer/surface mutations to preserve the prior presentation. This correction records the explicit cap and preflight contract.
- `96cae618` — `docs: tighten opacity budget handoff`. Fresh GPT-6 Luna High review by `/root/review_opacity_handover_96cae61` verified the byte arithmetic, 590-test baseline, exact one-path diff and no-CI state, but found a medium ambiguity: CPU layout/paint/scene creation can precede renderer preflight. This correction narrows the no-mutation guarantee to renderer-side GPU work and requires resize/rejection evidence at that boundary.
- `ffa8d84b` — `docs: bound opacity preflight contract`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_handover_ffa8d84` found no actionable findings, verified the renderer/CPU boundary, resize deferral, 64 MiB arithmetic, local-only/no-CI constraints, and passed exact diff and no-CI checks. Tests were not rerun for this docs-only commit.
- `f654ca6e` — `docs: record opacity preflight review`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_handover_f654ca6` found no actionable findings, verified its exact handover diff, current head/parent, opacity target, and local-only/no-CI constraints. The reviewer confirmed the existing unrelated working-tree changes remain excluded.
- `255ff0cd` — `docs: record opacity plan review`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_handover_255ff0c` found no actionable findings. It verified the handover's target, paths, caps, renderer preflight boundary, local-only/no-CI rules, and external scaffold exclusions.
- `0e15133b` — `style: model bounded block opacity groups`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_foundation_0e15133` found no actionable findings against `d292f8b2`. It verified parser/cascade behavior, nested and flex-ordered layout intervals, memory accounting, opacity-free output, all five trace fixture deltas, and the handover. Four targeted opacity tests passed in review.
- `b5a2b09a` — `paint: carry opacity group ownership into scene`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_paint_scene_b5a2b09` found no actionable paint/scene source issue. It verified nested and flex-ordered command ranges, line-through flushing, outline sidecar source/clip/scroll mappings, hit preservation, Scene replacement/copying and memory accounting. The review found this handover still described the commit as pending; this correction records the committed head and review.
- `ea9ff156` — `docs: record paint scene opacity review`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_handover_ea9ff15` found no actionable findings, confirmed the corrected head/review state and next bounded GPU target, and passed `git diff --check` and `./scripts/assert-no-ci.sh`.
- `e2ffb880` — `gpu: preflight opacity targets before frame mutation`. Fresh GPT-6 Luna High exact review by `/root/review_gpu_preflight_e2ffb88` against `ea9ff156d4cf0a83b8e43ac5c1677b49eded2f47` found no actionable findings. The reviewer verified preflight ordering, deferred resize, budget arithmetic and scene metadata consistency; four focused tests, exact diff check and no-CI check passed. Opacity composition remains unimplemented.
- `26b50738` — `gpu: skip targets for invisible opacity groups`. Fresh GPT-6 Luna High exact review by `/root/review_empty_opacity_preflight_26b5073` against `c38181f441b7ee3c3119e3cbfda21d8c308c30c5` found no actionable findings. It verified visual-preorder range traversal, bottom-up nonzero output propagation, zero-ancestor pruning and the handover; four focused tests, exact diff and no-CI checks passed. Opacity composition remains unimplemented.
- `5103aae187a34f8a5ab7cf6173f4b4815d35e082` — `gpu: suppress opacity-zero render work`, parent `3b6c29d0cafff1b12a95878d2d72de5879f5371b`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_zero_suppression_5103aae` found no renderer source issue; it identified the incorrect pre-slice HEAD above. Seven focused tests, the 44-test WGPU suite and exact diff check passed. Existing native RGB smokes did not include an opacity-zero fixture, so this behavior still lacks native pixel evidence.
- `60809185c6c166e0c67bbd21ba6601c68e54e040` — `docs: correct opacity renderer handover`, parent `0abb40a4950f1d6425ce1b0bd753e22b6a0ee623`. Fresh GPT-6 Luna High exact review by `/root/review_opacity_handover_6080918` found that it omitted the intervening test-only commit; this follow-up records that branch history without claiming this opacity stream verified the separate test/review.
- `f4f138fa75349eceb57fe5de720538b03685c8a4` — `docs: record intervening sampler test commit`, parent `60809185c6c166e0c67bbd21ba6601c68e54e040`. Fresh GPT-6 Luna High exact review by `/root/review_intervening_sampler_handover_f4f138f` verified ancestry and scope, and requested recording the separate workstream's reported 22-test count with its verification limitation; this correction does so.
- `b9e47529` — `performance: define multitab measurement contract`. Its fresh exact review found no actionable issue. Keep the methodology and related scaffold commits separate from the opacity implementation.
- Parallel scaffold commits after `b9e47529` added the deterministic fixture generator (`7ad3fe00`), metric comparison (`46d1c238`), negative-latency validation (`1028e682`), the architecture execution plan (`cd53f8b9`), and its review-history correction (`d292f8b2`). Their files are not part of the opacity increment; do not stage them.
- `92e455d0` — `docs: sync active address shortcut handover`. Fresh GPT-6 Luna High exact review by `/root/review_handover_92e455d` found no actionable findings, verified its 11-path target list against the pending feature scope, and passed `git diff --check` and `./scripts/assert-no-ci.sh`.
- `e9b820a4` — `docs: record handover correction review`. Fresh GPT-6 Luna High exact review by `/root/review_handover_e9b820a` found no actionable findings; it confirmed the handover state/verification, exact path scope and local-only PR/CI constraints, and passed the exact diff and no-CI checks.
- `ec7fa9b8` — `docs: record handover review correction`. Fresh GPT-6 Luna High exact review by `/root/handover_review_ec7fa9b` found that its handover was stale because the next address-shortcut implementation had begun in the working tree. This correction records that implementation and its verification before the feature commit.
- `68b57ae` — `docs: make address shortcut baselines runnable`. The fresh exact review by `/root/address_handover_fix_review_68b57ae` confirmed all four test names/target selectors and successfully compiled both test targets with `cargo test --no-run`; the reviewer’s separate execution attempt stalled before harness output and was interrupted. The review found the missing handover-state/verification record, corrected here.
- `f199b1b` — `docs: hand over address shortcut target`. Fresh exact review by `/root/address_handover_review_f199b1b` found that the three named interactive-demo baselines lacked direct commands; `68b57ae` added them.
- `6fd22b6` — `docs: record Stop target handoff review`; exact-reviewed clean by `/root/review_stop_handoff_review_6fd22b6`.
- `473673c` — `docs: add Stop target handoff pointers`; it corrected the previous handover's missing source paths, baseline tests and runnable commands. Fresh exact review by `/root/review_stop_handoff_correction_473673c` was clean.
- `21adda2` — `docs: hand over implicit Enter fallback`; fresh exact review by `/root/review_fallback_handover_21adda2` found that concrete next-target paths, tests and commands were missing; `473673c` corrected that finding.
- `3c9aa2636729aae258f26b166920f827f55f0bc4` — `browser: support no-button implicit Enter fallback`; fresh exact review by `/root/review_no_button_fallback_3c9aa26` found no actionable issues.
- Earlier form, static HTTPS and CSS commits/reviews remain documented in the historical handovers below.

## Verification actually performed

- Focused command `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo pending_external_load_can_be_stopped` passed both new tests.
- Before address-shortcut implementation, all four named baseline tests passed individually: `command_shortcuts_map_plus_minus_and_zero_to_zoom_keys`, `chrome_and_internal_command_keys_do_not_dispatch_to_the_page`, `address_tab_focus_selects_text_and_space_does_not_submit` and `address_field_submits_validated_https_without_changing_fixture_history`.
- `command_l_focuses_selects_and_replaces_address_without_navigating` passed, covering page and toolbar focus, pressed-state cleanup, re-selection, text replacement and unchanged navigation/history. `command_shortcuts_map_plus_minus_and_zero_to_zoom_keys` passed, covering Command/Control+L mapping and unmodified L. The page-task regression also confirms the command is browser-owned.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on the feature commit: workspace checks, unit/doc tests, example tests and strict Clippy passed, including all 260 interactive-demo tests and both native-render tests. One live HTTPS transport test was ignored because it requires network access. The script's no-hosted-CI assertion also passed.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed on the feature commit.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 run -p acro-platform-macos --example interactive_demo` built and launched the native executable. The desktop inventory showed Acrolium Preview, but CUA could not attach to the app by bundle ID before timeout. No physical key event or changed-pixel presentation was observed.
- Fresh exact review of `48142d9d` by `/root/review_address_shortcut_48142d9` found no actionable source issues and passed `git diff --check`. It found the stale handover state recorded above; the reviewer did not rerun tests.
- For handover commit `68b57ae`, the reviewer confirmed the test names/target selectors and successfully compiled both test targets with `cargo test --no-run`; its separate execution attempt stalled before harness output and was interrupted. Our four baseline test runs passed.
- For handover commits `92e455d0` and `e9b820a4`, fresh GPT-6 Luna High reviews found no actionable findings, confirmed the target and verification records, and passed their exact diff and no-CI checks.
- At `916fed02`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed; the native smoke matched all nine checked-in RGB baselines and left tracked evidence unchanged. `git diff --check` and `./scripts/assert-no-ci.sh` passed. The native command needed host GUI access; the out-of-sandbox retry succeeded.
- At current source head `a9e50ff5`, reran `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`; both exited successfully. The native smoke needed host GUI access and its out-of-sandbox run succeeded. `git status` showed no changes to checked-in capture evidence.
- At source revision `514a60dc`, `CARGO_NET_OFFLINE=true cargo +1.87.0 test --quiet --lib -p acro-style -p acro-layout -p acro-paint -p acro-scene --locked` passed all 590 tests: 260 style, 220 layout, 63 paint and 47 scene. These are pre-implementation baselines.
- For the current opacity foundation, `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-layout opacity` passed all four new parser/cascade/layout tests. The wider style/layout/paint/scene run passed 594 tests: 262 style, 222 layout, 63 paint and 47 scene.
- `cargo +1.87.0 fmt --all --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed with the opacity foundation. The author CSS fixture's single style block passed the source-preserving CSS scanner (`lexical_status: OK`, balanced; grammar status unknown); the fixture itself was unchanged.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-paint -p acro-scene` passed all 112 crate tests: 64 paint and 48 scene, including nested/flex group ranges, outline clip/scroll mapping, retained hit regions, sidecar copying and memory accounting.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with paint/scene metadata: all workspace tests, 260 interactive-demo tests, both native-render tests, doc tests and strict Clippy.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and the host-GUI/GPU run of `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed. Render traces matched, all nine native RGB baselines and zoom/block-scroll probes matched, and tracked pixel evidence remained unchanged.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with the opacity foundation, including all workspace tests, 260 interactive-demo tests, both native-render tests, doc tests and strict Clippy.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed after refreshing five trace snapshots. Before writing them, each generated trace matched its previous snapshot exactly after removing only the newly printed `opacity: 1.0` field; no layout or paint output changed.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed with host GUI/GPU access. All nine visual baselines, zoomed overlay and block-scroll probes matched; tracked RGB evidence remained unchanged. The CSS author fixture's one style block remained unchanged and passed the strict source-preserving lexical scanner (`lexical_status: OK`, balanced; grammar status unknown).
- Fresh exact review of `b5a2b09a` passed focused paint/scene tests (64 paint and 48 scene) and `git diff --check ee56868e b5a2b09a`; it found only the stale handover wording corrected here. The full local gate and both rendering smoke scripts had already passed on `b5a2b09a` before review.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-gpu-wgpu opacity_preflight` passed four targeted tests for nested depth, exact and excessive target bytes, dimension limits, zero-opacity ancestors, invalid ranges and outline ownership. The complete WGPU crate suite passed 41 tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed with renderer-entry preflight and deferred resize: workspace tests, 260 interactive-demo tests, both native-render tests, doc tests, formatting, no-hosted-CI assertion and strict Clippy.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched all trace fixtures. The host-GUI/GPU run of `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine RGB baselines, zoomed overlay and block-scroll probes; tracked capture evidence stayed unchanged.
- After the opacity preflight began filtering empty and zero-opacity-only subtrees from target-depth planning, the four focused `opacity_preflight` tests passed, including rejection of excessive target bytes/dimensions and zero-target results for invisible output. The full local gate passed again: all workspace tests, 260 interactive-demo tests, both native-render tests, doc tests and strict Clippy. Render smoke traces matched; native RGB smoke matched all nine baselines, zoom and clipping probes with tracked evidence unchanged.
- Zero-opacity suppression passed seven focused opacity tests and the full 44-test WGPU suite; coverage includes nested hidden groups, sibling visibility restoration, outline inheritance and image-plan eviction. The full local gate passed, including 260 interactive-demo tests, both native-render tests, formatting and strict Clippy. Render smoke fixtures matched, and native smoke matched all nine existing RGB baselines and zoom/block-scroll probes with tracked evidence unchanged. No native fixture containing `opacity: 0` was added in this slice.
- The independent `c38181f4` metric-comparator commit passed `python3 scripts/test_compare_multitab_metrics.py` locally (14 tests). Its separate workstream reports a clean exact review; this opacity stream did not re-review that commit.
- The independent `8614a906` performance-evidence commit adds `docs/evidence/single-page-memory-ownership.md`; the later independent `3b6c29d` commit adds the process-tree sampler and measurement-method updates. Both are outside the opacity scope; this opacity stream did not re-review their claims.

## Verification limits

The Stop and address-focus behavior have deterministic model/event coverage only. Physical macOS pointer/keyboard delivery, live URLSession cancellation, native rendering, non-macOS runtime, assistive technology, allocation/RSS and latency were not verified. The ignored HTTPS test is the only network-dependent full-gate case. Full CSS 3.0 and ECMAScript 2026 conformance remain unproven. The limited external-page worker remains script-free, and the preview URL path is not a production network security boundary.

## Before/after observations

Before the Stop slice, the toolbar exposed only Reload and gave users no visible way to cancel a pending main-document request. It now exposes the existing cancellation path while retaining the last committed view/history. Before the address-shortcut slice, users could focus the address field only by pointer or sequential keyboard navigation; Command/Control+L now selects the current value directly, clears stale page/toolbar focus, and leaves route/history state unchanged until submission.

The bounded opacity foundation parses a default-one, non-inherited value and identifies supported nested block/flex subtrees in visual order, including flex `order`. Paint records contiguous command ranges and group-owned outline sidecars; Scene retains that metadata while preserving link/text hits. WGPU resize effects are deferred until group-range, depth and checked target-budget preflight succeeds. The renderer suppresses zero-opacity commands before image retention and glyph work, and composites visible nested groups and their outlines into reusable per-depth targets. The final native capture measured three groups, two visible target levels, 309,760 retained target bytes and two composite draws. RGB samples were unchanged for the unaffected sibling and distinguish the nested group result from per-command alpha; both inner and parent outlines are visible. The scene retains the hidden link hit region.

## Known limitations and risks

- The native CUA bridge did not attach to the demo window, so this commit's rendered label and physical input were not observed in the running app.
- Native Command+L input and pixel presentation remain unverified because the CUA bridge timed out while attaching to Acrolium Preview.
- Cancellation is limited to the main-document request. It does not cancel linked stylesheet/image work.
- The preview continues to have incomplete URL destination policy and is not suitable as a production security boundary.
- This toolbar improvement does not establish full CSS, ECMAScript or browser readiness.
- Opacity pixel evidence is one native macOS/WGPU fixture. Pointer activation through opacity-zero content, repeated-frame target reuse, opacity-group scrolling/clipping, and a renderer integration check for rejection after a pending resize were not exercised in this slice.
- The four-level/64 MiB full-viewport target cap is an intentional compatibility boundary; larger visible opacity scenes return a typed render error.

## Opacity compositor checkpoint — completed implementation slice

**Target and result:** commit `7b70ee4` (`gpu: composite nested CSS opacity groups`), parent `7180c128`, adds ordered nested WGPU targets and premultiplied source-over composition for the supported non-root/body block/flex opacity subset. It retains the no-opacity render path, skips zero-opacity draw/resource work, and draws group outlines before compositing their owner. Target planning caps groups at 256, visible nesting at four, and retained full-viewport RGBA storage at 64 MiB. The cap supports up to 16,777,216 physical pixels at depth one or 4,194,304 at depth four; larger opacity scenes return a typed render error.

**Exact review:** a fresh GPT-6 Luna High review of `7b70ee453f67d2ad55a6bdf60f913fd5d344aa5c` against `7180c1288aa50cffe70cc095f33de1e5eaa43ba4` found no actionable renderer-source issue. It did not rerun tests or native rendering. It identified stale opacity handover wording and an incomplete GPU-capacity inventory; this documentation commit addresses both. The reviewer confirmed the unrelated `.gitignore` change, `latest_code_20261030a.zip`, and untracked `reference/` directory were outside the source commit.

**Verification performed on the exact source tree:** `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed workspace checks, unit/example/doc tests, strict Clippy and the no-hosted-CI guard. An initial run exposed four Clippy findings in the new renderer; the control flow and helper parameters were corrected, and the final full gate passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/native-render-smoke.sh` passed ten visual baselines, zoomed overlay, block-scroll and single-axis clipping. The opacity capture retained 309,760 target bytes across two visible levels and recorded two composite draws; native pixels verified hidden zero-opacity content, the unaffected green sibling, nested overlap `(164, 124, 99)` at logical `(40, 50)`, child outline `(255, 225, 188)` at `(80, 50)`, and parent outline `(188, 124, 188)` at `(18, 50)`. Existing render traces matched with `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh`. Formatting, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The native smoke reported checked-in capture evidence unchanged after the intentional baseline update.

**Before/after:** before this increment, fractional opacity values were parsed but did not change WGPU output. The renderer now composites each supported subtree once, so overlaps receive group opacity and child/parent outlines stay inside their owning groups. No-opacity native baselines and render traces remain unchanged. Scene link hit data for the hidden group remains present.

**Not verified / risks:** opacity pixel evidence is one native macOS/WGPU fixture on this host. Pointer activation through opacity-zero content, repeated-frame target reuse, opacity-group scrolling/clipping, and an integration test proving renderer state/presentation are unchanged after rejection with a pending resize were not exercised. Direct non-capture rendering and other platforms have no dedicated opacity-specific runtime evidence. This slice does not establish general CSS 3.0, ECMAScript 2026 or browser conformance.

**Why this checkpoint stops:** the compositor implementation is committed, reviewed, and passes the full local gate and native evidence checks. The remaining opacity lifecycle/input cases above are bounded follow-up evidence gaps; the broader product-readiness goal remains active.

## Completed bounded target — rejected opacity frame with pending resize

**Target and commits:** prove an over-budget opacity frame preserves the pending resize and allows a later valid frame to recover. `fbfa8f0c` adds this probe to the macOS native-render smoke. Its first exact GPT-6 Luna High review found three issues: a public `WgpuFrameMetrics` field could break exhaustive downstream literals, equal capacity counters did not prove target identity reuse, and this handover was stale. `b4bede96` resolves them by exposing pending state through the additive `WgpuRenderer::surface_resize_pending()` method, reporting unchanged target accounting without a reuse claim, and correcting renderer documentation. The fresh exact review of `b4bede96` found no actionable findings.

**Verification:** on `b4bede96`, the focused `native_render` example tests passed (2), the full `check-local.sh` gate passed, render traces matched, and the elevated native-render smoke passed ten pixel baselines plus zoom, block-scroll and single-axis clipping. The lifecycle assertions observed a 309,760-byte opacity target set before and after recovery, preserved the pending resize through budget rejection, recovered identical capture pixels with one submission, and reported unchanged target accounting. The first non-elevated app launch failed before startup with a Launch Services communication error; the authorized elevated retry completed successfully.

**Before/after and limits:** before this target, native pixels covered nested opacity but no test exercised rejection while a resize was pending. The smoke now covers rejection, state retention and accepted recovery. Its resize request uses the current surface metrics, so this proves pending-state handling rather than a changed drawable extent. Equal counters establish unchanged accounting, not texture identity or allocation reuse. This remains macOS/WGPU evidence and does not establish broad CSS or cross-platform conformance.

**Stop reason:** lifecycle rejection and recovery are locally green, natively observed and exact-reviewed. Continue with the remaining keyboard interaction gap; the broader readiness goal remains active.

## Completed bounded target — opacity-zero link pointer activation

`ef48f08` adds `opacity_zero_parent_keeps_descendant_link_pointer_activation`, which renders a zero-opacity parent, retains its descendant link in the scene, and drives primary down/up through `LinkInteractionController` to check the typed activation request. `f8d10a0` extends coverage through `DemoModel::event`: a synthetic pointer click on an opacity-zero link resolves to the expected fixture page and fragment. Both commits received clean fresh GPT-6 Luna High exact reviews. The focused tests passed; `check-local.sh` passed on `f8d10a0`, including 266 interactive-demo tests, all workspace tests/doctests, strict Clippy, formatting and the no-hosted-CI guard.

Before these tests, opacity pixels and retained scene hit data were verified but pointer activation was not. The engine and demo now cover the synthetic controller and navigation paths. Physical native pointer activation remains unverified; do not describe these tests as device acceptance.

## Completed bounded target — keyboard activation of opacity-zero links

The interactive-demo regression `opacity_zero_link_remains_keyboard_activatable_and_respects_cancellation` verifies that an opacity-zero link follows the established focused Enter path and that a prevented keydown does not navigate. It complements the engine pointer/default path and renderer pixel coverage recorded above. The current full local gate passes this regression. Physical native keyboard input remains unverified.

## Invariants to preserve

- Keep worker, DOM, form-candidate and host navigation state bounded and generation/source-URL checked. Paired keydown and click dispatch results must fit shared capacity and produce at most one navigation.
- Fetched pages remain static and script-free. Do not add cookies, credentials, POST, validation, general browsing-context support or external scripts without a separate bounded target and evidence.
- Keep toolbar hit testing, pressed/focused feedback and keyboard order aligned when the Reload slot changes to Stop. Cancellation must not mutate the committed page or append history.
- Keep .github/workflows/ absent. Do not push or create a pull request without explicit authorization. Do not claim complete CSS 3.0, ES2026 or browser readiness without matching conformance evidence.

## PR / CI constraints

No new pull request, push or hosted CI without explicit authorization.

## Historical handover — architecture scaffold starting state (superseded)

The initial scaffold handover is preserved in Git history. Its planned
measurement-contract, fixture-generator, comparator, and execution-plan
commits have since been completed and are recorded above. The current B2/B3/B4
status, limits, and next bounded action are in the current
[NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Historical handover — static HTTPS integration planned (superseded)



## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source head: `606333f9` (`platform: add bounded HTTPS load worker`), parent `ef949d12`.
- Existing PR: none. Do not push or create a PR without explicit authorization.
- Keep `.github/workflows/` absent; hosted CI remains prohibited.
- Review every exact commit with a fresh GPT-6 Luna High subagent before creating the next commit. Address findings in a separate reviewed correction commit.

## Target pursued — bounded HTTPS transport and load worker

The branch now has a platform-neutral validated `MainDocumentResponse` and 8 MiB streaming builder, a macOS HTTPS GET transport, and a persistent asynchronous owner for that blocking transport. The transport rejects redirects and URL credentials, disables cookies/cache, uses platform TLS trust, validates request/response identity and HTML metadata, and enforces cancellation plus an absolute 30-second deadline. `MainDocumentLoader` keeps at most one active request and one replaceable latest pending request, cancels superseded work, validates response generation and URL again, and publishes completion before waking the event loop. Dropping it cancels and wakes its worker without joining.

## Commits created

- `9dacc112` — `browser: validate bounded HTML responses`.
- `326212a9` — `browser: bind HTML responses to requested URLs`.
- `b7fa1a96` — `docs: record HTML response handover`.
- `79cd22e0` — `browser: bound streamed HTML response bodies`.
- `7919de28` — `docs: record HTML response streaming handover`.
- `cc3d194d` — `platform: add bounded macOS HTTPS transport`.
- `fbb27ee3` — `platform: enforce HTTPS completion deadline`.
- `ef949d12` — `docs: plan asynchronous HTTPS loading`.
- `606333f9` — `platform: add bounded HTTPS load worker`.

`cc3d194d` received a fresh GPT-6 Luna High exact-commit review from `/root/review_https_transport_cc3d194`. It found a P2 late-completion deadline race; `fbb27ee3` corrected it and received a clean exact review from `/root/review_deadline_fbb27ee`. Handover commit `ef949d12` received a clean exact review from `/root/review_handover_ef949d1`. Worker commit `606333f9` received a clean exact review from `/root/review_load_worker_606333f` against `ef949d12`.

## Verification actually performed

- Focused worker suite passed: `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUST_TEST_THREADS=1 cargo +1.87.0 test -p acro-platform-macos --lib main_document_loader` (6 passed).
- `cargo +1.87.0 fmt --all -- --check && LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed on the exact source content committed as `606333f9` (exit 0). It covered workspace tests/doctests, the 219 interactive-demo tests, 2 native-render tests, strict Clippy, formatting and the no-hosted-CI assertion.
- One earlier full-gate attempt hit a timeout in an unrelated interactive-demo test (218/219); that test passed alone, and the subsequent complete gate passed all 219.
- A direct `cargo +1.87.0 clippy` attempt could not run because that toolchain lacks the Clippy component. The local gate's strict Clippy phase did run and pass.
- A live `https://example.com/` transport fetch passed on `cc3d194d`, before the deadline-order correction; it was not repeated on `606333f9`.
- `git diff --cached --check` and `./scripts/assert-no-ci.sh` passed before/after the source commit. This handover change is checked with `git diff --check` and `./scripts/assert-no-ci.sh`; source tests are not rerun for documentation-only changes.

## Before/after observations

Before this target, the repo had a streaming response contract but no platform transport. It now has an HTTPS transport and a bounded asynchronous worker with deterministic replacement, cancellation, stale-result, identity and shutdown tests. The interactive demo still accepts only local fixture routes; it does not submit HTTPS from the address bar, parse or render fetched HTML, or show network-load status.

## Verification not performed and evidence limits

No user-triggered HTTPS navigation, external-document rendering, external stylesheet/image fetch, remote page JavaScript execution, live native-window interaction for external pages, non-macOS platform check, matched performance benchmark, allocation profile or RSS measurement was performed. The live fetch is transport-level evidence only. The 8 MiB body cap does not bound Foundation's internal buffers or later HTML parse/layout CPU. This work does not establish CSS 3.0, ES2026 JavaScript or overall browser readiness.

## Known limitations and risks

- Never call `fetch_main_document` on the event/render thread; use `MainDocumentLoader`.
- URLSession and Foundation may retain response data outside the Rust body cap; no whole-process memory bound is claimed.
- Only credential-free HTTPS GET HTML with status 200, UTF-8 and identity encoding is supported. Redirects and subresource fetches are not.
- Do not run page scripts on fetched documents. Keep remote stylesheet/image loading disabled until each resource path has bounded scheduling and origin/security policy.

## Why this handover was prepared

The transport, deadline correction and worker are locally green and exact-reviewed. The broader browser-readiness objective remains active; the next source slice should make one validated HTTPS URL user-triggerable and render its response as a static document.

## Completed bounded target — user-triggered static HTTPS document

The macOS interactive demo already accepts validated absolute HTTPS addresses through `submit_address`, routes them through the typed `ExternalLoadAction::Submit` effect and asynchronous `MainDocumentLoader`, and renders fetched HTML as a static document outside `FixturePage`. Deterministic tests cover stale completion rejection after newer or fixture navigation and Back restoration of the fixture document, scroll offset and history. The implemented preview also has bounded external history, explicitly activated links, same-origin linked stylesheets and images, and script-free external documents. See [browser navigation evidence](../evidence/browser-navigation-controller.md), the `stale_external_completions_cannot_replace_newer_or_fixture_navigation` and `back_from_external_page_restores_fixture_document_scroll_and_history` tests in `interactive_demo.rs`, and the external-resource evidence linked from the platform architecture.

The prior `Next bounded target` text below this section was a stale proposal, not remaining work. It is superseded by the current target at the top of this handover. Native app acceptance remains open: the current CUA attempt was blocked by the locked macOS desktop, and no native interaction is claimed.

## PR / CI constraints

Do not create a new PR or push without explicit authorization. Do not add hosted CI. Continue the full CSS 3.0, ES2026 JavaScript and user-interactivity objective in verified increments; do not redefine completion around this transport milestone or claim browser readiness until its full product gates are proven.

## Historical handover — bounded collapsed CSS `word-spacing` (superseded)

### Repository state and review gate

- Branch: `codex/product-readiness-css-js-2026-10-23`. Feature commit `38a5174a0624a3f14574085255f2fa065cda6205` (`style: support bounded collapsed word spacing`), parent `c7d774de5045a9d42990a9e8099e36985866af22`, received a fresh GPT-6 Luna High review with no actionable findings. The reviewer inspected parsing/inheritance, collapsed-gap ownership, inline placement, link hit testing, tests, traces and evidence claims.
- Handover commit `1174b7043d763e68f4d83ef318ff7b81dff0fea9` received a fresh GPT-6 Luna High review with one actionable evidence gap: the next `letter-spacing` target required caret/selection geometry invariants but did not explicitly require tests for them. This corrective docs commit adds those cases to the evidence criteria.
- Correction commit `db8335ec50b2cc8458f5140b301b1120f759b347`, parent `1174b7043d763e68f4d83ef318ff7b81dff0fea9`, received a fresh GPT-6 Luna High review with no actionable findings. It adds caret and selection mapping cases to the `letter-spacing` evidence criteria.
- This planning commit refines the next bounded target using the CSS Text Level 3 `letter-spacing` contract and current shaping/selection paths. Its own hash cannot be recorded in itself; the next handover must record its exact hash and review result before a following implementation commit.
- The branch is local. Do not push or create a pull request without explicit authorization. Hosted CI is prohibited; keep `.github/workflows/` absent. Review every exact commit with a fresh GPT-6 Luna High subagent before creating the following commit.

### Target completed — inherited collapsed `word-spacing`

**Target and scope:** implement inherited CSS Text Level 3 `word-spacing` for `normal`, unitless zero and finite signed pixel lengths from -4096px through 4096px. Adjust supported collapsed whitespace runs and carry each run's measured width through text wrapping, inline boundaries, inline boxes, images and controls so layout and link hit geometry agree.

**Invariants and limits:** default spacing remains zero. Pending separators retain the width from the run that created them across differing inline styles. Negative gaps floor at zero. Preserved whitespace (`pre`, `pre-wrap`, `break-spaces`), non-collapsed separators, relative/functional units, and spacing within editable input/textarea values or placeholders remain unsupported. This is a bounded subset, not full CSS Text conformance.

### Verification actually performed

- `cargo +1.87.0 fmt --all` completed; `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- Focused tests passed: `cargo +1.87.0 test -p acro-style -p acro-layout -p acro-scene word_spacing` (2 style, 1 layout and 1 scene test).
- `LC_ALL=C CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed. The three updated default trace fixtures differ from their prior versions only by the new default `ComputedStyle.word_spacing` field; default layout geometry is unchanged. A new explicit-spacing trace fixture captures both positive and negative values.
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` exited 0, including workspace tests, 219 interactive-demo tests, 2 native-render tests and strict Clippy. The first strict-Clippy attempt identified a collapsible nested condition, which was corrected before the passing full rerun.
- The `flex_layout` benchmark reports `ComputedStyle` at 324 bytes before and 328 bytes after on Apple arm64 with Rust 1.87.0. The additional 4 bytes per style record amount to up to 256 KiB for 65,536 records, excluding vector spare capacity and allocator metadata. The pending width is one `Option<f32>` in the existing flow state; no new heap buffer was added. A matched timing comparison, allocator/RSS measurement and relevant text-layout benchmark were not recorded, so no latency claim is supported.

### Before/after observations and stop point

Before this slice, author `word-spacing` declarations were ignored and collapsed gaps used the measured space width without the property. The supported subset now parses and cascades the property, adjusts collapsed gap geometry, preserves separator ownership across style boundaries, wraps on the adjusted width, and keeps an expanded linked gap interactive. Tests and render traces show default output geometry is unchanged.

No native pixel capture, physical pointer-input check, external-browser interoperability run or cross-platform measurement was performed. Full CSS Text, CSS 3.0, ES2026 and product-readiness conformance remain unproven. This bounded target is complete; continue with the next target below.

## Original target plan — inherited CSS Text Level 3 `letter-spacing` (subsequently completed and extended)

**Target and scope:** add an inherited `letter-spacing` subset for `normal`, unitless zero and finite signed pixel lengths bounded to ±4096px. Apply tracking between adjacent shaped cluster groups inside one same-direction text segment after bidi reordering. Ignore invisible zero-width formatting characters when finding adjacent groups, so `A\u{200B}B` receives the same tracking as `AB`. Do not add tracking at a line's leading or trailing edge. Carry the same adjusted advances through line planning, painting, text hit testing and selection/caret stops. Apply each shaped gap to the group's final nonzero glyph-advance carrier, or its final glyph when every glyph advance is zero. Floor the carrier at zero, so a negative gap after an all-zero group resolves to zero; wrapping must use the same effective gap. Where the platform shaper supports it, disable optional ligatures for nonzero tracking while retaining required shaping clusters.

**Invariants:** preserve source byte ranges and bidi visual order; never split an extended grapheme or required shaping cluster; add no per-character retained storage. Existing `normal` output remains unchanged. Reject non-finite or out-of-budget values. Wrapping, glyph positions, text hit testing and caret/selection stops must agree on each supported within-segment gap, including the zero-floor behavior of the gap carrier for extreme negative values.

**Evidence:** deterministic parsing/cascade tests for `normal`, unitless zero, both signed bounds, invalid values, inheritance and reset. Add deterministic shaped and fallback layout cases for positive/negative tracking, wrapping and line edges, including shaped-cluster boundaries, zero-advance-only groups and an assertion that `A\u{200B}B` tracks like `AB`. Test pointer hit mapping and caret/selection stops against adjusted advances, confirm `normal` geometry is unchanged, and add an explicit-spacing render trace. Measure style/shaped-record sizes and the smallest relevant text-layout path; make no latency claim without a matched comparison. Run focused tests, the full local gate, formatting, diff and no-CI checks.

**Non-goals:** tracking across inline/style boundaries, collapsed or preserved whitespace, atomic inlines, editable input/textarea values or placeholders, cursive-script elongation, `calc()`, relative/font-relative lengths, vertical writing modes, external-browser conformance and a full CSS 3.0 claim. Required shaping clusters that cover multiple typographic units remain intact and receive no interior tracking.

**Stop condition:** the supported grammar and limits are documented, deterministic geometry and interaction tests pass without cluster splitting, existing default output is unchanged, and all available local gates pass. Then record the exact commit and review state here before selecting the next bounded target.

## Handover and publication constraints

Keep `.github/workflows/` absent; do not push or create a pull request without new explicit authorization. Continue the broad product-readiness goal in bounded, verified slices; do not claim complete CSS 3.0 or ES2026 conformance without corresponding evidence.

## Previous handover — 2026-10-28 (trusted-fixture DOM `:focus-within`)

- Source commit `568f092de387dfbf68a9ccfde57a2fcd42ee23ed` (`dom: expose owner-resolved focus-within selectors`), parent `f574853aaa0120f67f503b0c57c072d5e0708723`, received a fresh GPT-6 Luna High review with no actionable findings. The reviewer checked parsing/negation, all six selector paths, focus validation/lifecycle, ancestry-bitset bounds and worker task-boundary updates; it did not rerun tests.
- Docs commit `f574853aaa0120f67f503b0c57c072d5e0708723` (`docs: document trusted fixture active selectors`), parent `68614b2633fafc9cf91218aae8e56d40a2e6f901`, received a fresh exact-commit GPT-6 Luna High review with no actionable findings; the reviewer did not run tests.
- The slice added `:focus-within` to all six trusted-fixture DOM selector APIs using the already-carried ordinary-focus identity. Exact `:focus` remained unchanged. A separate query-local ancestry bitset was capped at 8 KiB logical payload; the worker bridge added no state or queue entry. The DOM model remained tree-ancestry only, without flat-tree/general browser focusability claims.
- Focused selector/parser, worker and interactive-demo tests passed. The then-current required local gate, formatting, diff check and no-CI check passed. One earlier worker shutdown assertion passed in isolation and the later complete gate passed; its timing cause was unknown. No benchmark, allocator/RSS, render smoke, native input or browser interoperability check was performed.
- The following handover selected `:focus-visible`, completed by source commit `29eb540`. The broad product-readiness goal remains active.

## Previous handover — 2026-10-27 (bounded attribute value operators)

### Repository state and exact-commit reviews

- Branch: `codex/product-readiness-css-js-2026-10-23`. Attribute presence/exact-value commit `54d1eae0fd62a5477baee98bc8f57217a54b7751` (`feat: support bounded attribute query selectors`), parent `62cdcd73d2e4532b228b3925b7bee18db33cfdfa`, received a fresh GPT-6 Luna High review with no actionable findings; the review verified bounds, UTF-8-safe slices, shared matching and the focused test.
- Docs commit `f803092aa57573a66b7d03173b482e492547bbc2` (`docs: record attribute selector support`), parent `54d1eae0fd62a5477baee98bc8f57217a54b7751`, received a fresh GPT-6 Luna High review that found one low-severity stale DOM/script test summary. Corrective commit `3c69198126750394cab5460c4f4814c7169312de` (`docs: correct selector test summary`), parent `f803092aa57573a66b7d03173b482e492547bbc2`, fixed it and received a fresh exact-commit review with no actionable findings.
- Attribute value-operator commit `79ab3d7fe3bacb485a574900be3ac72f4f2bf92e` (`feat: support bounded attribute value operators`), parent `3c69198126750394cab5460c4f4814c7169312de`, received a fresh GPT-6 Luna High review with no actionable findings. The reviewer verified all six operators, exact CSS whitespace (TAB/LF/FF/CR/SPACE), empty operands, live three-API matching, UTF-8 boundary safety and no per-match allocation.
- Previous handover commit `62cdcd73d2e4532b228b3925b7bee18db33cfdfa` (`docs: hand over element matches support`) received a fresh exact-commit review with no actionable findings. Earlier implementation/test review history remains below.
- The handover commit's own identity cannot be recorded within itself; the next handover must record its hash and exact review result. Review every commit with a fresh GPT-6 Luna High subagent before creating the following commit.
- No pull request is attached or otherwise known. Do not push or create a pull request without explicit authorization. Hosted CI is prohibited; keep `.github/workflows/` absent.

### Target completed

- The shared trusted-fixture selector parser accepts up to 32 attribute terms per compound: `[name]` presence plus quoted `=`, `~=`, `|=`, `^=`, `$=` and `*=` operators. `~=` matches whole tokens separated by exactly CSS whitespace; `|=` matches the exact value or a prefix followed by U+002D; prefix/suffix/substring operators reject empty operands. HTML fixture names compare ASCII-case-insensitively and values case-sensitively. Fixed arrays retain parser terms, and matching adds no per-candidate allocation or query-result cache.
- `Document.querySelector()`, `Element.querySelector()` and receiver-only `Element.matches()` use the same grammar. Existing type, ID and class matching remains intact; element subtree boundaries, wrapper identity and generation checks are unchanged.
- Tests cover all operators, every CSS whitespace character, vertical tab and a Unicode non-whitespace character whose low byte resembles SPACE, positive/negative and empty-value cases, live mutations through all three APIs, term bounds, malformed operators/quoting, flags and escapes.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo test --locked -p acro-script` passed all 129 tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the workspace and example tests, strict Clippy and local policy checks; the interactive-demo example passed all 206 tests.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` remains absent.
- The focused `attribute_query_selectors_are_bounded_and_shared_by_dom_methods` test passed after the operator change.
- The fresh source reviewer did not rerun tests; it independently traced all operators, limits and matching behavior and made no findings.

### Verification not performed

- No attribute-selector operator benchmark, allocator/RSS measurement or real-page latency measurement was run. Existing query timings predate attribute terms and do not characterize the added per-term value comparisons.
- Render smoke, native pixel, physical-input and browser-interoperability checks were not run because this binding/parser change does not alter rendering or native input routing. Cross-platform runtime and full CSS Level 3 / ES2026 conformance remain unproven.
- Unicode token-separator edge cases are covered; dedicated multi-byte selector-name/value and exact 4,096-byte boundary cases remain untested. The general source and term limits are covered.

### Before/after, limits and stop point

- Before this slice, the three trusted-fixture selector APIs handled attribute presence and exact values only. They now also handle token, dash-match, prefix, suffix and substring operators while observing current attribute mutations.
- Attribute flags, string escapes, selector lists, combinators, pseudo-selectors, namespaces, CSSOM, external-page scripts and full DOM/WebIDL conformance remain unsupported. This is not general CSS or browser conformance.
- The source commit has a clean fresh review. The earlier docs finding is corrected and its correction is reviewed. The current docs/handover changes need an exact-commit review before any following implementation commit.

### Next bounded target — trusted-fixture `Element.closest()` subset

Add `Element.closest(selectors)` over the existing bounded simple-compound parser. Starting with the receiver, walk parent elements and return the nearest matching existing wrapper; include the receiver in matching and stop at the document root. Return `null` when no element in that chain matches. Reuse current argument conversion, selector input/term caps, error mapping, selector semantics, owner-thread and generation validation, and the wrapper identity cache. Keep the walk allocation-free with bounded traversal. Consult the current DOM Standard `Element.closest()` contract before editing. Cover receiver and ancestor hits, nearest-of-multiple matches, no match, live attribute changes, generic/specialized wrappers, malformed/out-of-subset selectors, input bounds, Symbols, wrong-kind receivers and stale generations. Do not widen selector grammar or add query-result retention in this target.

### Invariants and PR / CI constraints

- Preserve one simple compound, optional type/universal terms, exact ID/class semantics, ASCII-insensitive type and HTML attribute-name matching, case-sensitive attribute values, fixed stack storage, owner-thread execution, source/term bounds, generation checks and zero query-result retention. `Element.querySelector()` remains descendant-only, `Element.matches()` remains receiver-only, and `Element.closest()` must test the receiver before its element ancestors.
- Update the architecture, DOM evidence, testing, performance, roadmap and handover docs only to the implemented subset. Run focused script tests, `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, formatting, diff checks and `scripts/assert-no-ci.sh`; no render smoke is required unless rendering changes.
- Inspect the complete diff and have a fresh GPT-6 Luna High subagent review every exact commit before creating the next commit.
- Keep `.github/workflows/` absent. Do not push or create a pull request without explicit authorization.

## Historical handover — 2026-10-27 (trusted-fixture `Element.matches()`)

### Repository state and exact-commit reviews

- Branch: `codex/product-readiness-css-js-2026-10-23`. Latest implementation/test commit: `2cc96b41838da29de9b4467f8fe678a43c1f28bd` (`test: initialize specialized matches fixture`), parent `d1d35da13e770312bc9d256dc45d91b470c1ef4c`.
- Source commit `80ffef23aa082d8294fd5f2de6edb4eb6313f563` (`feat: add bounded element matches`), parent `1d90cd77f29e6f9ee6b1180a818ab1ac0cb8cf27`, received a fresh GPT-6 Luna High review. The reviewer found a P2 test-coverage gap: specialized wrappers were not exercised.
- Test commit `d1d35da13e770312bc9d256dc45d91b470c1ef4c` (`test: cover matches on specialized elements`), parent `80ffef23aa082d8294fd5f2de6edb4eb6313f563`, received a fresh review that found the option wrapper was created before attachment and kept its cached generic prototype.
- Corrective test commit `2cc96b41838da29de9b4467f8fe678a43c1f28bd` initializes the select/option relationship before binding and obtains wrappers after binding. A fresh GPT-6 Luna High review of that exact commit against its parent found no actionable findings and confirmed the specialized select/option paths are exercised.
- This handover commit's hash cannot be recorded within itself; the next handover must record it and its exact review outcome. Review every commit with a fresh GPT-6 Luna High subagent before creating the following commit.
- No pull request is attached or otherwise known. Do not push or create a pull request without explicit authorization. Hosted CI is prohibited; keep `.github/workflows/` absent.

### Target pursued and completed

- Added trusted-fixture `Element.matches()` on the shared element prototype. It reuses the bounded simple-compound parser, argument conversion, selector length limits and error mapping used by the query methods.
- Matching reads only the receiver's current type, ID and class values, returns a Boolean, and does not traverse descendants or create a result wrapper/collection. Generic, name-reflecting, select and option wrappers inherit the method; text wrappers do not expose it, wrong-kind calls throw `TypeError`, and stale generations are rejected.
- Added deterministic positive/negative type, ID and class checks; current attribute mutation; receiver-only behavior; generic and specialized wrapper paths; malformed/out-of-subset selectors; term/input bounds; Symbol conversion; wrong-kind and stale-generation coverage.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo test --locked -p acro-script element_matches_tests_only_the_current_receiver_element -- --nocapture` passed after the final fixture correction.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed after the final correction, including workspace and example tests, strict Clippy and local policy checks; all 206 interactive-demo tests passed.
- An earlier full-gate attempt had one timing timeout in `demo::tests::listbox_tab_keyboard_and_pointer_updates_reach_checked_paint`. The exact test passed when rerun with the repository's default toolchain, and subsequent complete gate runs passed.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` remains absent.

### Verification not performed

- No standalone `Element.matches()` benchmark, allocator/RSS measurement or real-page latency measurement was run. Existing `querySelector()` timings do not establish `matches()` throughput.
- Render smoke, native pixel, physical-input and browser-interoperability checks were not run because this binding change does not alter rendering or native input routing.

### Before/after, limits and stop point

- Before this slice, trusted-fixture elements had bounded `Document.querySelector()` and `Element.querySelector()` but no `Element.matches()` method. Elements can now test their own current type/ID/class terms with a Boolean result.
- Selector lists, combinators, attribute selectors, pseudo-selectors, namespaces, escaped identifiers, `closest()`, `querySelectorAll`, `NodeList`, CSSOM and external-page scripts remain unsupported. Full CSS Level 3 / ES2026 conformance, browser interoperability, physical native input, allocator/RSS and real-page latency remain unproven.
- The bounded target is complete and the final test-correction commit passed review. The documentation/handover commit must receive its own fresh exact-commit review before further implementation.

### Next bounded target — attribute presence and exact-value selectors

Extend the shared simple-compound parser with bounded `[attribute]` presence and `[attribute="value"]` exact-value terms, then exercise the same grammar through `Document.querySelector()`, `Element.querySelector()` and `Element.matches()`. Keep values case-sensitive, attribute-name handling ASCII-case-insensitive for the HTML fixture, and escapes, flags, selector lists, combinators, pseudo-selectors and CSSOM out of scope. Use fixed-capacity parser storage; add deterministic positive/negative and combined-selector tests, attribute-name casing, live mutation, malformed quoting, term/input limits, and preserve receiver-only `matches()` behavior. Update architecture, DOM evidence, testing, performance, roadmap and handover only for this subset.

### Invariants and PR / CI constraints

- Preserve the Acrolium-owned parser, bounded source conversion, fixed term arrays, exact ID/class matching, ASCII-insensitive type matching, owner-thread execution, runtime/document generation checks and no query-result retention. `matches()` must inspect only its receiver and include only element candidates.
- Re-read the current handover and relevant architecture/evidence/tests before editing. Run focused tests, `./scripts/check-local.sh`, formatting, `git diff --check` and `scripts/assert-no-ci.sh`; run render smoke if rendering behavior changes. Inspect the complete diff and have a fresh GPT-6 Luna High subagent review every exact commit before creating the next commit.
- Keep `.github/workflows/` absent. Do not push or create a pull request without explicit human authorization.

## Historical handover — 2026-10-27 (trusted-fixture `Element.querySelector()`)

### Repository state and review gate

- Branch: `codex/product-readiness-css-js-2026-10-23`. Latest implementation commit: `864aeadb86ea929266d2ed7c4921a297283d8f99` (`feat: add bounded element querySelector`), parent `b7f1ce077867f28479742716e6afb23a46f56761`.
- A fresh GPT-6 Luna High review of exact source commit `864aeadb86ea929266d2ed7c4921a297283d8f99` against parent `b7f1ce077867f28479742716e6afb23a46f56761` found no actionable findings. The reviewer confirmed element-only exposure, receiver/document-generation checks, subtree traversal, preorder matching and wrapper-cache reuse, and independently passed the focused selector test.
- This handover commit's own hash cannot be recorded within itself; the next handover must record it and its exact review outcome. Review every commit with a fresh GPT-6 Luna High subagent before creating the following commit.
- No pull request is attached or otherwise known. Do not push or create a pull request without explicit authorization. Hosted CI is prohibited; keep `.github/workflows/` absent.

### Target pursued and completed

- Added trusted-fixture `Element.querySelector()` using the existing bounded simple-compound selector grammar, 1,024 UTF-16 code-unit and 4,096 UTF-8 byte caps, error behavior, parser and constant-state descendant cursor.
- Element queries start at the receiver's first child, exclude the receiver and all sibling/outside subtrees, visit current descendants in preorder and return the first matching element wrapper or `null`. They observe ID/class/tree mutations and use the existing generation-scoped wrapper cache. Generic element wrappers now inherit an element prototype; text wrappers remain on the base node prototype, and a non-element receiver throws `TypeError`.
- Added runtime tests for receiver/ancestor/sibling exclusion, nested descendant order, no match, live attribute and appended-node changes, stable wrapper identity, stale generations, non-element receivers, malformed and out-of-subset selectors, limits and Symbol conversion. Updated the existing input-prototype test for the new Element layer.

### Verification actually performed

- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script element_query_selector_matches_only_current_descendants_in_tree_order` passed.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 127 tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 after the final source change, including workspace/example tests, strict Clippy, formatting and local policy gates; the interactive demo suite had 206 passing tests.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that render traces match fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` remains absent.

### Verification not performed

- No separate Element query benchmark, allocator/RSS or real-page latency measurement was run. The method reuses the measured cursor, but Document-query timings do not establish Element-query latency.
- Native pixel, physical-input and browser-interoperability checks were not run because this binding change does not alter rendering or native input routing.

### Before/after, limits and stop point

- Before this slice, only `Document.querySelector()` had the trusted-fixture selector subset. Element wrappers can now search only their own current descendants without exposing text nodes to the method or traversing outside the receiver's subtree.
- Selector lists, combinators, attribute selectors, pseudo-selectors, namespaces, escaped identifiers, `querySelectorAll`, `NodeList`, `matches()`, CSSOM and external-page scripts remain unsupported. Full CSS Level 3 / ES2026 conformance, browser interoperability, physical native input, allocator/RSS and real-page latency remain unproven.
- The bounded target is complete and the exact source commit passed review. The documentation/handover commit must receive its own fresh exact-commit review before implementation resumes.

### Next bounded target — trusted-fixture `Element.matches()` subset

Expose `Element.matches(selector)` using the existing simple-compound parser, input caps and error mapping. Match only the receiver element against current type, ID and class values; return a Boolean without traversing or allocating a result collection. Keep text/non-element receivers, selector lists, combinators, attributes, pseudo-selectors, `closest()`, CSSOM and external-page scripts outside this slice. Add deterministic tests for positive/negative type, ID and class matching, current mutations, generic and specialized element wrappers, stable receiver behavior, wrong-kind calls, stale generations, malformed syntax, input bounds and Symbol conversion. Update the runtime architecture, DOM evidence, testing, performance, roadmap and handover only for the implemented subset.

### Invariants and PR / CI constraints

- Preserve the Acrolium-owned bounded selector parser, fixed term arrays, exact ID/class matching, ASCII-insensitive type matching, owner-thread execution, runtime/document generation checks and no query-result retention. `matches()` must inspect only its receiver and must not include text nodes as match candidates.
- Re-read the current handover and relevant architecture/evidence/tests before editing. Run focused tests, `./scripts/check-local.sh`, formatting, `git diff --check` and `scripts/assert-no-ci.sh`; run render smoke if rendering behavior changes. Inspect the complete diff and have a fresh GPT-6 Luna High subagent review every exact commit before creating the next commit.
- Keep `.github/workflows/` absent. Do not push or create a pull request without explicit human authorization.

## Historical handover — 2026-10-27 (bounded `Document.querySelector()` and linear tree scan)

### Repository state and review gate

- Branch: `codex/product-readiness-css-js-2026-10-23`. Source head: `96162f3ce1bfff3e8342eafccbe6ec61dc25c8ef` (`perf: keep selector scans linear on deep trees`), parent `f00796b7e969997dacd1f9842eb4ebb6fe706a76`.
- Feature commit `f00796b7e969997dacd1f9842eb4ebb6fe706a76` (`feat: add bounded document querySelector`), parent `60a99a1d5f3901d51a273f5568d35070bd948f3b`, received a fresh GPT-6 Luna High review with no actionable findings.
- The exact review of `96162f3ce1bfff3e8342eafccbe6ec61dc25c8ef` against its actual parent `f00796b7e969997dacd1f9842eb4ebb6fe706a76` initially questioned whether the deep-comb benchmark target was shallow. Follow-up verification of `Document::append_child` tail insertion and the nested tree order established that the target is the root's trailing sibling, visited after the complete 1,024-level subtree. The reviewer withdrew the finding and confirmed no remaining concrete issue. The cursor's nested/sibling transitions and empty-boundary behavior were also reviewed.
- No pull request is attached or otherwise known. Do not push or create a pull request without explicit authorization. Hosted CI is prohibited; keep `.github/workflows/` absent.

### Target pursued and completed

- Added trusted-fixture `Document.querySelector()` for one simple compound over existing document descendants: optional type or universal selector plus up to 32 unescaped ID and 32 class terms. The result is the first matching element in tree order or `null`; live class/ID/tree mutations are visible and existing generation-scoped wrappers are reused.
- The implementation caps selector input at 1,024 UTF-16 code units and 4,096 UTF-8 bytes, parses into fixed stack arrays, and documents the unsupported selector grammar. Invalid/out-of-subset input throws an Error named `SyntaxError`, length excess throws `RangeError`, and this runtime still has no `DOMException`.
- The exact feature review found an avoidable quadratic walk on deep comb-shaped documents. Commit `96162f3` replaced repeated parent climbing with a constant-state cursor that advances across each tree edge a bounded number of times. It adds a checked deep-comb benchmark for both last-node match and no-match cases.

### Verification actually performed

- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo test -p acro-script document_query_selector_matches_bounded_simple_compounds_in_tree_order` passed after both the feature and traversal correction; the correction reviewer independently passed this focused regression.
- `LC_ALL=C CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 after the traversal correction, including workspace and example tests, strict Clippy, formatting, and local policy gates; the interactive demo suite had 206 passing tests.
- `LC_ALL=C CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that render traces match fixtures. `LC_ALL=C cargo fmt --all -- --check`, `git diff --check`, and `LC_ALL=C ./scripts/assert-no-ci.sh` passed.
- Three final optimized benchmark runs on arm64 Darwin measured 46.1–46.8 μs/query for a last-node hit and 86.7–87.3 μs/query for no match in a 4,096-button document. A 1,024-level comb with 2,048 descendants measured 19.4–19.6 μs/query for a last-node hit and 15.9–16.4 μs/query for no match. Each case ran 8,192 queries and checked its expected result; measurements include QuickJS evaluation and JavaScript-loop overhead, not allocator/RSS or real-page latency.
- No native pixel smoke was run because rendering output did not change.

### Before/after, limits and stop point

- Before this slice, the trusted script bridge had `getElementById` but no selector API. It now supports the bounded simple-compound `Document.querySelector()` contract with immediate tree/ID/class mutation visibility, stable generation-scoped wrapper identity, and a scan that does not repeatedly climb ancestors on deep trees.
- Selector lists, combinators, attribute selectors, pseudo-selectors, namespaces, escaped identifiers, `querySelectorAll`, `Element.querySelector`, `matches()`, CSSOM and external-page scripts remain unsupported. Full CSS selector/DOM conformance, full CSS Level 3 / ES2026 conformance, physical native input, browser interoperability, allocator/RSS and real-page latency remain unproven.
- The bounded target is complete and both exact source commits have been reviewed. The handover commit itself must receive a fresh GPT-6 Luna High review before the next implementation commit; record its hash in the following handover because a commit cannot embed its own hash.

### Next bounded target — trusted-fixture `Element.querySelector()` subset

Expose `Element.querySelector(selector)` on existing trusted-fixture element wrappers using the same simple-compound parser, selector/code-unit limits, errors and linear cursor as `Document.querySelector()`. Search only the receiver's descendants in tree order; exclude the receiver itself and all siblings/outside nodes; return the first matching wrapper or `null`. Reflect current descendants and class/ID mutations on each call.

Add deterministic coverage for receiver exclusion, deep and shallow descendants, sibling exclusion, first-match tree order, no match, mutation visibility, stable wrapper identity, stale generations, invalid/out-of-subset selectors and input bounds. Keep `querySelectorAll`, `NodeList`, `matches()`, pseudo-state matching, CSSOM and external-page scripts out of scope. Update architecture, DOM evidence, roadmap, performance and testing claims only for the implemented subset.

### Invariants and PR / CI constraints

- Reuse the bounded Acrolium-owned selector representation and allocation-free cursor. Preserve owner-thread execution, tree preorder, runtime/document generation validation, weak wrapper identity, selector term/string caps and constant traversal state. `Element.querySelector()` must never test the receiver itself or traverse outside its subtree.
- Read the current handover, JavaScript runtime architecture, DOM binding evidence, DOM/script tests, `Document` node-link APIs and the DOM Standard `ParentNode.querySelector()` contract before editing. Run focused tests, `./scripts/check-local.sh`, `./scripts/render-smoke.sh`, formatting, `git diff --check` and `scripts/assert-no-ci.sh`. Inspect the complete diff and have a fresh GPT-6 Luna High subagent review each exact commit before creating the next commit.
- Keep `.github/workflows/` absent. Do not push or create a pull request without explicit human authorization.

## Historical handover — 2026-10-27 (object-position keyword subset)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- `b10cae1` (`style: support object-position keywords`) is the source head for this handover. A fresh GPT-6 Luna High review of exact commit `b10cae14688d113647d1ac1a6c9fbd4821d95236` found no actionable findings.
- `bff72e1` (`docs: clarify object-position handover history`) is the preceding handover commit; its fresh GPT-6 Luna High exact-commit review found no actionable findings. It records that `35c901d` had a P2 for omitting its identity, `3ac9bdd` attempted to fix it but retained the same gap, and `bff72e1` correctly identifies both. Do not repeat that handover-history omission.
- The prior source baseline `5e8dc29` and earlier docs commit `f02bc9a` received fresh reviews. The source review found no actionable findings; the docs review found no actionable findings and documented the object-position subset and record-size cost requested by the `25ceabb` review.
- This update records the completed keyword slice and next bounded target. Review this exact handover commit with a fresh GPT-6 Luna High agent before producing the next implementation commit.
- No pull request exists. Do not push or create one without explicit authorization.

### Target pursued and completed

- Decoded raster `<img>` `object-position` accepts case-insensitive `left`, `right`, `top`, `bottom` and `center` as a single keyword or in a two-keyword pair that assigns separate axes in either order. `center` fills the other axis; `center center` is accepted. Two horizontal or two vertical directions are rejected.
- Accepted keywords map into the existing percentage-based `ObjectPosition`; parser/cascade and paint geometry/UV tests cover the axis mapping, reversed order, one-keyword defaults, clipping and unchanged full image/link hit bounds. The source adds no per-node fields, retained allocations or renderer vertices.
- CSS object-fit evidence, architecture, roadmap, testing strategy and min/max sizing docs now state the supported keyword subset and remaining gaps. They cite the CSS Values Level 3 position grammar used by CSS Images Level 3.

### Verification actually performed

- Focused tests passed: 2 style object-position tests, 5 paint object-position tests and 4 layout object-fit tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh` exited 0 with 230 style, 206 layout, 56 paint and 198 interactive-demo tests passing, plus workspace checks and strict Clippy.
- `CARGO_NET_OFFLINE=true scripts/render-smoke.sh` matched its trace fixtures. `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh` passed; `.github/workflows/` remains absent.
- `CARGO_NET_OFFLINE=true scripts/native-render-smoke.sh`, run with the user's authorized host app access, matched all nine checked-in RGB baselines plus the zoomed-overlay and block-scroll probes. Tracked evidence was unchanged. The current native fixture uses percentage positions, so there is no keyword-specific native screenshot.
- The fresh exact review of `b10cae1` found no actionable findings and confirmed W3C axis semantics, subset documentation, unchanged hit bounds and no new retained allocation.

### Verification not performed

- A native screenshot that uses the newly accepted keyword spellings, native physical input, browser interoperability, Windows/Linux runtime, allocator/RSS or latency measurement, broad accessibility behavior, or complete CSS 3.0 / ES2026 conformance.

### Before/after observations

- Before `b10cae1`, `object-position` accepted percentages only. After it, common edge/center keywords resolve to the same percentage representation and produce deterministic crop/placement results without changing the element box or hit regions.
- Full local checks, render traces, native baseline/probe capture and exact review pass. The native image fixture does not yet include keyword syntax.

### Known limitations / risks

- Mixed keyword/percentage pairs, lengths, three/four-component edge-offset forms and `calc()` remain unsupported. Only decoded raster `<img>` is covered; this bounded subset is not general replaced-element or browser conformance.
- Native runtime, cross-platform behavior, process memory effects and latency remain unverified or unmeasured. The current bounded position representation adds no storage beyond the previously measured `ComputedStyle` and `ImageFragment` fields.

### Why this bounded target ended

- The common one/two-keyword forms are implemented, deterministic geometry and UV behavior is covered, docs match the parser, the full local/native checks pass and the exact source review found no actionable findings. Continue the broader readiness goal with a small extension of the same standards grammar.

### Next bounded target

Add the unambiguous two-value mixed percentage/keyword forms in the CSS Values Level 3 `<position>` grammar while retaining the existing percentage representation: an initial horizontal keyword (`left`, `center`, or `right`) followed by a percentage sets the horizontal keyword and vertical percentage; a percentage followed by a vertical keyword (`top`, `center`, or `bottom`) sets the horizontal percentage and vertical keyword. Preserve out-of-range finite percentages and axis semantics. Keep vertical keywords in first position with a percentage second, horizontal keywords in second position with a percentage first, lengths, three/four-component edge-offset forms and `calc()` unsupported in this slice. Add parser/cascade and paint UV/hit tests for all axis assignments, `center` ambiguity, case handling, out-of-range values, invalid orientations and atomic omission.

### Invariants and planned sequence

- Preserve percentage behavior, all current keyword mappings and keyword-only order flexibility, the centered initial value, non-inheritance, clipping, finite-extreme handling, unresolved placeholders, full element/image/link hit bounds and the six-vertex quad.
- Resolve supported mixed pairs into the existing two-percentage `ObjectPosition`; do not add record fields, per-node allocations or renderer vertices.
- Recheck CSS Values Level 3 `<position>` and CSS Backgrounds Level 3 `background-position` before editing. Inspect the parser in `crates/acro-style/src/css.rs`, cascade tests in `crates/acro-style/src/lib.rs` and geometry/UV tests in `crates/acro-paint/src/lib.rs`. Test both valid axis-oriented mixed forms and invalid reversed/same-axis forms.
- Update CSS object-fit evidence, architecture, roadmap, testing strategy and min/max sizing evidence to match only the implemented forms. Keep native screenshot claims limited to the actual percentage-based fixture.
- Run focused style/paint/layout tests, `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh`, `CARGO_NET_OFFLINE=true scripts/render-smoke.sh`, native render smoke when available, formatting, `git diff --check` and `scripts/assert-no-ci.sh`.
- Inspect the complete diff and have a fresh GPT-6 Luna High agent review every exact commit before creating the next commit. Record findings and fixes in the following handover.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (out-of-range object-position percentages)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- `35c901d` (`docs: record object-position percentage handover`) is the preceding handover commit. It updates the CSS object-fit evidence, render-pipeline architecture, testing strategy, roadmap and min/max sizing evidence for the one/two finite-percentage subset, and records the completed source slice plus next target.
- `3ac9bdd` (`docs: complete object-position handover`) is the reviewed correction commit. It identifies `35c901d` and records the review finding and correction; a fresh GPT-6 Luna High review of exact commit `3ac9bdd380b0c67cebde3aa157007350201d7ff0` found one P2 because `35c901d` was still mislabeled current and `3ac9bdd` was not identified. This update corrects those labels; the reviewer found no other actionable issue.
- `5e8dc29` (`style: expand object-position percentages`) is the source baseline for this handover. Its fresh GPT-6 Luna High exact-commit review found no actionable findings. The prior source commit `25ceabb` and handover commit `f02bc9a` were also reviewed before this continuation; the handover review found no actionable findings and `f02bc9a` resolved the syntax-limit and record-size requests from the `25ceabb` review.
- A fresh GPT-6 Luna High review of exact commit `35c901d3a026a6d0bc1b61468044b72545efd294` found one P2 handover-completeness issue: the plan omitted its own commit identity and summary. Commit `3ac9bdd` attempted to correct it; review of that exact commit found the prior commit was still mislabeled and the correction itself was still omitted. This update records both commit identities and the complete finding chain. It must receive a fresh exact-commit review before implementation work produces another commit.
- No pull request exists. Do not push or create one without explicit authorization.

### Target pursued and completed

- Decoded raster `<img>` `object-position` now accepts one or two finite percentage components, with no 0%–100% range restriction. One percentage sets horizontal position and defaults vertical position to 50%; two values set both axes. The initial value remains `50% 50%`, and the property remains non-inherited.
- Paint keeps the prior path for in-range positions. For out-of-range values it clips the positioned image to the content box and derives matching source UVs without changing element/image/link hit bounds. Finite extreme values produce finite geometry. No fields, renderer vertices, per-node allocations or retained record sizes were added in this slice.
- `docs/evidence/css-object-fit.md`, the render-pipeline architecture, testing strategy, roadmap and min/max sizing evidence now describe the actual bounded syntax and tested behavior.

### Verification actually performed

- Focused tests passed: 2 style object-position tests, 4 paint object-position tests and 4 layout object-fit tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh` passed on `5e8dc29`, including the workspace, 206 layout tests, 55 paint tests, 198 interactive-demo tests and strict Clippy.
- `CARGO_NET_OFFLINE=true scripts/render-smoke.sh`, `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh` passed. No hosted workflow was added.
- A fresh GPT-6 Luna High exact-commit review of `5e8dc29` found no actionable findings and confirmed the clipping, UV, finite-extreme, hit-bound and allocation contracts.
- Native smoke was not rerun in this follow-up. The earlier attempt failed before capture when LaunchServices returned `-10822`; no current native appearance claim is made.

### Verification not performed

- Current-head native image appearance or renderer integration, native physical input, browser interoperability, Windows/Linux runtime, allocator/RSS or latency measurement, broad accessibility behavior, or complete CSS 3.0 / ES2026 conformance.

### Before/after observations

- Before `5e8dc29`, parsing accepted one/two finite percentages only in range. After it, negative and greater-than-100% values select clipped source regions; a single percentage positions horizontally with vertical centering. Existing in-range output and full element/hit bounds remain covered.
- The complete local gate and deterministic render traces pass. Native pixels and physical input remain unobserved for these changes.

### Known limitations / risks

- `object-position` keywords, lengths, three/four-component edge-offset forms and `calc()` remain unsupported. The behavior is a bounded CSS Images Level 3 subset for decoded raster `<img>` elements, not general replaced-element or browser conformance.
- Native capture, cross-platform runtime, whole-process memory effects and latency remain unverified or unmeasured. The object-position fields added in the prior slice remain 8 bytes each in the measured `ComputedStyle` and `ImageFragment` records; this percentage-expansion slice adds no further storage.

### Why this bounded target ended

- The planned percentage grammar and clipping extension is implemented, locally verified and exact-commit reviewed. Relevant documentation is current. Continue the broader product-readiness goal with another small, independently verifiable CSS or interaction slice.

### Next bounded target

Extend decoded raster `<img>` `object-position` with the common `left`, `right`, `top`, `bottom` and `center` keywords. Start with single-keyword and two-keyword forms; permit either order when one keyword selects each axis, and resolve `center` to the other axis. Map accepted forms to the existing percentage representation so defaults, cascade, paint, hit bounds, memory size and renderer geometry remain unchanged. Keep mixed keyword/percentage pairs, lengths, three/four-component edge-offset forms and `calc()` unsupported unless source/spec inspection demonstrates a small safe extension. Verify the accepted subset against the current CSS Images/CSS Values position grammar, and test horizontal/vertical single-keyword defaults, both keyword orders, center combinations, duplicate-axis rejection, cascade behavior and equivalent paint/UV results.

### Invariants and planned sequence

- Preserve one/two finite percentage behavior, including out-of-range clipping, finite extreme handling, `50% 50%` initial value, non-inheritance, element and hit bounds, unresolved-image placeholders and the six-vertex image quad.
- Map keywords into the existing two-percentage `ObjectPosition`; do not add per-node fields, retained allocations or renderer vertices. Keep unsupported mixed forms atomic and documented.
- Inspect the existing parser in `crates/acro-style/src/css.rs`, computed-style defaults and cascade tests, paint alignment/UV tests in `crates/acro-paint/src/lib.rs`, and the W3C position grammar before editing. Add deterministic style/cascade and paint tests for every accepted token pattern and rejected ambiguous/unsupported forms.
- Update the CSS object-fit evidence, architecture, roadmap and testing strategy only to the syntax actually implemented. Record native smoke outcome accurately; don't claim appearance or input acceptance without a successful observation.
- Run focused style/paint/layout tests, `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh`, `CARGO_NET_OFFLINE=true scripts/render-smoke.sh`, formatting, `git diff --check` and `scripts/assert-no-ci.sh`. Attempt the native smoke when available and report failure/success at the correct evidence level.
- Inspect the complete diff and have a fresh GPT-6 Luna High subagent review each exact commit before creating the next commit. Correct actionable findings in a separate reviewed commit and update this handover with exact outcomes.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (bounded object-position percentages)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- `19ee630` (`style: support object-fit scale-down`) and `25ceabb` (`style: support object-position percentages`) are the latest source commits. Fresh GPT-6 Luna High exact-commit reviews examined both. The `25ceabb` review found no geometry or behavior defect and confirmed paint propagation, source UVs, hit bounds and default behavior; it raised a medium documentation request to state the deliberately limited syntax and a low request to record the two added `f32` fields' measured storage costs. This handover resolves both requests. The next syntax-expansion commit still needs a fresh exact-commit review before any later commit.
- Earlier object-fit review history remains in preceding handovers: `a37bc60`'s stale-plan finding was corrected in `1dab44f`; `2708172` and `7df5ac5` clarified the scale-down test plan; `77bfd62`'s mixed-axis geometry risk was addressed by `64c7045`. Those fixes received fresh exact-commit reviews.
- No pull request exists. Do not push or create one without explicit authorization.

### Target pursued and completed

- Decoded raster `<img>` supports the bounded CSS Images Level 3 `object-fit:fill|contain|cover|none|scale-down` values and an `object-position` subset accepting exactly two finite percentages in the inclusive 0%–100% range, initially `50% 50%` and non-inherited. The supported position subset is narrower than the standard `<position>` grammar.
- Object positioning offsets each concrete object by `(content size - object size) × percentage / 100`. Paint clips overflow to the content box and derives corresponding source UVs. The `fill` geometry, full element/image/link hit rectangles, unresolved-image placeholder and six renderer vertices remain unchanged.
- The 32×16 fixture covers non-centered contain and scale-down placement, bottom-aligned cover cropping and mixed-axis `none` crops. Style, layout and paint tests cover defaults, cascade, geometry, UVs and hits.

### Verification actually performed

- Focused style object tests (4), layout object-fit tests (4) and paint object-fit tests (4) passed.
- The first `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh` run had one interactive-demo worker timeout (197/198 passed); that test passed in isolation. A full rerun passed, including all 198 demo tests and strict Clippy.
- The first render smoke showed only the expected new default `object_position: 50% 50%` trace field. After regenerating the three affected traces, removing only that field produced empty diffs against the prior fixtures. `CARGO_NET_OFFLINE=true scripts/render-smoke.sh` then passed. Formatting, `git diff --check` and `scripts/assert-no-ci.sh` passed; `.github/workflows/` remains absent.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench flex_layout` measured `ComputedStyle` at 320 bytes versus 312 on the parent and `ImageFragment` at 72 versus 64. At 65,536 nodes, each added two-`f32` field represents up to 512 KiB of record payload (style plus image-fragment upper case: 1 MiB); spare capacity and allocator metadata are excluded. No latency or whole-process memory claim is made.
- `scripts/native-render-smoke.sh` failed before capture because LaunchServices returned `kLSServerCommunicationErr` (-10822). No updated native appearance or renderer integration is claimed.

### Verification not performed

- Native screenshot/render integration after `object-fit` and `object-position`, native physical input, browser interoperability, Windows/Linux runtime, whole-process memory and latency effects, broad accessibility behavior, and complete CSS 3.0 / ES2026 conformance.
- This is a bounded decoded-raster CSS subset, not full browser readiness or broad standards conformance.

### Before/after observations

- Before `19ee630`, `scale-down` was ignored; after it, the 32×16 image selects 32×16, 16×8 or 32×16 in the tested boxes. Before `25ceabb`, non-default `object-position` was ignored; after it, supported in-range two-value positions change object placement or selected source UVs without changing element or hit bounds.
- Normalized render traces match after the fixture schema update. Native visual output is not claimed because this environment could not run the capture app.

### Known limitations / risks

- Only decoded raster `<img>` is covered. The current `object-position` parser accepts exactly two finite 0%–100% percentages; keywords, lengths, one/three/four components, out-of-range values and `calc()` remain unsupported. Other replaced elements and rounded image-content clipping remain unsupported; native and cross-platform behavior remains unverified.
- `ObjectPosition` adds 8 bytes to each measured `ComputedStyle` and `ImageFragment` record on Apple arm64 with Rust 1.95.0. The resulting record-payload upper bound is documented; allocator/RSS and latency effects are unmeasured.
- The fresh exact review accepted `25ceabb`'s geometry and defaults, with the syntax-limit and storage-documentation requests resolved here. The next syntax-expansion implementation needs its own exact-commit review.

### Why this bounded target ended

- The bounded positioning value is implemented across parser, cascade, layout, paint, hit testing and UV propagation. Focused checks, the full local gate, render smoke, format and policy checks pass; field sizes are measured. The exact review accepted the geometry and defaults, and this documentation records its two requests. Native capture could not run. Continue with the next bounded CSS slice.

### Next bounded target

Expand decoded raster `<img>` `object-position` parsing to accept one or two finite percentage components, including values outside 0%–100%, as a bounded next slice of CSS Images Level 3 `<position>`. A single percentage sets the horizontal position and defaults vertical position to 50%; two values set horizontal and vertical. Keep it non-inherited with the initial value `50% 50%`. Preserve finite, deterministic geometry for large magnitudes and retain current placement/UV/hit behavior for all existing in-range two-value cases. This slice does not claim keyword, length, `calc()` or full grammar support.

### Invariants and planned sequence

- Confirm current parser and paint behavior in `crates/acro-style/src/css.rs`, style/cascade tests, `crates/acro-paint/src/lib.rs`, layout fragment propagation and WGPU UV tests. Read the CSS Images Level 3 `object-position` grammar and confirm percentage position semantics before editing.
- Add parser/cascade tests for single-value horizontal positioning with a centered vertical default, two-value positions, finite out-of-range values, preserved initial/default and non-inheritance. Add geometry/UV tests for out-of-range placement across contained and overflowed objects, including very large finite percentages; assert no NaN/infinite emitted coordinates and unchanged complete element/hit bounds.
- Preserve all currently supported in-range results, `fill`, unresolved placeholders, clipping and source UV contracts, invalid-geometry handling and six renderer vertices. Do not add keywords, lengths, `calc()`, other replaced elements or full grammar claims in this slice. Avoid new per-node fields or allocations.
- Update CSS object-fit evidence, architecture, roadmap and testing docs to describe the expanded bounded subset and remaining syntax gaps. Carry forward native-launch limitation; make no latency claim without a relevant benchmark.
- Run focused style/layout/paint tests, `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh`, `CARGO_NET_OFFLINE=true scripts/render-smoke.sh`, `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh`. Attempt native smoke if the app launch service is available and record the actual result.
- Have a fresh GPT-6 Luna High subagent review each exact commit before creating the next commit. Record its findings and any fixes in the following handover.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (tabindex ordering and native acceptance attempt)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Head before this handover: `8e3213a` (`docs: add native acceptance first steps`), parent `33ae010` (`docs: record tabindex prefix verification`).
- No pull request exists; do not push or create one without explicit authorization.

### Target pursued and completed

- Added bounded sequential `tabindex` ordering for the interactive demo's existing focus candidates. Positive values sort before DOM-order defaults, equal values retain DOM order, negative values leave sequential traversal while preserving pointer focus, and radio groups contribute one stop using their checked eligible member or first eligible fallback. Only that representative's value orders the stop; radio arrow navigation remains in DOM order.
- `2b533990758649811ca4b00dfc2fbd506a6d09e9` implements the behavior and reusable order-index scratch. A fresh GPT-6 Luna High exact-commit review found no actionable implementation findings.
- `d4445d1` clarified the representative-only radio policy and added checked/fallback and mixed-value coverage. Its fresh GPT-6 Luna High review found no actionable findings.
- `60fe460` updated the architecture, roadmap and evidence statements after implementation. Its fresh review flagged wording that could imply all digit-suffixed values were parse errors. The HTML integer parsing algorithm confirms that the supported parser consumes a digit prefix and ignores a later non-digit.
- `e455cac45d81a2c63e15824de43aa5e7f8ad48b3` added a regression for `tabindex="1trailing"` and clarified the docs. Its fresh GPT-6 Luna High review confirmed the parser/docs match the standard and requested that the next handover record the regression's verification; `33ae010` does so.
- `33ae010` records the prefix-test verification and adds concrete first steps for native acceptance. Its fresh GPT-6 Luna High review requested exact source/test locations and command names; `8e3213a` adds them.
- `8e3213a` records those native acceptance steps. Its fresh GPT-6 Luna High exact-commit review found no actionable findings.
- The current packaged-preview attempt is recorded in [native interaction evidence](../evidence/native-interaction-2026-10-25.md): packaging and LaunchServices launch succeeded, CUA saw Acrolium Preview running, and CUA binding timed out both by bundle identifier and app path. No screenshot or input action was observed.
- This handover update records the accepted evidence and selects the next bounded source target; its commit and review must be recorded in the following handover update.

### Verification actually performed

- The focused `tabindex_orders_supported_candidates_and_keeps_dom_order_for_ties_and_defaults` test passed after it gained the digit-prefix case.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh` exited 0 on `e455cac`, including workspace checks/tests, 187 interactive-demo tests, two native-render tests and strict Clippy.
- `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh` passed on the correction. Render smoke was not run because it changes no rendering behavior.
- `./scripts/package-preview-macos.sh` passed on `8e3213a`, including bundle validation and ad-hoc signing. `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned success, and CUA inventory reported the app running.
- CUA app binding timed out after 45 seconds when addressed by `dev.acrolium.preview`, and again after 45 seconds using the absolute `.app` path. No UI, screenshot, or input action was observed; application launch alone is not interaction acceptance.
- The new reusable `u32` order-index vector adds at most 256 KiB of logical scratch at 65,536 nodes; all focus-index scratch is at most 1,572,864 bytes before vector headers, capacity slack and allocator overhead.

### Verification not performed

- Native keyboard/pointer acceptance of the current tabindex implementation, physical device delivery, Windows/Linux runtime, allocator/RSS measurement, external-page behavior, full accessibility verification, or complete CSS 3.0/ES2026 conformance.
- Current-head packaged-preview interaction acceptance: launch succeeded, but the CUA bridge could not bind to the running app. No native input result is claimed.

### Before/after observations

- Before `2b53399`, the supported candidate set traversed in DOM preorder without using `tabindex`. After it, supported candidates use positive-value ordering, DOM-order ties and default order; negative values are skipped by sequential traversal but retain pointer-focus routing. Radio groups still occupy one stop, and arrow-key order does not change.
- The parser's existing digit-prefix behavior is now explicit and covered: `1trailing` orders as positive one, while a value with no digit prefix uses default order. The focused regression and full local gate pass; no current-head native input result is claimed.

### Known limitations / risks

- Focusability is still limited to the demo's rendered links and supported controls. The slice does not add arbitrary-element focusability, `tabindex` reflection, public focus APIs, shadow scopes, platform preferences or an accessibility tree.
- The repository remains far from complete CSS 3.0, ES2026 or production-browser readiness.

### Why this bounded target ended

- The bounded ordering behavior is implemented, locally verified and reviewed. The packaged preview launched, but the available CUA bridge failed before observation or input; record this as an environment limitation and continue with a deterministic source target.

### Next bounded target

Add keyboard defaults for collapsed display-size-one single-selects by reusing the existing bounded focus candidate and worker selection paths. Keep the supported subset explicit: include enabled size-one selects in sequential focus, honor correlated uncanceled keydown for ArrowUp/ArrowDown/Home/End, skip disabled options, update the existing selectedness sidecar, and dispatch `input` then `change` only when the selected option changes. Preserve current visible-listbox behavior, option eligibility, cancellation, stale-generation checks and worker queue bounds. Keep popup UI, multiple selects, PageUp/PageDown and physical native input outside this slice. Update the select interaction evidence, architecture, roadmap and trusted demo fixture/tests with observed limits.

### Invariants and planned sequence

- Keep positive ordering bounded by the document node cap and reuse scratch. Preserve DOM-order ties, default/missing/parse-error/zero ordering, digit-prefix parsing, negative-value pointer focus, one representative per radio group and DOM-order radio arrows.
- Preserve the current visible-listbox behavior, selectedness sidecar ownership, disabled-option skipping, keydown cancellation, `input`/`change` order and bounded worker queues while adding collapsed-select keyboard defaults.
- Distinguish deterministic tests, renderer pixel smoke, synthetic native-app input and physical device acceptance; do not promote one as evidence for another.
- First inspect `page_focus_kind_for_node`, `focused_listbox_target`, `listbox_key_option_index`, the `BrowserTaskEvent::KeyDown` default path, and the integrated listbox tests in `crates/acro-platform-macos/examples/interactive_demo.rs` and `crates/acro-browser/src/task_runner.rs`. Add a distinct size-one fixture and regressions for focus order, disabled options, no-op boundaries, canceled keydown, selectedness snapshot and event ordering. Run focused tests followed by `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh`, `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh`.
- For every commit, inspect the complete diff and have a fresh GPT-6 Luna High subagent review its exact commit before making the next commit.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization.

### Recommended first actions

1. Read the select subset in [DOM/HTML architecture](../architecture/02-dom-and-html.md), [listbox interaction evidence](../evidence/select-listbox-interaction.md), [browser task-queue evidence](../evidence/browser-task-queue.md) and [interactive-demo evidence](../evidence/interactive-demo.md). Confirm the current supported size-one defaults and disabled-option rules against the HTML Standard before extending them.
2. Inspect `page_focus_kind_for_node`, `focused_listbox_target`, `listbox_key_option_index`, `listbox_typeahead_option_index`, the `BrowserTaskEvent::KeyDown` default path and tests in `crates/acro-platform-macos/examples/interactive_demo.rs` and `crates/acro-browser/src/task_runner.rs`.
3. Add a distinct size-one fixture and deterministic regressions; then run the focused cases and the local gate listed above. Keep popup UI unsupported and document it accurately.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (completed scrollbar work and planned tabindex ordering)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Head before this handover: `38a12f4` (`docs: plan bounded tabindex ordering`), parent `8e5038d437e5ca3482cdc8b61a90f264a1ccf348`.
- Existing PR: none; do not push or create one without explicit authorization.

### Target pursued

Make the supported hovered vertical scrollbar for one eligible non-nested block scrollport operable in the macOS fixture demo. Preserve fixed-capacity retained state, existing textarea/page scrollbar priority, page scroll and focus; reject stale scroll state and cancel capture when its scene or zoom context changes.

### Completed

- `ed897b1a172d13b9c1b9576e903f8fc941c3ebe3` (`interaction: operate block scrollbars`) adds track clicks and captured thumb drags. Its fresh GPT-6 Luna High review found a P2 stale-capture risk on keyboard zoom/rebuild and a P2 handover statement that still called scrollbar operation unsupported; both were addressed by the following work.
- `a0d42977a81edcd26041e1eeef18ce4f6df6c12f` (`interaction: cancel stale scrollbar capture`) centralizes capture cancellation for resize, platform zoom, location changes and full scene rebuilds. Its fresh review found a medium boundary case: keyboard zoom at its limit can be a no-op and bypass rebuild cancellation. It also found low-severity overstatement in the post-cancel pointer-movement coverage description.
- `a329e0e2e6f9c3a9c81b2ccb1bdaae4fd6d23832` (`interaction: cancel scrollbar capture on no-op zoom`) cancels capture at each keyboard zoom-key dispatch and covers a no-op ZoomIn at the configured limit, followed by normal pointer hit testing. It narrows the evidence sentence to match the actual assertions. A fresh GPT-6 Luna High exact-commit review found no actionable findings.
- The scrollbar is now operable for the supported non-nested vertical block port; track click and thumb drag preserve page scroll and focus, movement is rejected for stale document/geometry state, and capture cancellation releases pressed state so later movement is handled normally.
- `8e5038d437e5ca3482cdc8b61a90f264a1ccf348` records the completed scrollbar slice, corrects stale listbox status text, and names current-head native acceptance as the next bounded target. A fresh GPT-6 Luna High review found no actionable findings.
- `38a12f4` updates this plan with the completed native acceptance attempt and bounded `tabindex` target. Its fresh GPT-6 Luna High review found that the radio-group fallback and mixed-`tabindex` policy needed to be explicit; this handover correction addresses both points before implementation.
- The planned packaged-app acceptance was attempted on this head: package build and ad-hoc signature validation passed, the sandboxed LaunchServices open failed with `-10822`, and the authorized outside-sandbox open returned success. CUA inventory reported Acrolium Preview running, but binding by display name and bundle identifier each timed out after 30 seconds. No screenshot, native input, or interaction trace was obtained.
- This handover update commit's identity and review result must be recorded in the next handover update.

### Verification actually performed

- Focused block-scrollbar interaction tests passed: eight capture/operation cases after `a0d4297`; both keyboard-zoom cancellation cases passed after `a329e0e`.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true scripts/check-local.sh` exited 0 on `a329e0e`: workspace checks and tests, 184 interactive-demo tests, two native-render tests, strict Clippy, formatting and local policy checks.
- `CARGO_NET_OFFLINE=true scripts/render-smoke.sh`, `cargo fmt --all -- --check`, `git diff --check` and `scripts/assert-no-ci.sh` passed.
- A fresh GPT-6 Luna High review of `38a12f4` passed its exact-diff check and identified one documentation gap: specify the first-eligible radio fallback when a group has no checked member, define how group-member `tabindex` values affect the single sequential stop, and include regression coverage for both.
- For `a0d4297`, the initial sandboxed native smoke failed at LaunchServices `-10822`; the authorized outside-sandbox rerun passed nine visual baselines and the block-scroll pixel probe with tracked evidence unchanged. This verifies renderer output and the probe offset, not physical scrollbar pointer input.
- For `8e5038d`, `./scripts/package-preview-macos.sh` passed. `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` failed in the sandbox with `-10822` and returned success outside it. CUA saw the app running but both accessibility binding attempts timed out; visual UI acceptance and input delivery were not observed.

### Verification not performed

- Native pointer or keyboard acceptance at the current head, physical trackpad/IME delivery, Windows/Linux runtime, allocator/RSS measurement, external-page behavior, full accessibility verification, or complete CSS 3.0/ES2026 conformance. The native check is limited by the current CUA app-binding timeout; this did not block source-level work.

### Before/after observations

- Before `ed897b1`, block scrollbars could render but could not be operated. After the interaction and cancellation commits, supported block scrollbar clicks/drags update the retained offset without changing page scroll or focus; cancellation works on resize, zoom (including a no-op at its limit), navigation, reload and full rebuild.
- Deterministic interaction tests pass. The outside-sandbox render smoke matched all visual baselines and the block-scroll pixel probe, but it did not synthesize pointer input. The current package launched according to LaunchServices, but the UI bridge did not attach, so no visible or native-input result is claimed.

### Known limitations / risks

- Only one eligible non-nested vertical block scrollport is rendered and operated by the macOS fixture demo. Nested/horizontal block bars, scroll chaining, native pointer acceptance and broader browser compatibility remain unsupported or unverified. CUA binding for native acceptance timed out twice for the packaged preview.
- The repository remains far from complete CSS 3.0, ES2026 or production-browser readiness; passing this slice does not imply broad conformance.

### Why this bounded target ended

- The block-scrollbar slice is implemented, locally verified and reviewed. Native acceptance was attempted as planned, but the desktop bridge could not bind to the launched app; this environment limit is recorded and does not prevent the next deterministic source slice. This is a planned continuation checkpoint, not completion of the user's broader readiness goal.

### Next bounded target

Add bounded `tabindex` ordering for the demo's existing supported focus candidates: positive values sort before default/zero candidates, equal positive values retain DOM order, and negative values leave sequential Tab order while remaining available to existing pointer-focus routing. Preserve one sequential stop per radio group: use its checked eligible member as representative, or the first eligible member in DOM order when none is checked. Only the representative's `tabindex` determines whether and where that stop appears; other group members do not add sequential stops. Keep radio arrow navigation in DOM order. Invalid/missing attributes retain the current native-control default order. Do not make arbitrary elements focusable in this slice; do not add `tabindex` reflection, script focus APIs, shadow scopes or platform-specific focus preferences. Cover forward/backward Tab, positive ties, negative pointer focus, malformed values, hidden/disabled filtering, checked-member selection, unchecked-group fallback and groups whose representative and nonrepresentative members have different positive/negative values; update the scratch bound and evidence. The packaged-app UI bridge timeout is recorded above; continue with deterministic interaction evidence until a usable native bridge is available.

### Invariants to preserve

- Keep scroll offsets finite, clamped and generation-scoped; preserve stationary clips, hit order, hover refresh, independent page axes and textarea priority.
- Keep capture/task state bounded; reject stale generation/revision/port data. Ensure canceled capture cannot leave the primary pointer pressed or consume subsequent normal input.
- Preserve DOM order for ties, radio arrow navigation and omitted/invalid `tabindex` candidates; keep positive-order work bounded by the document node cap and reuse scratch storage.
- Distinguish deterministic tests, renderer pixel smoke, synthetic CUA input and physical device acceptance; do not promote one as evidence for another.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization. Review every commit with a fresh GPT-6 Luna High subagent before making the next commit.

### Recommended first actions

1. Read the [HTML Standard focus-navigation and `tabindex` contract](https://html.spec.whatwg.org/multipage/interaction.html#the-tabindex-attribute), [interactive demo evidence](../evidence/interactive-demo.md), [single-select listbox evidence](../evidence/select-listbox-interaction.md), and inspect `refresh_page_focus_candidates`, `focus_next_keyboard_target`, `page_focus_candidate_index_for` and their current tests in `crates/acro-platform-macos/examples/interactive_demo.rs`.
2. Before editing, define the flat supported-candidate subset, the ordering key, radio-group representative policy and logical scratch-memory bound; preserve candidate storage in DOM order for pointer and arrow-key paths.
3. Add deterministic forward/backward order tests for positive indexes and ties, negative-index omission/pointer focus, malformed or absent values, disabled/hidden filtering, the checked representative and unchecked first-eligible fallback, representative-only ordering when radio members have mixed values, and the documented memory cap. Then run focused tests and the full local gate, render smoke, formatting, diff and no-CI checks.

### Planned commit sequence

1. Implement one coherent sequential `tabindex` ordering slice for existing supported focus candidates, with no arbitrary-element focusability and no public DOM focus API.
2. Run focused and full local verification, check the logical scratch-memory bound, inspect the complete diff and commit only if green.
3. Have a fresh GPT-6 Luna High subagent review that exact commit before creating any follow-up commit. Correct actionable findings in a separate reviewed commit.
4. Keep the broader product-readiness goal active; choose later targets from the remaining CSS/ES2026 and user-interaction gaps.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (textarea scrollbar rendering)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Head before this handover: `e7bf49458cff448eca545729f633166f325e286f` (`fix(interaction): clear textarea scrollbar after capture`).
- Existing PR: none; do not push or create one without explicit authorization.

### Target pursued

Render and operate a vertical scrollbar for an overflowing textarea in the macOS fixture demo. Reuse bounded row-range and scrollbar geometry, keep the overlay clipped to its textarea, route track clicks and thumb drags through internal bounded scroll tasks, preserve page scroll and textarea focus/caret/selection, and retain pointer capture through exit/re-entry until primary release.

### Completed

- `fd68d6b6c68404b203490b6e8ca3b73d240970eb` renders hover-only textarea scrollbar overlays using computed CSS appearance and existing clipping. Its fresh GPT-6 Luna High review found a P2: fractional viewport heights could leave the thumb short of the track end at the last visual row.
- `276cff54fcf4a11f8f04d62618ca4c6410b50de4` aligns geometry's scroll range to the row-clamped maximum; its fresh exact review found no further source findings.
- `e6a172ed4aa96c2fc226fb642509ac07fc09f04e` adds track-click and thumb-drag routing, pointer capture, stale-revision rejection and focus/caret/page-scroll regressions. Its fresh exact review found a P3 overlay-retention case when released outside after pointer exit.
- `e7bf49458cff448eca545729f633166f325e286f` refreshes the overlay from the release position and covers exit followed by outside release. A fresh exact GPT-6 Luna High review found no actionable findings.
- No general nested scroll containers, scroll chaining, external-page loading, or broad CSS/ECMAScript conformance was added.

### Commits created

- `fd68d6b6c68404b203490b6e8ca3b73d240970eb` — `render: show textarea scrollbars on hover`; reviewed by GPT-6 Luna High, with the thumb-range issue corrected in `276cff5`.
- `276cff54fcf4a11f8f04d62618ca4c6410b50de4` — `render: align textarea scrollbar range to row limits`; reviewed by GPT-6 Luna High with no actionable findings.
- `e6a172ed4aa96c2fc226fb642509ac07fc09f04e` — `interaction: operate textarea scrollbars`; reviewed by GPT-6 Luna High, with the outside-release overlay issue corrected in `e7bf494`.
- `e7bf49458cff448eca545729f633166f325e286f` — `fix(interaction): clear textarea scrollbar after capture`; reviewed by GPT-6 Luna High with no actionable findings.
- This documentation update records the four source commits and their review outcomes. Record this documentation commit's own identity and review in a later handover update.

### Verification actually performed

- Focused `textarea_scrollbar_` demo tests passed: 6 after the interaction slice and 7 after the outside-release correction.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed after the interaction slice with 167 interactive demo tests. The correction's first full run hit one unrelated timeout in `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint`; that test passed alone, and the next full run passed with 168 interactive demo tests and strict Clippy.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed after both source commits: nine visual baselines and the zoomed overlay check matched, with tracked evidence unchanged. Sandboxed LaunchServices returned `-10822`; the already-authorized outside-sandbox retries passed.
- `./scripts/package-preview-macos.sh` built and validated the ad-hoc signed preview. Launching it outside the sandbox succeeded and inventory showed it running, but CUA app binding timed out twice at 30 seconds. No physical pointer interaction was verified.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed on the final source diff.

### Verification not performed

- No physical textarea scrollbar click/drag, native text/IME input, trackpad delivery, Windows/Linux runtime, allocator/RSS measurement, external-page interaction, complete CSS 3.0/ES2026 conformance, or full accessibility verification.
- The native-render smoke captures baseline scenes and does not exercise pointer release behavior; the release edge is covered by deterministic event tests.

### Before/after observations

- Before `fd68d6b`, overflowing textareas had internal wheel/keyboard scrolling but no visible scrollbar. After the four source commits, a hovered overflowing textarea renders a clipped vertical overlay; track click jumps and thumb drag scroll through `TextareaScroll` tasks while page scroll and caret/focus/selection stay unchanged.
- The geometry range now reaches the track end at the maximum visual row, including fractional viewport-to-line-height ratios. Captured drag continues through pointer exit/re-entry across accepted scroll snapshots; stale document revisions suppress movement, and releasing outside clears the overlay.
- Scene overlay storage remains fixed at two textarea rectangles. No benchmark or native event-latency claim is made.

### Known limitations / risks

- Scrollbar rendering/input is limited to the macOS fixture path and a textarea's vertical visual-row range over the existing 4,096-byte render prefix. Other element scrollports, scroll chaining and horizontal textarea scrollbars remain unsupported.
- Physical pointer acceptance could not be inspected because CUA binding timed out. The deterministic event tests and native visual baselines do not establish physical-device behavior.
- The trusted two-page preview and broad CSS/JavaScript/browser goal remain far from complete CSS 3.0, ES2026 or production-browser readiness.

### Why this bounded target ended

- The target and both reviewer-identified defects are corrected, deterministic regressions and configured local/render gates pass, and all four source commits received fresh exact GPT-6 Luna High review.
- The overall user goal remains active; this is a checkpoint without a technical blocker.

### Next bounded target

Add a bounded vertical scrollport for one ordinary block element with computed `overflow-y:auto|scroll`, reusing the existing layout clip and scene hit-order boundaries. Keep state generation-scoped, preserve the page and textarea paths, and route wheel input to the topmost eligible scrollport without scroll chaining. Do not add horizontal nested scrolling, general CSSOM scrolling, external-page loading, or unbounded per-node geometry in this slice.

### Invariants to preserve

- Keep textarea row counting bounded to the grapheme-safe 4,096-byte render prefix and retain at most one generation/node row-count cache entry.
- Preserve scene topmost-target and clip semantics, finite-delta validation, generation checks, fractional scroll accumulation, focus/caret/selection and fixed-capacity task queues.
- Do not add per-row retained geometry or let nested scroll state grow without an explicit document-derived bound.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization. Review every commit with a fresh GPT-6 Luna High subagent before the next commit.

### Recommended first actions

1. Read `docs/architecture/03-render-pipeline.md`, `docs/architecture/04-platform-scene-gpu.md`, `docs/evidence/css-scrollbars.md`, `docs/evidence/scrollbar-geometry.md`, `docs/evidence/textarea-keyboard-editing.md`, and the testing/performance contracts.
2. Trace generic block overflow from `LayoutOutput` through paint clips and scene hit testing; identify a bounded scrollport record and a single-owner scroll-state representation before editing.
3. Add deterministic tests for topmost/clipped targeting, `auto` versus `scroll`, range clamping, page fallback, accepted snapshots, stale generations, and unchanged textarea behavior.
4. Run focused layout/paint/scene/demo suites, then the full local gate, render/native-render smoke as needed, formatting, diff and no-CI checks. Review each exact commit before starting the following commit.

### Do not assume

- Textarea scroll metadata or its fixed overlay buffer is sufficient for arbitrary block-element scrollports.
- CSS overflow parsing proves generic scrollport clipping, input routing or scroll chaining behavior.
- Automated native render capture proves physical native pointer or text delivery.
- This slice completes scroll containers, CSS 3.0, ES2026 or production-browser readiness.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Historical handover — 2026-10-27 (textarea scroll-range counting)

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Head when this handover was prepared: `b032ebe460dd2de30affd80c040b2ad57bb32b0a` (`bench: label textarea scroll range timings`).
- Existing PR: none; do not push or create one without explicit authorization.

### Target pursued

Complete bounded wheel scrolling for focused and unfocused textareas when initial layout metadata covers only visible rows. The demo now computes the exact scroll range on demand over the grapheme-safe 4,096-byte render prefix and retains one `(generation, node, row_count)` result until render-output invalidation or replacement by another node. Unfocused wheel routing uses the topmost pointer-enabled scene target and does not transfer keyboard focus or alter caret/selection state.

### Completed

- The initial unfocused-target slice added compact scroll metadata and trusted-fixture wheel routing. Review exposed that partial initial row counts could report no overflow for long values.
- `749065095e2e5a16210192514bd1a77988dd5de5` computes the row count on demand, bounds it to the render prefix, invalidates the cache with new render output and covers first/repeated events, boundaries, page fallback and focus/caret preservation. Its exact review found no source findings and raised one P2 benchmark-schema issue.
- `b032ebe460dd2de30affd80c040b2ad57bb32b0a` labels operation timing, leaves layout-only metrics blank for standalone range counting and preserves a nine-field CSV schema. Its fresh exact GPT-6 Luna High review found no actionable findings; it checked all 38 rows and found no consumer of the old schema.
- No general nested scroll containers, scroll chaining or textarea scrollbar rendering were added.

### Commits created

- `49b85a78d87ee46f75aa2f1829a6d33df6f884ff` — `input: scroll unfocused textareas`; subsequent exact review found the partial-row overflow gap corrected by `7490650`.
- `749065095e2e5a16210192514bd1a77988dd5de5` — `input: compute textarea scroll bounds on demand`; focused tests and the full local gate passed. Its exact review accepted the source behavior and identified the benchmark schema correction completed in `b032ebe`.
- `b032ebe460dd2de30affd80c040b2ad57bb32b0a` — `bench: label textarea scroll range timings`; fresh GPT-6 Luna High review accepted the exact commit without findings.
- `1a2c257a4b0c71afe99e22f4e08373656514fb48` — `docs: hand over textarea scroll bounds`, parent `b032ebe460dd2de30affd80c040b2ad57bb32b0a`. Its exact GPT-6 Luna High review found a medium missing self-record and a low cache-lifetime ambiguity; this correction records the exact commit/review and clarifies cache lifetime. The reviewer passed `git diff --check` and source/doc consistency inspection; no tests were run.
- This correction updates the current handover and cache-lifetime wording. Its own exact commit identity and review must be added by the next committed handover update.

### Verification actually performed

- Focused layout/paint/scene tests passed: 198/44/37. Focused demo tests passed for focused textarea scrolling and unfocused routing without focus/caret changes.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed on the configured Rust 1.95 toolchain, including the workspace/example tests, 160 interactive-demo tests, strict Clippy, formatting and local policy checks.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- After the benchmark schema fix, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-layout --bench unicode_layout --quiet` completed; all 38 data rows had nine fields and `textarea` rows used `layout` or `scroll_range` accurately. The exact commit reviewer reran the benchmark and independently confirmed its schema and bounded 103-row count.

### Verification not performed

- CUA did not produce a visible preview window in the prior attempt. No physical trackpad delivery or native textarea wheel latency was observed.
- A forced full-suite run on Rust 1.87 is not clean because unchanged `crates/acro-browser/tests/trusted_dom_snapshot.rs:59` triggers that toolchain's `clippy::unused_unit`; the prescribed configured Rust 1.95 full gate passed.
- No allocator/RSS measurement, other-platform runtime, external-page interaction, complete CSS 3.0/ES2026 conformance or full accessibility verification.

### Before/after observations

- Before the on-demand count, compact metadata could contain only rows planned for the visible window, so a long unfocused value could be mistaken for non-overflowing content.
- Afterward, layout tests prove the exact count finds rows beyond that window while staying within the grapheme-safe 4,096-byte source prefix; the fixture routes the wheel without changing focus/caret.
- A single fixed-measurer run recorded 101.906 µs/layout for a 4 KiB unfocused textarea versus a 101.991 µs parent measurement. The standalone count measured 407.586 µs for the 4 KiB case and 406.029 µs for a 65 KiB value, which counts the same bounded prefix. These are synthetic operation measurements, not a broad speedup or native event-latency claim.

### Known limitations / risks

- The first downward wheel event can synchronously calculate the range; one generation/node result remains cached until render output is installed or another node replaces it. Native responsiveness remains unmeasured.
- Values after the 4,096-byte render prefix have no layout or internal scroll geometry. Textarea scrollbars, scroll chaining and nested scroll containers remain unsupported.
- The trusted two-page preview and broad CSS/JavaScript/browser goal remain far from full CSS 3.0, ES2026 or production-browser readiness.

### Why this bounded target ended

- The targeted range bug and misleading benchmark schema are corrected, deterministic regressions pass, the configured local gate is green, and both source commits received exact independent review.
- The overall user goal is still active; this is a checkpoint with no technical blocker.

### Next bounded target

Render and operate a vertical scrollbar for an overflowing textarea using the existing scrollbar geometry and style policy. Keep the initial implementation limited to the textarea's current bounded visual-row range and the existing macOS fixture interaction path. Add deterministic geometry, hit, capture and pointer-capture tests; preserve clipping, scroll limits, topmost targeting, focus/caret, fixed queue/capacity bounds and separation from page scrolling. Do not add general nested scroll containers, scroll chaining or external-page loading in this slice.

### Invariants to preserve

- Do not retain per-row geometry for unfocused controls; count ranges on demand over the 4,096-byte grapheme-safe prefix and retain at most one generation/node count cache entry.
- Preserve scene topmost-target and clip semantics, finite-delta validation, generation checks, fractional row accumulation, current focus/caret/selection and bounded page-task queues.
- Keep `.github/workflows/` absent. Do not push or create a PR without explicit authorization.
- Review every commit with a fresh GPT-6 Luna High subagent before beginning another commit.

### Recommended first actions

1. Read `docs/evidence/scrollbar-geometry.md`, `docs/evidence/css-scrollbars.md`, `docs/evidence/textarea-keyboard-editing.md`, `docs/architecture/04-platform-scene-gpu.md`, the relevant interaction/paint/scene contracts and the testing/performance docs.
2. Inspect the viewport scrollbar geometry/drawing/input consumers and textarea layout, scroll metadata and hit order. Confirm whether existing computed scrollbar style values reach textarea scene records before choosing the smallest wiring seam.
3. Add deterministic tests for overflow-only visibility, geometry bounds, clipping, topmost hit behavior, track/thumb interaction, generation invalidation and focus/caret preservation; render captures should cover changed pixels.
4. Run the narrow interaction/layout/paint/scene/demo suites first, then `./scripts/check-local.sh`; run render/native-render smoke when the capture path changes, plus formatting, diff and no-CI checks.

### Do not assume

- The existing scrollbar geometry model and overlay drawing are currently page-viewport consumers; inspect before reusing them for element scrollports.
- CSS scrollbar styles already reach the per-textarea scene representation.
- A render smoke or fixture replay proves physical native input acceptance.
- This next slice completes scroll containers, all of CSS 3.0, ES2026 or browser readiness.

### PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

## Repository state

- `741f734fd534eb8a88803d27fdc540681712d420` (`fix(style): preserve scrollbar inheritance semantics`), parent `97cdf211f6f091ba7873983a861b1f624b021670`, received an accepted exact-parent GPT-6 Luna High review. It fixes descendant `currentColor` inheritance and CSS-wide `initial`/`inherit`/`unset`/`revert` semantics for scrollbar values; `revert-layer` remains unsupported and documented. Reviewer passed all 222 `acro-style` tests and exact diff hygiene.
- `97cdf211f6f091ba7873983a861b1f624b021670` (`interaction: model scrollbar geometry and policy`), parent `078f12c8e46060e95af7d9cc4c19594c02ad02ad`, received a partial exact-parent GPT-6 Luna High review. The geometry model had no confirmed runtime defect; the reviewer passed its 68 interaction tests and exact diff check. Its P2 stale-handover finding is corrected in the latest handover above. Production wiring, drawing and native input remain unverified at that commit.
- `078f12c8e46060e95af7d9cc4c19594c02ad02ad` (`style: expose CSS scrollbar style values`), parent `8a0a3f41abbe9d5d0fa677ddca12351f5a8c2e53`, received a partial exact-parent review with two cascade findings corrected by `741f734`.

- Historical documentation correction `e54e9c8cab0424c714ba635ded5ec36a2884b0c5` (`docs: record placeholder decoration support`), parent `a389fe21024377d6afdc88754acd1a00f107e878`, received an exact GPT-6 Luna High review. It passed the source/evidence scope, restored-snapshot comparison, JSON, diff and no-CI checks; the reviewer found one P2 because the then-current handover still described color-only support and omitted the new commits. The later handovers record that correction. The reviewer ran no tests.
- Earlier source commit `a389fe21024377d6afdc88754acd1a00f107e878` (`style: support placeholder text decorations`), parent `880a838527eaae87198a76f8a598d562d8a1f235`, adds placeholder text-decoration line/style/color declarations and the bounded shorthand, layout/paint isolation, memory accounting and a WGPU fixture. Its fresh GPT-6 Luna High review initially reported a P2 layout inheritance concern, then withdrew it after checking CSS Text Decoration Level 3 and CSS Pseudo-Elements Level 4. A separate standards audit notes uncertainty about how the pseudo maps onto the replaced control's internal box tree. The exact review also identified stale scope documentation and noisy suite-wide timing telemetry; `e54e9c8` corrects both. Focused code suites and the full local gate passed before the source commit.
- Prior source commit `c838c7fd6f504d19521085beec59cf68d620b76f` (`memory: account for placeholder style capacity`), parent `eb1e79d970b53a1544a94254e83bc1bf86a2f552`, received a fresh GPT-6 Luna High exact review with no actionable findings and independently passed the targeted memory regression.
- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Earlier handover commit `f85905c9a4ec61cb407ac01d49e653f48d3d60c3` (`docs: record timer handover review`), parent `f4bff5f0a4126cc3fed0a5d2065af3c5096ff21e`, received a fresh GPT-6 Luna High exact review with no actionable findings. The reviewer verified the exact diff and CUA/source-audit wording, clean worktree, `git diff-tree --check` and no-CI guard; it ran no tests.
- Earlier handover commit `f4bff5f0a4126cc3fed0a5d2065af3c5096ff21e` (`docs: record timer delay correction handover`), parent `3e09f78881fca9be3dbfbea46cace3289038961c`, also received a fresh GPT-6 Luna High exact review with no actionable findings.

- Earlier placeholder-render source `989687ec03f37e8c74709e90fcf84555d4131e98` (`input: render placeholders for empty text fields`), parent `fae63966c2a7ef21012573dab5c3e39f7b05850b`, received a fresh GPT-6 Luna High exact review. The reviewer initially reported a P2 bound concern, then withdrew it after verifying the no-newline fast path is bounded by the 4,096-byte render prefix; no actionable findings remain.
- Earlier handover commit `d79d03a5acca172d6f3b6f771ba5e211cc1c0092` (`docs: record text input placeholder rendering`), parent `989687ec03f37e8c74709e90fcf84555d4131e98`, received a fresh GPT-6 Luna High exact review. It found a P2 overstatement in the evidence: the placeholder layout test checks source-less zero-range metadata, not a simulated click. This correction separates that layout assertion from the generic empty-input interaction test. The reviewer confirmed exact identity/parent, clean worktree, `git diff-tree --check` and no-CI policy; the coordinator full local gate had passed before review.
- Latest source correction `3e09f78881fca9be3dbfbea46cace3289038961c` (`fix(script): truncate fractional timeout delays`), parent `be215c260f9647676bbba8dca5bbfccf015c1667`, fixes the timer delay-conversion finding recorded below. A fresh GPT-6 Luna High exact review found no actionable findings, verified the exact identity/parent and clean worktree, and independently passed the focused timer-registry and browser/script timeout tests.
- Timer source commit `be215c260f9647676bbba8dca5bbfccf015c1667` (`feat(script): schedule bounded one-shot timers`), parent `ffaf54a63a06a5e7a7304debe55e3af5ca6faf26`, adds the bounded trusted-fixture timer path described below. Its fresh GPT-6 Luna High exact review found a P2 mismatch: fractional delays retained sub-millisecond precision instead of following the HTML API's Web IDL integer conversion. `3e09f78` truncates fractional values, maps non-finite delays to zero, tests the explicit cap and updates the evidence wording.
- CSS source commit `10dc274d6a2f1d02268ddfa54ee1d0563f180fd1` (`css: clip solid backgrounds by box edge`), parent `4f2604049c95c37092eff38ba533c4b4e87de695`. Its fresh GPT-6 Luna High exact review found no actionable code findings and identified the stale handover target corrected by the timer work below. The reviewer confirmed the exact identity/parent, clean worktree, `git diff-tree --check` and `./scripts/assert-no-ci.sh`; it did not rerun tests, benchmarks, trace generation or native rendering.
- Previous exact-review commit: `88328b0b2da1d47faedb50f50f4bcaee25850600` (`perf: measure near-limit image alt shaping`), parent `b295152d01ab1a952bb9fdb7fc5de1bb82b97e0c`. A fresh GPT-6 Luna High review found no actionable findings and checked the exact identity/parent, opt-in/default row counts, payload arithmetic, accounting, handover, diff and no-CI policy. It did not rerun the benchmark or full local gate; both had passed before review.
- Exact-review commit `792300856ffb80395ce026a0fc6eed49d2cd9643` (`perf: measure large image alt shaping`), parent `94b55d4e98ff7d93fe4064eeac39b6d3914c114f`. Its first GPT-6 Luna High review found a documentation error: 256 KiB and 1 MiB source strings are rejected by the shaping cache's 64 KiB source admission limit before the independent 4 MiB payload check. The evidence was corrected and the amended exact commit received a fresh GPT-6 Luna High review with no remaining actionable findings. The reviewer checked the exact parent, limits, evidence, diff hygiene and no-CI guard; it did not rerun the benchmark or full local gate. The benchmark and full local gate had passed before this review.
- Production-code commit `47c4c15f4e886da4a5df284c5a18fc9cb89fabe8` (`perf: compact horizontal shaped glyphs`), parent `792300856ffb80395ce026a0fc6eed49d2cd9643`, removes the unconsumed per-glyph vertical advance. Its fresh exact GPT-6 Luna High review found no actionable findings, verified the consumer audit, size/evidence arithmetic and corrected DOM-limit handover, and checked the clean tree, exact parent, diff and no-CI guard. The reviewer did not rerun tests or benchmarks; all local and visual checks are recorded below.
- Shaped-text retention commit `94b55d4e98ff7d93fe4064eeac39b6d3914c114f` (`perf: measure retained shaped text work`), parent `3751765d703c1d602872c943eeb42c5018b3bedd`, added a macOS `SystemFont` benchmark for ordinary 64 KiB text and broken-image `alt`. Its exact GPT-6 Luna High review accepted the commit with no actionable findings and checked the counts, accounting, evidence, diff and no-CI guard; it did not rerun the benchmark or full local gate. A post-review coordinator audit found that the lower handover still named this now-completed benchmark as the next target; this handover corrects that stale target.
- Display-retention commit `3751765d703c1d602872c943eeb42c5018b3bedd` (`perf: measure retained display text work`), parent `80525dc55bfc82f878788e42c0dc3cfda6c2a94c`, records the fixed-measurer 64 KiB text/display benchmark. Its exact GPT-6 Luna High review found no actionable findings, independently reran the benchmark and checked the counts, byte categories, evidence, handover, diff and no-CI guard. The benchmark retains no shaped glyphs, which motivated the current native `SystemFont` measurement.
- Earlier production-code commit: `b571bfd2e58902aa230a60cefd90fbacd50bd0f0` (`dom: share immutable text across layout snapshots`), parent `d368a563e4fe48510ba5387310a79bf016166ad5`. Its exact GPT-6 Luna High review found no actionable correctness or aggregate memory-accounting findings. The reviewer noted that changing public `Attribute.value`, `NodeKind::Text`, constructors and text-resource stats can require downstream source updates.
- Docs commit `f6d20670f1b027db409bc0a634ec0bdd7bdffabb` (`docs: record display text source sharing`), parent `b571bfd2e58902aa230a60cefd90fbacd50bd0f0`, received an exact GPT-6 Luna High review with no actionable documentation or evidence findings. The reviewer verified the test totals, benchmark values, handover, diff-tree check and no-CI guard; it ran no tests.
- Docs commit `80525dc55bfc82f878788e42c0dc3cfda6c2a94c` (`docs: record native render smoke retry`), parent `f6d20670f1b027db409bc0a634ec0bdd7bdffabb`, received an exact GPT-6 Luna High review with no actionable findings. The reviewer checked the handover evidence, exact commit scope, diff-tree check and no-CI policy; it ran no tests.
- `e7a85c5c7ca8c389fed552a5ad1946d68dc9068f` (`docs: record text control render bounds`) records the single-line input render-prefix behavior and no-speedup benchmark limits.
- Previous source commit: `ad6c53eb63ba9f4f306b10c75ebb599478ce8c17` (`dom: track textarea value revisions`), parent `a2c11f63dd30a655ac704c315c8772f0bb7caf79`. Its exact GPT-6 Luna High review found no actionable findings; the focused revision regression passed.
- `a2c11f63dd30a655ac704c315c8772f0bb7caf79` (`layout: bound normalized text input rendering`), parent `55172c81fe4cad8226856663ed81b933a67f2b77`, bounds clean single-line input normalization to the render prefix. Its exact GPT-6 Luna High review found no actionable findings and independently passed 77 DOM and 182 layout tests plus the exact diff check.
- The full local gate ran with the textarea revision source present before it was committed separately. The code commit followed that gate, and its exact reviewer reran the focused revision regression.
- `176caf86c3f9f227d4813de6532334eb3f4cec58` (`dom: cap textarea normalization growth`), parent `68f6f483f982468deee3e6da407f2f8485be1acf`, bounded progressive normalization growth and capped its temporary capacity at 4,100 bytes. Its focused DOM test and full serialized local gate passed; two local benchmark runs measured 2.015–2.020 µs/layout for a 12-byte split value and 192.480–194.885 µs/layout for a 65,536-byte split value. These synthetic observations have no baseline and establish no speedup.
- `68f6f483f982468deee3e6da407f2f8485be1acf` (`dom: size textarea render buffer from content`), parent `7aa4776773b66da24fba57ee32674e5e1d1aaa40`, received an exact review finding that its first-child capacity hint did not bound later growth across multiple text nodes. `176caf8` replaces it with per-node bounded growth and adds the large split-node regression and benchmark case.
- `7aa4776773b66da24fba57ee32674e5e1d1aaa40` (`layout: omit textarea caret beyond render prefix`), parent `88c1bd72523386f99b36a472c1921168dc71d1ad`, received an exact review with no actionable findings. It omits caret geometry when the live offset exceeds rendered source instead of painting the caret at a false prefix-end position; focused test and full local gate passed.
- `88c1bd72523386f99b36a472c1921168dc71d1ad` (`docs: record textarea render memory bounds`), parent `137abb41650f78196fdc9f2af97a8b70cf2914f2`, received an exact review with no actionable findings. It records the render prefix and initial structural memory evidence.
- `e71d734a844380ce559c4f7f92901442543852d4` (`docs: record textarea visual navigation handover`), parent `d79f331a2408cae41cf98db0dac64a8f76e4501c`, received an exact GPT-6 Luna High review. The reviewer found a P2 documentation mismatch: the handover marked visual-row navigation complete while architecture, testing and evidence files still called it unsupported. This docs correction updates those behavior statements, including the roadmap and performance summary; the reviewer verified exact HEAD/parent, `git diff-tree --check` and `./scripts/assert-no-ci.sh`, and ran no tests for the docs-only commit.
- `137abb41650f78196fdc9f2af97a8b70cf2914f2` (`input: scroll textarea caret into view`), parent `e2104b02788c7bf66d6d65e073ca40204039a274`, added caret-following scrolling and bounded render-only normalization. Its exact review found a P2 false caret at the rendered-prefix end and a P3 4 KiB reservation for short values; `7aa4776` and `68f6f48` address those findings, with the latter's multi-node growth issue corrected in `176caf8`.
- `4372b1e8da8e010de257dc3181059938c78898fd` (`dom: restrict clean caret resets to text inputs`) and `55172c81fe4cad8226856663ed81b933a67f2b77` (`dom: preserve textarea selection on bulk attributes`) preceded the two current text-render commits; their source behavior remains part of the branch baseline. The exact review of `55172c8` found no actionable findings.
- Previous production-code commit: `d79f331a2408cae41cf98db0dac64a8f76e4501c` (`input: navigate textarea visual rows`), parent `b911d77bc7ae1ce75e07592859d9e73a2e80526c`. Its exact GPT-6 Luna High review found no actionable findings. The source adds layout-aware Up/Down movement between textarea visual rows and retains the nearest caret stop's physical X across short rows and wraps.
- `b911d77bc7ae1ce75e07592859d9e73a2e80526c` (`platform: redraw after interleaved resize flush`) was reviewed against `4c3f3d7c279e4e89df6018abaa0db154e9ee7a8c`; its exact GPT-6 Luna High review found no actionable findings. It corrects the medium finding on `c6d8f5b` described below.
- `4c3f3d7c279e4e89df6018abaa0db154e9ee7a8c` (`docs: record resize redraw handover`) was reviewed against `c6d8f5bef801fedd52edab526d76a0ca36773857`; exact review found no actionable findings. A handover records its own resolved hash and review in its successor.
- Exact review of `c6d8f5bef801fedd52edab526d76a0ca36773857` (`platform: defer resize redraw until event batch drains`) found a medium issue: a non-redraw window event could flush resize metrics before the idle boundary, then another resize could form a second layout/rebuild interval, and the early flush did not necessarily request a redraw. `b911d77` now flushes before that event and requests redraw, while preserving contiguous resize/redraw coalescing. Its added test pins the event ordering and subsequent resize flush.
- `5bea006b16fdd805fc8abd1eabf29fbb5bb4306f` (`platform: coalesce native resize events`) is the original bounded queue slice; its exact review found no actionable findings.
- The earlier trace-repair commits are `f8e01e199668ab955b849616123f6760f1c46ecc` (`docs: plan render trace snapshot repair`) and `25b553cc17ba11d8cc7f81bfd0ca21f597edc01c` (`test: refresh user-select render snapshots`); both reviews and the verification are recorded below.
- The textarea handover commit `dbd9d0c3fc8a3c90667f6178cd20be1979c20438` was reviewed against `25b553cc17ba11d8cc7f81bfd0ca21f597edc01c`. Its exact GPT-6 Luna High review found one medium handover-completeness issue: it omitted its own exact commit identity and review state from repository state and the recent-commits list. The reviewer confirmed the exact HEAD and parent, a clean worktree and clean diff checks, and found the textarea target and sequence coherent against source/docs. No tests were run for this docs-only commit. This correction records that finding before implementation begins.
- The correction commit `e4078076be1c0dbf2ee1cc25a337d9c6fed5390a` (`docs: record textarea handover review`) was reviewed against `dbd9d0c3fc8a3c90667f6178cd20be1979c20438`. The reviewer verified its exact HEAD/parent, clean tree, diff checks and no-CI policy. It found the same self-reference omission for `e4078076`: a committed handover cannot contain its own final Git hash. This successor records that review and establishes the handover convention: record a handover commit's exact hash and review in the next handover update, after the hash exists. No tests were run for either docs-only commit.
- Exact GPT-6 Luna High review of `25b553cc17ba11d8cc7f81bfd0ca21f597edc01c` found no actionable findings, confirmed the requested HEAD and a clean worktree, and verified both traces differ from their parents only by the generated `user_select` and `selection_enabled` fields. It passed `git diff --check` and confirmed `.github/workflows/` is absent; the reviewer did not rerun trace generation or tests.
- Exact GPT-6 Luna High review of `f8e01e199668ab955b849616123f6760f1c46ecc` found no actionable findings, confirmed its exact commit and clean worktree, and passed `git diff-tree --check` and `./scripts/assert-no-ci.sh`. It ran no tests because it changed only the handover.
- Exact GPT-6 Luna High review of `cc10deca24b2404e88e35926b99586133212cbed` found no actionable findings and confirmed HEAD/commit identity, a clean worktree and `git diff --check`. The reviewer did not independently run tests or benchmarks; verification below records the coordinator's runs.
- Exact GPT-6 Luna High review of `479d848ff48a3e2a6d16c42e6214067583535a5e` against `da374e2f1d9ec2bf454b3236a88a16e2511189ea` found no actionable findings. It confirmed the exact HEAD/parent, a clean worktree and `git diff-tree --check`; it did not rerun tests, whose coordinator results are recorded below.
- Retrospective exact GPT-6 Luna High reviews of `c11f9b28a1acb6bbf5e30edaf1a5b29df78094ca`, `04abb554344673c14ceb16e2ef611be576bdc64c` and `9de0fe665e3f2010a608fd6e329cf8ef1acf6930` found no findings for the docs handover and wrapped-row implementation; the initial rendering commit had a medium long-line wrapping gap, fixed by `9de0fe6`. Each review bound the commit and parent and passed `git diff-tree --check`; tests were not run.
- Retrospective exact GPT-6 Luna High reviews of `8bc0761c639d9a672df677c8472b6c7810fbb467`, `2d091ff7f8ccef988e99ba26db29c3b8e9dc0089` and `6eddef2ae9dd7c6e1dd9072cb635f4251bad9f5f` found no actionable findings. Each ran the exact archived `acro-dom` tests, passing 67, 68 and 68 tests respectively.
- Retrospective exact GPT-6 Luna High reviews of `8fbc80bd4957c0ded4ff49df28ffd6a073096827` and `da374e2f1d9ec2bf454b3236a88a16e2511189ea` found no actionable findings. They verified each parent and `git diff-tree --check`; no tests were run. Layout review confirmed `MAX_TEXTAREA_ROWS = 256` bounds each control's visual rows.
- `f21f0df` makes the worker diagnostic test tolerate early capacity wakes. Its fresh review found that its helper could skip wake/snapshot assertions if diagnostics were already visible; `ae5b3c9` moved those checks before the state comparison and received a fresh no-findings review. The focused test and full local gate passed with the corrected helper.
- The bounded CSS Flexbox work includes `order`, `align-content`, percentage `flex-basis` and percentage row/column gaps for eligible horizontal rows. The focused input retains Unicode word selection. Native click delivery and system-configured double-click thresholds remain unverified.
- No PR is attached. Do not push or create a PR without explicit human instruction.
- Keep `.github/workflows/` absent and external-page scripts disabled.

## Historical initial support — CSS `::placeholder` color

**Target and before/after:** supported text-state inputs already painted a bounded display-only hint, but author rules could not style it independently. `eb1e79d970b53a1544a94254e83bc1bf86a2f552` adds terminal `::placeholder` targeting and a color-only pseudo cascade, with specificity, source order and `!important` behavior. The host input style remains unchanged; the hint's value, source range, caret, selection, hit/copy exclusion and layout geometry remain unchanged. Unsupported pseudo-elements and placeholder properties other than `color` remain unsupported. Sparse per-input color state retains only overrides that differ from inherited text color.

**Commit and review:** a fresh GPT-6 Luna High review of `eb1e79d` found one P2: aggregate `RenderOutput::memory_stats().style_bytes` omitted the newly retained color sidecar. `c838c7fd6f504d19521085beec59cf68d620b76f` adds `StyleMemoryStats::accounted_bytes()`, uses it in the engine ledger, and adds an engine regression. A fresh GPT-6 Luna High exact review of `c838c7f` found no actionable findings and independently passed the targeted memory test. No subsequent commit was created before resolving the finding.

**Verification performed:** parser/cascade, indexed-resolver, layout, paint and focused memory regressions passed. After the memory correction was present, `RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed, as did formatting, `./scripts/render-smoke.sh` (traces matched fixtures), `./scripts/assert-no-ci.sh` and `git diff --check`. The packaged preview built and validated. CUA could not bind the app; `open -n ... --args --verify-interactions` failed with LaunchServices `-10822`, and direct execution of the packaged binary exited 137. No native placeholder pixel capture or input delivery was observed. The exact review of `c838c7f` independently reran the targeted engine memory test.

**Before/after and limitations:** retained style bytes now count computed-style and placeholder-color vector capacities. This records owned vector capacity, not allocator metadata or process RSS. Native presentation, platform parity and full Pseudo-Elements/CSS 3.0 conformance remain unverified. External-page scripts remain disabled.

**Verification not performed:** the exact reviewer did not rerun the full gate; it independently ran only the targeted memory regression. Native placeholder pixels, allocator calls, process RSS and cross-platform input delivery were not measured.

**Stop reason at that checkpoint:** the initial color-only placeholder target and its memory-accounting finding were resolved. Opacity was listed as a possible follow-up, then deferred after the rendering-path audit; see the latest handover for the current bounded target. Hosted CI, push and PR creation remain unauthorized.

## Completed bounded work — empty text-input placeholder rendering

**Target and before/after:** an empty supported text-state `<input>` previously painted no text even when it had a `placeholder` attribute. Commit `989687ec03f37e8c74709e90fcf84555d4131e98` adds a render-only accessor and draws a non-empty sanitized placeholder when the clean or dirty live value is empty, including while focused. The actual `.value` remains empty; hint glyphs do not become copy or page text-hit sources, and focused pointer hits remain at value offset zero. Newline removal and source/shaping use the existing 4,096-byte grapheme-safe render prefix.

**Invariants at that checkpoint:** only supported text-state inputs used this behavior. Non-empty live values took precedence. No textarea placeholder, form behavior or new input value state was added; the only pseudo-style then available was terminal `::placeholder` color. No DOM value, edit event, caret or selection state was created for the hint.

**Commit and review:** the exact source commit `989687ec03f37e8c74709e90fcf84555d4131e98`, parent `fae63966c2a7ef21012573dab5c3e39f7b05850b`, was reviewed by a fresh GPT-6 Luna High agent. Its initial P2 concern asserted an unbounded scan for long newline-free placeholders. The coordinator checked `render_text_input_source_cow`: sources longer than the cap with no CR/LF return borrowed after a bounded prefix/probe. The reviewer rechecked and withdrew the finding; no actionable source findings remain. The separate documentation commit `d79d03a5acca172d6f3b6f771ba5e211cc1c0092` was reviewed next and had one P2 evidence overstatement: layout checked hit metadata rather than simulating a click. This correction states both facts separately and names the generic interaction test, which does not exercise the integrated placeholder path.

**Verification:** DOM `text_input_render_value_uses_placeholder_only_when_sanitized_value_is_empty`, layout `focused_empty_text_input_renders_bounded_placeholder_without_hit_offsets`, and paint `focused_empty_input_placeholder_is_painted_but_not_copied_or_hit_as_text` passed. `RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed the workspace/examples, strict Clippy, formatting and no-CI gate. `RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched fixtures; `cargo +1.87.0 fmt --all -- --check` passed. The exact reviewer independently checked the commit identity/parent and clean worktree. Native input, allocator/RSS and placeholder-specific pixel capture were not verified.

**Limits and stop reason:** placeholder rendering and its initial color styling are complete and reviewed. Native keyboard/IME delivery and placeholder-specific native pixels remained unverified at that checkpoint. A later commit adds bounded text-decoration styling; placeholder opacity remains deferred as stated in the latest handover. No broad CSS 3.0 or ES2026 conformance claim follows.

## Completed bounded work — single-line text-input render normalization

**Target and before/after:** layout previously called `Document::text_input_value_cow`, which scanned the entire clean value to detect CR/LF and allocated the complete sanitized string whenever it found line breaks, even though the inline control retained only a short visible prefix. Layout now uses `Document::text_input_render_value_cow` with the existing 4,096-byte render cap. Dirty values and clean values without CR/LF in the prefix stay borrowed; clean values needing removal materialize only the bounded prefix plus a one-scalar grapheme probe. Full script `.value` semantics remain unchanged. The layout skips render-value acquisition when an input is outside the current inline/non-flex control path.

**Verification:** the focused text-input layout suite passed all 12 matching tests, including large CR/LF-heavy input, complete `.value` reads, temporary capacity no greater than 4,100 bytes, clean/dirty borrowing and combining-mark truncation around the cap. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed the full workspace/example gate, strict Clippy, formatting and no-CI checks, including all 134 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

**Performance evidence and limits:** two optimized `unicode_layout` runs measured 0.843–0.854 µs/layout for a 12-byte raw input and 127.786–141.765 µs/layout for a 65,536-byte CR/LF-heavy raw input. The fixed-measurer workload has no matched baseline and establishes no speedup. No allocator/RSS or native typing measurement was run. Detailed coverage is in [text-input render bounds evidence](../evidence/text-input-render-bounds.md). The exact review of `a2c11f6` found no actionable findings and independently ran the focused DOM/layout suites plus the exact diff check.

## Completed bounded work — share full display text with layout

**Target and before/after:** ordinary DOM text nodes and image `alt` values were copied into layout-owned `String` sources; cloned documents also deep-copied immutable text and attribute payloads. DOM text and attribute values now use `Arc<str>`, document snapshots share those values, and layout retains shared `Arc` handles for ordinary text and image `alt` sources. Full content, source ranges, page extent, hit geometry, selection and copy behavior stay intact. The `RenderOutput` memory ledger assigns shared source bytes to text resources and subtracts them from the DOM subtotal.

**Commit and verification:** `b571bfd2e58902aa230a60cefd90fbacd50bd0f0` contains the production code, tests and snapshot benchmark. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test -p acro-dom -p acro-text -p acro-layout -p acro-engine --lib --locked` passed all 344 tests: 78 DOM, 34 text, 183 layout and 49 engine. The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed with exit code 0, including workspace and example tests, strict Clippy, formatting and no-CI checks. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The first sandboxed native render smoke failed at LaunchServices with `-10822`; the user-authorized outside-sandbox retry passed all nine RGB baselines and left tracked evidence unchanged.

**Performance evidence and limits:** the optimized `document_snapshots` benchmark compares 100 clones per sample across seven samples, using their median. At 12 KiB, clone latency changed from 0.298 to 0.042 µs; at 8,000,000 bytes it changed from 619.034 to 0.233 µs. The before and after revisions used isolated Cargo target directories. These synthetic `Document::clone()` workloads do not establish layout-latency, allocator or RSS improvements. Two optimized `unicode_layout` post-change runs measured 10,704.828–10,971.244 µs/layout for the 65,536-byte Latin case; the pre-change run measured 11,132.614 µs, while other long-text cases varied in both directions. Complete layout still shapes and retains fragments and hit data for the full page. See [display-text source sharing evidence](../evidence/display-text-source-sharing.md).

**Review:** exact GPT-6 Luna High review of `b571bfd2e58902aa230a60cefd90fbacd50bd0f0` against `d368a563e4fe48510ba5387310a79bf016166ad5` found no actionable correctness or aggregate memory-accounting issues. The reviewer did not rerun tests. The public type changes may require downstream source updates; the repository contains no published compatibility promise.

## Completed bounded work — native shaped-text retention measurement

**Target and scope:** add a macOS `SystemFont` benchmark for the three existing 64 KiB text workloads, with cold and warm shaping-cache samples at 120- and 20,000-pixel viewport heights. Record shaped text/glyph counts and capacities, render and scene capacities, cache counters and timings. Update architecture, testing, performance and evidence documentation; no rendering behavior changes.

**Before/after:** the preceding fixed-measurer benchmark observed identical layout/display capacities at both viewport heights but shaped no glyphs. The native-font measurement now reports 53,248 glyphs and 10,034,869 combined render/scene retained bytes for one long text node, and 53,248 glyphs / 12,015,836 bytes for 1,024 text nodes. A broken image with 65,536 bytes of `alt` shapes 65,536 glyphs into one text fragment, has no separate text hit region, and retains 1,907,271 combined bytes. Its measured shaping-cache payload is 1,900,544 bytes and overlaps shaped resources; it is not added to the combined total.

**Invariants:** all text source and fallback behavior remain complete; this commit adds only a benchmark and documentation. Viewport-height counts match within each workload. Cache statistics are separate because their payload can share allocations with `TextResources`. The benchmark records optimized macOS measurements and does not claim GPU rendering cost, process RSS, production-page latency or an optimization.

**Verification:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-gpu-wgpu --bench shaped_text_retention --locked` completed on macOS and emitted all 12 cold/warm workload-height rows; retained counts/capacities were stable across all seven samples. The first full-gate run caught Clippy's `too_many_arguments` warning in the benchmark row printer; grouping its three timings into `TimingCounts` resolved it. The rerun of `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed with exit code 0, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` also passed. The exact commit's GPT-6 Luna High review is recorded above.

**Known limits:** the 64 KiB result does not establish behavior at the 8 MiB document text budget. The larger-alt measurements and current bounded memory-contract target are recorded below and in the top-level handover plan. Native app input, GPU rendering and allocator/RSS remain unverified.

## Completed bounded work — larger image-alt shaping measurement

**Target and scope:** extend the macOS `SystemFont` benchmark with broken-image `alt` strings at 256 KiB and 1 MiB, retaining the 64 KiB case and ordinary-text controls. Update the evidence, performance summary, test guide and handover. No rendering or interaction behavior changes.

**Before/after:** the benchmark previously covered only a 64 KiB image `alt`; it now measures 64 KiB, 256 KiB and 1 MiB at 120- and 20,000-pixel viewport heights. Retained capacities match across heights. The 256 KiB and 1 MiB runs retain 7,340,032 and 29,360,128 bytes of glyph-vector capacity, respectively. Their sources exceed the shaping cache's 64 KiB source-size admission limit, so the cache rejects them before the separate 4 MiB payload check; their counted payloads would also exceed 4 MiB. Their warm samples each miss seven times. The 1 MiB case retains 30,415,431 combined render/scene bytes.

**Verification:** the optimized `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-gpu-wgpu --bench shaped_text_retention --locked` completed all 20 workload/temperature/viewport rows. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed with exit code 0, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard; all 134 interactive-demo tests passed. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The fresh exact-commit GPT-6 Luna High review and this commit's final hash are recorded by the following handover update.

**Known limits:** the benchmark uses synthetic ASCII and a single macOS system font. It does not measure allocator/RSS, GPU cost, production-page latency or native input. The source remains complete, and this slice proposes no cap or truncation. The shaped-glyph consumer audit and compact horizontal record slice are recorded below.

## Verified bounded work — compact horizontal shaped-glyph storage

**Target and scope:** remove `ShapedGlyph.y_advance` after tracing all Rust consumers. The font shaper populated this value, but no layout, paint, renderer, caret, selection or copy path read it. Keep glyph IDs, source clusters, horizontal advances, x/y offsets, source ranges and complete shaping behavior intact. Current `TextDirection` supports horizontal left-to-right and right-to-left only; vertical writing remains unsupported.

**Before/after:** `ShapedGlyph` falls from 28 to 24 bytes on macOS arm64/Rust 1.87.0, saving 4 bytes per retained glyph (14.3%). In the measured 64 KiB, 256 KiB and 1 MiB image-alt runs, glyph-vector capacity falls by 262,144, 1,048,576 and 4,194,304 bytes. The 1 MiB case still retains 25,165,824 bytes of glyph capacity and 26,221,127 combined render/scene bytes. The 64 KiB run's cache payload falls by the same 262,144 bytes because it shares the shaped glyph storage. The benchmark runs are not paired for latency comparison; no speed claim follows.

**Verification:** focused text, GPU, layout and interaction suites passed all 303 tests. The 20-row optimized `shaped_text_retention` benchmark completed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace/examples, strict Clippy, formatting, no-CI and all 134 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched fixtures. The first sandboxed native render attempt failed at LaunchServices with `-10822`; after the user-authorized outside-sandbox retry, `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine visual baselines and left tracked evidence unchanged. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

**Review and limits:** exact GPT-6 Luna High review of `47c4c15f4e886da4a5df284c5a18fc9cb89fabe8` against `792300856ffb80395ce026a0fc6eed49d2cd9643` found no actionable findings. The reviewer checked the exact source diff, `ShapedGlyph` consumers, updated benchmark arithmetic, cache-limit wording, and handover, and verified the clean worktree, exact parent, diff hygiene and no-CI policy; it did not rerun tests or benchmarks. Removing a public field can require downstream `ShapedGlyph` constructors to update. The 24-byte observation is target-specific and does not bound allocator/RSS or GPU memory. Native input and cross-platform rendering remain unverified.

## Completed bounded work — textarea value revisions

`Document::textarea_value_revision` supplies a stable invalidation token for a textarea's live value. Relevant descendant text changes, child insertions and effective live-value writes advance the token; caret movement, unrelated document mutations and no-op writes leave it unchanged. Revision storage is a lazily allocated sparse map, bounded by the document node limit and included in `DomMemoryStats::accounted_bytes()`. The focused test covers each available mutation path and memory accounting. Exact GPT-6 Luna High review of `ad6c53e` found no actionable findings and confirmed the revision identities and invalidation coverage. No cache consumer or performance gain is claimed yet.

## Completed bounded work — large textarea render normalization

**Target and before/after:** large clean textarea defaults containing carriage returns were normalized into a complete temporary `String` before layout kept only its bounded render prefix. `Document::textarea_render_value_cow` now leaves dirty values and simple clean defaults borrowed, normalizes only the requested prefix for complex defaults, and stops on a grapheme boundary after probing one overflow character. Progressive per-node reservation avoids allocating a render-cap buffer for short values and caps temporary capacity at 4,100 bytes (the 4,096-byte render limit plus the largest UTF-8 character probe). Full `.value` reads remain complete and unchanged. A live caret beyond rendered source is omitted from geometry instead of being clamped to the prefix end.

**Commits and reviews:** `137abb41650f78196fdc9f2af97a8b70cf2914f2` introduced caret-following scrolling and normalization; exact review found the false-prefix-end caret and short-value reservation findings. `88c1bd72523386f99b36a472c1921168dc71d1ad` recorded the initial bounds and passed exact review. `7aa4776773b66da24fba57ee32674e5e1d1aaa40` fixed caret placement and passed exact review. Review of `68f6f483f982468deee3e6da407f2f8485be1acf` found that a first-child capacity hint did not bound growth from later nodes. `176caf86c3f9f227d4813de6532334eb3f4cec58` corrected it with bounded progressive growth; exact GPT-6 Luna High review found no actionable findings.

**Verification:** DOM regressions cover CRLF across text-node boundaries, grapheme-safe truncation, short split-value capacity below 4,096 bytes and 65,536-byte split-value capacity no greater than 4,100 bytes. Layout tests cover the large normalized default and omission of a caret beyond rendered source. The focused DOM test passed. The serialized `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` gate passed workspace/examples, strict Clippy, formatting, no-CI checks and all 134 interactive-demo tests. Two local optimized benchmark runs measured 2.015–2.020 µs/layout for a 12-byte split value and 192.480–194.885 µs/layout for a 65,536-byte split value. These characterize synthetic workloads without a baseline or speedup claim.

**Limits:** the 4,096-byte render cap still makes later text unavailable to pointer geometry; caret geometry beyond the rendered source is intentionally omitted. Keyboard caret movement scrolls within available rendered rows, but wheel/trackpad-driven internal scrolling, physical text entry, composition/IME, allocator/RSS and native latency remain unverified.

## Completed bounded work — textarea keyboard editing

**Before/after:** textareas already had bounded clean/dirty values, script selection properties, focus, pointer caret placement and multiline rendering. `479d848ff48a3e2a6d16c42e6214067583535a5e` added Home/End movement within the current hard LF-separated line, grapheme-column Up/Down with preferred-column retention, and cancelable Enter line-break edits. `d79f331a2408cae41cf98db0dac64a8f76e4501c` now resolves Up/Down against the current visual-row caret stops, retaining preferred physical X across soft wraps and short rows, with stale document revisions falling back to hard-line movement. Read-only and disabled controls reject edit defaults; `:read-write`/`:read-only` cover textarea state.

**Commit and review:** `479d848ff48a3e2a6d16c42e6214067583535a5e` (`input: support textarea keyboard editing`) was reviewed against `da374e2f1d9ec2bf454b3236a88a16e2511189ea` and found no actionable findings. `d79f331` changes layout, scene, interaction, DOM, browser task handling and the macOS demo; its exact review against `b911d77` also found no actionable findings. The reviewer checked visual-row lookup, grapheme-safe offsets, revision checks around keydown defaults, correlated replay and lifecycle cleanup. Both review records are exact-commit reviews; reviewers did not rerun the full local suite.

**Verification:** the keyboard editing slice passed seven focused DOM textarea tests and the textarea mutability-selector regression. For visual-row movement, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace/example tests, strict Clippy, formatting and no-CI guard; the interactive demo passed all 134 tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched render traces, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` matched all nine checked-in image baselines with tracked evidence unchanged. `./scripts/package-preview-macos.sh` built and validated the preview app. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. CUA showed the app process running, but two accessibility-bridge calls timed out; no manual textarea keyboard action was observed. No benchmark was run.

**Not verified and stop reason:** native physical keyboard/text-entry acceptance, cross-platform behavior, wheel/trackpad-driven internal textarea scrolling, composition/IME, full CSS 3.0/ES2026 conformance and external-page scripts remain unverified. This visual-row slice is reviewed and the full local gate is green; continue with the bounded target below.

## Completed bounded work — macOS live-resize frame batching

**Target and change:** reduce duplicate full layout, scene rebuilding and text processing while the native window is actively resized. `5bea006` queues the latest metrics and `c6d8f5b` adds idle-boundary flushing and redraw suppression while metrics are pending. Review of `c6d8f5b` found that an interleaved window event can cause an early flush and split a later resize into another batch. `b911d77` fixes that case by flushing before the interleaved event, requesting redraw after the early flush, and retaining pending metrics across redraw events. Coalescing is bounded to contiguous resize/scale/redraw events before the first other window event, user wake, or idle boundary; it is not guaranteed once per entire native resize gesture.

**Invariants:** a rendered frame must not use a stale surface size after a resize is queued. Resize metrics coalesce within the documented contiguous event interval; an early flush must schedule redraw before the interleaved event is dispatched. Input event ordering remains unchanged. This does not make layout incremental and can still rebuild more than once during one native gesture.

**Verification:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test -p acro-platform-macos --lib` passed all 15 tests after the correction. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI gate. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` built and validated `target/AcroliumPreview.app`. The `b911d77` exact review found no actionable findings. No native resize observation is claimed from the CUA timeout recorded above.

**Review history and limitation:** `4c3f3d7` accurately records the initial `c6d8f5b` handover and was itself reviewed with no findings. The native live-resize visual check was not completed. The prior CUA calls timed out; no evidence supports a claim about visible resize smoothness.

## Completed bounded work — resolved radio form owners

**Before/after:** before `cc10deca24b2404e88e35926b99586133212cbed`, connected radios carrying any `form` attribute were isolated from other groups. The DOM now resolves one tree-root/form-owner/name key for connected and detached radios. A connected `form` reference uses the first exact-ID match in tree order only when that element is a form; empty, missing and wrong-kind references have no owner and do not fall back to an ancestor. Disconnected controls use the nearest ancestor form. The same DOM key now drives checkedness, activation rollback, style `:checked`, Tab grouping and arrow navigation. Referenced ID changes and relevant connected insertions rebuild bounded owner/group indices; memory statistics account for owner keys and explicit-radio membership.

**Commit and review:** `cc10deca24b2404e88e35926b99586133212cbed` (`dom: resolve explicit radio form owners`) includes DOM behavior/tests, interactive focus reuse, a `:checked` regression, benchmarks and aligned architecture/roadmap/testing/evidence. Its exact GPT-6 Luna High review found no actionable findings, verified HEAD and commit identity, confirmed a clean worktree, and passed `git diff --check`. The reviewer did not rerun tests or the benchmark.

**Verification:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 against the committed implementation source, including workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard; all 132 interactive-demo tests passed. Focused DOM radio tests passed 11 cases, the explicit-form style `:checked` test passed, and the interactive focus-order test passed. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed after final documentation edits. No hosted CI configuration is present.

**Not run and risks:** preview packaging and plist validation passed. `/usr/bin/open -n` returned LaunchServices `-10822`; direct executable launch exited 137; CUA attempts to bind the preview timed out. No native input or pixels were observed. The 65,536-node benchmark measured implicit selection at 0.170 µs for two radios and 0.175 µs for 32,767 radios, explicit selection at 0.229 µs, referenced form-ID mutation at 946.604 µs, and 1,024-radio subtree insertion at 0.188 ms (same group) / 0.278 ms (unique groups). The owner-mutation result is a synthetic worst-size observation, and the runs lack a matched before/after baseline, so no broad performance claim is made. Full CSS 3.0/ES2026 conformance, general form submission/reset, external-page scripts and native/cross-platform input remain unverified.

**Bounded-slice stop reason:** explicit radio ownership is implemented, the local gate is green and the exact commit review found no actionable findings. The overall product-readiness goal remains active.

**Handover review and correction:** `35e7cd6e997cebb6aedc59813182c22177a066bc` (`docs: plan radio form-owner support`) received a fresh GPT-6 Luna High review. It found that the handover omitted its own commit and checks, and that the next target did not define duplicate-ID or disconnected-control owner resolution. The reviewer passed `git diff-tree --check` and `./scripts/assert-no-ci.sh`, confirmed `.github/workflows/` is absent and the tree is clean, and ran no tests because the commit was documentation-only. This correction records that review and sharpens the algorithm. As with prior handovers, a later handover must record this correction's hash and review after they resolve.

## Earlier CSS targets

The previously carried `flex-direction`, `flex-flow` and CSS whitespace targets are complete; their implementation and evidence remain recorded below.

## Completed since the preceding handover

- `372bb4cac909417d85b0f8dac1a35ede580a978a` added `FlexDirection::{Row,RowReverse,Column,ColumnReverse}`, non-inherited parsing/cascade, and physical main-axis mirroring for nowrap and wrapped rows. Columns retain the block-flow fallback. Flow-relative `justify-content:start|end` remains distinct from `flex-start|flex-end`. Tests cover reverse placement, negative free space, fixed gaps, `wrap-reverse`, column fallback and links at visual positions.
- That slice added a matched nowrap reverse-row benchmark and updated architecture, roadmap, test, performance and Flexbox evidence. `ComputedStyle` remained 284 bytes and flex item storage 32 bytes per buffered item on the measured target. Timing differences were small and mixed; no latency improvement is claimed.
- `2c842f707b518d29133c020ceee58c85eb2c50e5` added atomic grouped `flex-flow` parsing/cascade for the supported direction and wrapping keywords. It resets omitted components, preserves longhand order and `!important`, and rejects duplicates/unsupported values atomically. A layout integration test exercises `row-reverse wrap-reverse`.
- Its exact-commit review found a P3 tokenizer bug: Rust ASCII whitespace splitting accepts vertical tab, which CSS does not define as whitespace. `4f6f08fcf41140eb5d02e49dacb1b4a5bf57e353` fixed tokenization and trimming with a shared five-character CSS whitespace predicate and added a vertical-tab rejection regression.
- `0f1a564` added the non-inherited `order` property to eligible row/row-reverse flex contexts. Items are stably ordered before line formation, visual subtree paint and hit precedence follow the modified order, and DOM/event/copy/keyboard focus traversal remain source-ordered. Its exact review found the `Vec<bool>` scratch estimate was overstated and an architecture sentence still described source-order line formation unconditionally. `0e02c94` corrected byte accounting and the first sentence; its exact review found one remaining stale architecture sentence. `fa43c8c` corrected that wording and received a no-findings exact review.
- `ef8a169` added all six CSS Flexbox Level 1 `align-content` values for eligible definite-height wrapped rows, including `wrap-reverse`, gap-aware distribution, negative free-space fallbacks, one-line behavior and empty-item stretch. It retains content-sized auto-height wrapping and block-flow fallback for unsupported cases. The exact GPT-6 Luna High review found no code issue and requested this handover correction.
- `eaa91ad` added finite nonnegative percentage `flex-basis` values to eligible nowrap horizontal rows and the explicit percentage component of the `flex` shorthand. Used bases resolve against the definite container content width before existing `box-sizing` conversion and flex distribution. Unsupported sizing retains block-flow fallback. Its exact GPT-6 Luna High review found no implementation defect and requested this handover correction.
- `8802d3a4b60d30cffa1867693894ac204304d0a1` added finite nonnegative percentage `row-gap`, `column-gap` and `gap` values to eligible horizontal flex rows. Column percentages resolve against content width; row percentages use definite content height and resolve to zero when cyclic in auto-height wrapping. Geometry, scene hit testing and deterministic render fixtures cover the supported paths; the exact review found no actionable findings.
- `c2a109827a59959ae36dde8c63eb79120073e9fb` added bounded double-click word selection to the focused trusted-fixture text input. It binds the second primary press to the first click's target, focus and navigation generation, checks injectable time/slop thresholds, scans Unicode word-boundary segments without a scanning buffer, and preserves the selected range on pointer release. The source correction also exposes a borrowed-or-owned live input value API so clean values avoid a full-string clone. The fixed 500 ms/4 logical-pixel fallback is necessary because the current Winit event has no click count or timestamp.
- `545e819` added a trusted-fixture DOM `dblclick` event after a second eligible primary click resolves to the same element and document generation within 500 ms and 4 logical pixels. One fixed-capacity task dispatches the second click, existing label/checkable defaults, then bubbling/cancelable `dblclick` before that task's microtask checkpoint. Input word selection stays intact; no general `MouseEvent` fields or system click thresholds are claimed.
- `046eb24` added a `dblclick`-specific regression for outer-to-inner capture, target capture/bubble and ancestor bubbling, then corrected both testing and event evidence to match the observed coverage.
- `7481fbc` carries bounded `UIEvent.detail` through the fixed-capacity browser-task path and frozen trusted-fixture event: ordinary pointer click is 1, the second click and its `dblclick` are 2, and keyboard activation click is 0. The compound task preserves second-click identity, label forwarding inherits the source detail, and click defaults still run before `dblclick` and the microtask checkpoint.
- `c572451ab22c33317aeee036f96657eb3fbb9521` carries finite viewport-relative pointer-release coordinates through positioned click and paired double-click tasks, label forwarding and frozen `clientX`/`clientY` event fields; keyboard activation remains at `(0,0)`.
- `67e1d10` adds the bounded click pointer metadata to the existing frozen event object. It does not change task records or expose pointer-only fields on `dblclick`.
- `db22bc0` added inherited CSS UI Level 4 `pointer-events:auto|none` through style, layout, paint hit records and scene target/link/cursor scans. A pointer-disabled overlay falls through for those targets, while an `auto` descendant remains targetable.
- The exact review of `db22bc0` found that pointer-driven text selection also fell through disabled text. `32511bf` routes text selection through the geometric text query, removes the now-unneeded pointer-filtered text-region API, and tests dragging across disabled overlay text while pointer targeting still resolves the underlying text. Image selection remains pointer-filtered.
- `f21f0df` and `ae5b3c9` correct the worker diagnostic test's handling of capacity-only and diagnostic wakes. The final helper consumes a wake and checks for an empty snapshot before accepting each expected diagnostics state.
- `55b51410df78f858e7317578249884643779e8e8` added CSS UI 3 `cursor:none` through parsing, inherited style, canvas fallback, scene/interaction resolution and native macOS cursor visibility. Root `display:none` falls back to the platform cursor; `visibility:hidden` still keeps the root cursor. Focus return recomputes the last page cursor without changing activation or selection.
- `60483c719c6d6cbb63b8fa8389edab96f081e592` added a bounded CSS UI 4 `user-select:auto|text|none` subset across parsing, cascade, layout, paint hit regions, selection overlays, copy extraction and Select All. `auto` follows a parent's used `none`; explicit `text` restores selection. None ranges block selection starts without redirecting pointer targets and are omitted from selected text/copy. The exact GPT-6 Luna High review found no actionable findings.
- `999763c1e626a9aab3be4044d6d016b9dc3eb050` replaced fixture-ID-specific sequential focus candidates with active-DOM preorder candidates for supported rendered links and controls. It routes activation and input events by semantic control kind and adds filtering, radio, pointer-focus, text-input and scratch-bound regressions. Its exact review found that explicit `form` radio owners were unsupported; all 132 example tests passed in the reviewer rerun.
- `3067390c86795069b136b9bc646b938d50c003ec` records that explicit-form radio boundary, extends focus regression coverage to two such controls, and aligns architecture, evidence, roadmap and testing docs. A fresh exact-commit review found no actionable findings and confirmed the tree was clean.
- `cc10deca24b2404e88e35926b99586133212cbed` resolves connected explicit radio form owners by first exact-ID match in tree order, updates bounded owner and checked-group indexes when relevant IDs/tree order change, and uses one group key for checkedness, `:checked`, activation rollback and fixture focus. The full local gate passed; its exact GPT-6 Luna High review found no actionable findings but did not rerun tests or benchmarks.

## Commits created since the preceding handover

- `89456482684b1eaf96a479e4f5b5194512fd26d0` — `docs: record placeholder color completion`; its fresh exact review found two P2 handover issues (group-opacity compositing semantics and stale “latest handover” wording), corrected in this commit before further source work. The reviewer passed diff/no-CI checks and ran no tests.
- `fae63966c2a7ef21012573dab5c3e39f7b05850b` — `docs: plan bounded input placeholder rendering`; a retrospective fresh GPT-6 Luna High exact review found no actionable findings, verified the exact parent, scope, diff hygiene and no-CI policy; it ran no tests.
- `989687ec03f37e8c74709e90fcf84555d4131e98` — `input: render placeholders for empty text fields`; exact review's initial scan-bound finding was withdrawn after source verification, with no actionable findings remaining.
- `d79d03a5acca172d6f3b6f771ba5e211cc1c0092` — `docs: record text input placeholder rendering`; exact review found an evidence overstatement separating the integrated layout assertion from the generic offset-zero interaction test.
- `2e1abb50098b43d073b9713922603dd0e941d196` — `docs: correct placeholder evidence claim`; fresh exact review found no actionable findings and passed diff/no-CI checks.
- `eb1e79d970b53a1544a94254e83bc1bf86a2f552` — `style: support placeholder pseudo-element color`; fresh exact review found a P2 aggregate memory-accounting omission, corrected by `c838c7f` before further commits. The corrected full local gate and render smoke passed with both changes present.
- `c838c7fd6f504d19521085beec59cf68d620b76f` — `memory: account for placeholder style capacity`; fresh exact GPT-6 Luna High review found no actionable findings and independently passed the targeted memory regression. The coordinator full local gate, render smoke, formatting, diff check and no-CI guard passed before this commit.

- `10dc274d6a2f1d02268ddfa54ee1d0563f180fd1` — `css: clip solid backgrounds by box edge`; exact GPT-6 Luna High review found no actionable code/evidence findings. The coordinator's full gate, render smokes and visual evidence checks passed.
- `be215c260f9647676bbba8dca5bbfccf015c1667` — `feat(script): schedule bounded one-shot timers`; exact GPT-6 Luna High review found the P2 fractional-delay conversion mismatch recorded above. The coordinator's full local gate, focused tests and render smoke passed before that review.
- `3e09f78881fca9be3dbfbea46cace3289038961c` — `fix(script): truncate fractional timeout delays`; fresh exact GPT-6 Luna High review found no actionable findings and independently passed the timer-registry and browser/script timeout tests. The coordinator's full local gate and render smoke passed.
- `f4bff5f0a4126cc3fed0a5d2065af3c5096ff21e` — `docs: record timer delay correction handover`; fresh exact GPT-6 Luna High review found no actionable findings and passed diff/no-CI checks. This successor records that review and the subsequent CUA/source-audit observations.
- `f85905c9a4ec61cb407ac01d49e653f48d3d60c3` — `docs: record timer handover review`; fresh exact GPT-6 Luna High review found no actionable findings and verified the exact documentation diff, CUA/source-audit observations, diff hygiene and no-CI guard.
- `a2c11f63dd30a655ac704c315c8772f0bb7caf79` — `layout: bound normalized text input rendering`; exact review found no actionable findings and ran focused DOM/layout tests (77/182) plus the exact diff check.
- `ad6c53eb63ba9f4f306b10c75ebb599478ce8c17` — `dom: track textarea value revisions`; exact review found no actionable findings, confirmed invalidation paths and memory accounting, and passed the focused regression plus `git diff-tree --check`.
- `e7a85c5c7ca8c389fed552a5ad1946d68dc9068f` — this handover commit. Its exact GPT-6 Luna High review found that the sentence here incorrectly described the already-created commit as future work; this correction records the finding. The correction commit's own identity and review must be recorded by its successor.
- `137abb41650f78196fdc9f2af97a8b70cf2914f2` — `input: scroll textarea caret into view`; includes the bounded render-only textarea normalization and its regressions. The full local gate passed after one transient browser-worker wake failure and an isolated passing rerun. No exact GPT-6 Luna High review was performed in this side conversation.
- `c11f9b28a1acb6bbf5e30edaf1a5b29df78094ca` — `docs: record handover correction review`; exact GPT-6 Luna High review found no actionable findings and passed `git diff-tree --check`.
- `04abb554344673c14ceb16e2ef611be576bdc64c` — `dom: render textarea live values`; exact review found the first version did not wrap long hard lines. `9de0fe6` fixed that gap before further textarea work.
- `9de0fe665e3f2010a608fd6e329cf8ef1acf6930` — `layout: wrap textarea value lines`; exact review found no actionable findings and confirmed wrapping and bounded visible rows.
- `8bc0761c639d9a672df677c8472b6c7810fbb467` — `dom: extend text editing state to textarea`; exact review found no actionable findings; 67 exact-commit DOM tests passed.
- `2d091ff7f8ccef988e99ba26db29c3b8e9dc0089` — `dom: reset clean textarea caret after default edits`; exact review found no actionable findings; 68 exact-commit DOM tests passed.
- `6eddef2ae9dd7c6e1dd9072cb635f4251bad9f5f` — `dom: skip unrelated textarea caret invalidation`; exact review found no actionable findings; 68 exact-commit DOM tests passed.
- `8fbc80bd4957c0ded4ff49df28ffd6a073096827` — `script: expose textarea selection properties`; exact review found no actionable findings and passed `git diff-tree --check`.
- `da374e2f1d9ec2bf454b3236a88a16e2511189ea` — `layout: map textarea caret and selection by row`; exact review found no actionable findings, confirmed the 256-row bound, and passed `git diff-tree --check`.
- `479d848ff48a3e2a6d16c42e6214067583535a5e` — `input: support textarea keyboard editing`; exact review against `da374e2f1d9ec2bf454b3236a88a16e2511189ea` found no actionable findings and passed `git diff-tree --check`.

- `cc10deca24b2404e88e35926b99586133212cbed` — `dom: resolve explicit radio form owners`; the exact GPT-6 Luna High review found no actionable findings, verified the hash and clean tree, and passed `git diff --check`.
- `5bea006` — `platform: coalesce native resize events`; the latest native size was queued but was still flushed before redraw.
- `c6d8f5b` — `platform: defer resize redraw until event batch drains`; the focused platform tests and full local gate passed. Native visual acceptance remains unverified.
- `f8e01e199668ab955b849616123f6760f1c46ecc` — `docs: plan render trace snapshot repair`; exact GPT-6 Luna High review found no actionable findings and passed `git diff-tree --check` and `./scripts/assert-no-ci.sh`; no tests were run for the docs-only change.
- `25b553cc17ba11d8cc7f81bfd0ca21f597edc01c` — `test: refresh user-select render snapshots`; exact GPT-6 Luna High review found no actionable findings and confirmed only the generated `user_select` and `selection_enabled` fields differ. The coordinator's render smoke and full local gate passed.
- `dbd9d0c3fc8a3c90667f6178cd20be1979c20438` — `docs: plan textarea interaction support`; exact GPT-6 Luna High review found one medium omission: the handover lacked its own commit identity/review state in the repository-state and recent-commit sections. The reviewer verified exact HEAD/parent, clean worktree and diff checks, and source/doc alignment for the bounded target; no tests were run.
- `e4078076be1c0dbf2ee1cc25a337d9c6fed5390a` — `docs: record textarea handover review`; exact GPT-6 Luna High review verified exact identity, clean tree, diff checks and no-CI policy. It noted that the correction could not record its own hash; this successor establishes recording each handover commit after its hash exists. No tests were run.

- `72d0236` — `docs: hand over double-click event support`; fresh GPT-6 Luna High review found no actionable findings and confirmed the proposed detail target against current UI Events/Pointer Events semantics.
- `7481fbc` — `input: expose bounded click event detail`; fresh GPT-6 Luna High exact-commit review found no actionable findings. It inspected queue, runner, runtime dispatch, label forwarding and ordering; it did not run tests.

- `372bb4cac909417d85b0f8dac1a35ede580a978a` — `layout: support row-reverse flex direction`.
- `d568f399b66b4ddf75095584818f1a32035855a` — `docs: hand over flex direction readiness work`. Its exact review found the missing self-hash; that is recorded below.
- `67f3ad5c77bb295f1c437138636e663b3513a2d3` — `docs: record handover review identity`, correcting the preceding omission. Its exact review found no actionable findings.
- `2c842f707b518d29133c020ceee58c85eb2c50e5` — `style: support flex-flow shorthand`; its exact review found the CSS vertical-tab whitespace bug described above.
- `4f6f08fcf41140eb5d02e49dacb1b4a5bf57e353` — `style: tokenize flex-flow with CSS whitespace`; its exact review found no actionable findings.
- `2741237f1a0adea3b896c40da6a8b64f2ecadcbe` — `docs: plan flex item ordering work`; its exact review found that “shorthand/longhand precedence” was irrelevant to `order`. This correction records the finding and changes the plan to declaration source-order and `!important` precedence.
- `b97055b` — `docs: clarify flex order cascade checks`.
- `0f1a564` — `layout: support flex item order`.
- `0e02c94` — `layout: count flex order scratch accurately`.
- `fa43c8c` — `docs: clarify flex order line formation`.
- `ef8a169` — `layout: support align-content for wrapped rows`.
- `8c8c918` — `docs: hand over align-content readiness work`; exact review found no actionable findings.
- `eaa91addedd2a83c125bb73fbfcc0915edd9fd1d` — `layout: support percentage flex basis`; exact review found no implementation defect.
- `8802d3a4b60d30cffa1867693894ac204304d0a1` — `layout: support percentage flex gaps`; its exact GPT-6 Luna High review found no actionable findings.
- `fc7c6d39dfad3c8a4e376d3e44abe871592dcf30` — `docs: hand over flex gaps and input selection`; its review identified a stale statement about pointer dragging in the architecture document.
- `a9c09fc7af655f8413b549d94e71db3b5dbff575` — `docs: clarify pointer-drag input support`; its fresh GPT-6 Luna High review found no actionable findings and verified the exact hash and clean tree.
- `c2a109827a59959ae36dde8c63eb79120073e9fb` — `input: select fixture words on double click`; its fresh GPT-6 Luna High review found no actionable implementation or changed-documentation issue, and identified the stale handover fixed here.
- `545e819` — `input: dispatch trusted fixture double clicks`; exact review found no implementation issue and one low testing-guide overclaim, corrected by `046eb24`.
- `046eb24` — `test: cover dblclick capture dispatch`; fresh GPT-6 Luna High exact-commit review found no actionable findings.
- `c572451ab22c33317aeee036f96657eb3fbb9521` — `input: carry pointer coordinates into click events`; fresh GPT-6 Luna High exact-commit review found no actionable findings.
- `c4e3fc9` — `docs: plan click pointer metadata`; fresh GPT-6 Luna High review found no actionable findings and confirmed the bounded target and keyboard pointer defaults.
- `67e1d10` — `input: expose bounded pointer metadata on click`; fresh GPT-6 Luna High exact-commit review found no actionable findings after withdrawing its initial `isPrimary` finding under the normative click defaults.
- `e9d9f9756befb509bbd5b5dc0e4d3a7c2c4d7893` — `docs: plan CSS pointer hit testing`; its fresh GPT-6 Luna High review requested recording this commit and its verification. The reviewer confirmed the CSS UI Level 4 behavior boundaries, relevant hit-test paths, clean tree, and absence of hosted CI workflows; it passed `git diff --check` and did not request implementation changes.
- `db22bc0` — `style: honor pointer-events in scene targeting`; its fresh GPT-6 Luna High review found the text-selection regression described above, corrected in `32511bf`.
- `f21f0df` — `test: tolerate early worker capacity wakes`; its exact review found a wake/snapshot assertion gap, corrected in `ae5b3c9`.
- `ae5b3c9` — `test: drain wake before checking diagnostics`; fresh GPT-6 Luna High review found no actionable findings and passed the focused worker test plus exact diff check.
- `32511bf` — `style: keep disabled text selectable`; fresh GPT-6 Luna High review found no actionable findings and passed focused interaction/scene tests plus the exact diff check.
- `96f95cd` — `docs: plan CSS cursor visibility support`; its exact GPT-6 Luna High review passed `git diff --check` and confirmed the current cursor pipeline, but found that the target omitted the CSS UI 3 root-cursor fallback over empty canvas space and failed to record this handover commit and its verification. This document correction adds those details.
- `1a721f0` — `docs: plan canvas cursor fallback`; its exact GPT-6 Luna High review passed the exact diff check and confirmed the prior root-cursor gap was addressed. It found one remaining edge case: CSS UI 3 uses the platform default when the root generates no box, so the next correction adds that exception and regression to the plan.
- `55b51410df78f858e7317578249884643779e8e8` — `style: support hidden canvas cursor`; fresh GPT-6 Luna High exact-commit review found no actionable findings and independently passed the focused package suites, the demo refocus regression and `git diff-tree --check`.
- `2966c5ca8a472d28cbd42d2e22f2aa452ee60a50` — `docs: hand over canvas cursor support`; its exact GPT-6 Luna High review found no content or scope issue, and requested that this handover record its own commit and checks. This correction records that finding.
- `e94339770e7c2b7690a8a994dc589b8adaf77a05` — `docs: record handover review`; its exact GPT-6 Luna High review passed formatting, diff hygiene, the no-CI guard and the absent-workflows check, and requested that this handover record its own commit and checks. This entry records that finding. A commit cannot contain its own content-derived hash; the next handover must record this correction after the new handover commit identity is available.
- `61770d7367fad79c5a2705eeaaf32df933f01f35` — `docs: record handover review details`; its exact GPT-6 Luna High review found no actionable findings and confirmed the clean tree plus documentation-only checks.
- `60483c719c6d6cbb63b8fa8389edab96f081e592` — `style: support text user-select`; fresh GPT-6 Luna High review found no actionable findings and passed focused locked suites. The next handover records its verification, measurement limits and this commit identity.

## Verification actually performed

- For the near-limit shaped-text benchmark, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-gpu-wgpu --bench shaped_text_retention --locked` passed in both opt-in and default modes. The opt-in run emitted 24 data rows (including four near-limit rows at three samples) and asserted full source length plus DOM payload limits; a separate direct executable run under native `/usr/bin/time -l` reported 657,326,080 bytes maximum RSS across the whole benchmark process. The default run emitted 20 rows and zero near-limit rows. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0, covering workspace and example tests, strict Clippy, formatting and no-CI checks; its example suites passed 134 interactive-demo and 2 native-render tests. Rendering code and fixtures did not change, so render smoke was not rerun. After the handover edits, `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and the absent `.github/workflows/` check passed.
- For the single-line input render slice, all 12 focused layout tests matching `text_input` passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed the full workspace/example gate, strict Clippy, formatting and no-CI checks, including all 134 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched fixtures. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The full gate included the textarea revision source before its separate commit.
- The optimized `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-layout --bench unicode_layout --locked` command completed twice without warnings after the benchmark correction. `input-normalized-12` measured 0.843 and 0.854 µs/layout; `input-normalized-65536` measured 141.765 and 127.786 µs/layout. These synthetic results have no matched baseline.
- `cargo test -p acro-dom textarea_value_revision_tracks_value_sources_without_caret_or_unrelated_changes --locked --quiet` passed after `ad6c53e` was committed. Its exact reviewer also passed `git diff-tree --check` and reported no actionable findings.
- For `137abb41650f78196fdc9f2af97a8b70cf2914f2`, focused DOM and layout tests for bounded textarea render normalization passed. One full local gate passed, but two other full runs failed intermittently in the unrelated browser-worker wake test (`Contended` versus `Queued`). The worker test passed in isolation after both failures. The successful full gate covered workspace/example tests, 134 interactive-demo tests, strict Clippy, formatting and the no-CI guard. No allocator/RSS or latency benchmark was run; no exact-commit review was available in this side conversation.
- For `cc10deca`, the full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate exited 0 against the implementation source, including all 132 interactive-demo tests. The focused 11-case DOM radio suite, explicit-owner style `:checked` regression and demo focus-order regression passed. The optimized radio benchmark recorded implicit two-radio selection at 0.170 µs for 65,536 nodes and dense selection at 0.175 µs for 32,768 nodes/32,767 radios; explicit selection measured 0.229 µs; referenced form-ID mutation measured 946.604 µs; and 1,024-radio subtree insertion measured 0.188/0.278 ms for same/unique groups. The benchmark preceded the final small attribute-setter de-duplication, and no matched baseline exists. Rust 1.87 formatting, `git diff --check` and the no-CI guard passed after the final documentation edits. The exact reviewer passed `git diff --check` and confirmed the commit and clean tree; it did not independently run tests or benchmarks.

- For `2966c5c`, `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and the absent `.github/workflows/` check passed before commit. Its exact review independently passed `git diff-tree --check` and the no-CI guard, and identified only the self-record omission corrected here; no tests were needed for this documentation-only commit.
- For `e943397`, `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and the absent `.github/workflows/` check passed before commit. Its exact review independently passed `git show --check` and the same no-CI checks, and identified only the unavoidable self-hash handover bookkeeping gap; no tests were needed for this documentation-only commit. The next handover will record this commit and the current handover commit after their hashes resolve.
- For `55b5141`, five focused tests passed for root cursor resolution, empty-canvas scene fallback, link activation while hidden, adapter visibility policy and refocus restoration. The fresh exact-commit reviewer independently passed all locked tests in `acro-style`, `acro-layout`, `acro-scene`, `acro-interaction` and `acro-platform-macos`, plus the demo refocus test and exact commit diff check. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace/example tests, strict Clippy, formatting and local policy gates; the interactive demo passed 128 tests. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` reported matching traces. Rust 1.87 formatting, `git diff --check`, `./scripts/assert-no-ci.sh` and the absent `.github/workflows/` check passed. No live native cursor visibility capture or physical pointer input was performed.
- For `60483c7`, focused style/layout/paint/scene/interaction tests passed; `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace and example tests, strict Clippy, formatting and no-hosted-CI checks. Rust 1.87 formatting, `git diff --check`, `./scripts/assert-no-ci.sh` and the absent `.github/workflows/` check passed. The fresh exact-commit reviewer independently passed locked style/layout/paint/interaction and scene suites and found no actionable findings. One optimized 100,000-region workload measured drag p50/p95/p99 at 251.417/325.209/525.625 µs and copy at 690.125/719.375/740.209 µs; there is no matched baseline, so no latency improvement is claimed. `CopyTextNode` grew from 12 to 16 bytes (a bounded 256 KiB raw increase at 65,536 sources); allocator overhead and RSS were not measured. No native pointer-selection gesture or pixel capture was performed.
- For `7481fbc`, focused tests passed (96 `acro-script`, 114 `acro-browser`, 10 navigation URL, 12 stylesheet-reference and 126 interactive-demo tests). `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard. Rust 1.87 formatting, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The first full-gate run hit one unrelated queue-capacity timing-test failure; the isolated test passed and the complete rerun passed. Rendering was unchanged, so render/native-render smoke was not run. The exact-commit reviewer found no actionable findings and did not run tests.

- For `372bb4c`, focused style/layout/scene tests passed 193/164/27; the full local gate, render smoke, native render smoke (all nine RGB baselines), formatting, diff hygiene and the no-CI guard passed. The native smoke first failed under sandboxed LaunchServices (`-10822`) and passed on retry with the user's authorized application access. Its exact GPT-6 Luna High review found no actionable findings; the reviewer confirmed focused tests but did not run the workspace gate or benchmark.
- For `2c842f7`, focused style/layout tests passed 196/164; the full local gate, render smoke, native render smoke (all nine baselines), formatting, diff hygiene and no-CI guard passed. Its exact GPT-6 Luna High review found the P3 vertical-tab issue and no other actionable findings.
- For `4f6f08f`, focused shorthand tests passed (3 style, 1 layout); the full local gate, formatting, diff hygiene and no-CI guard passed. No render/native smoke was rerun because this parser-only correction does not change layout or raster output. Its exact GPT-6 Luna High review found no actionable findings and independently passed the three style shorthand tests plus `git diff --check`.
- Review of `d568f399b66b4ddf75095584818f1a32035855a` found the omitted self-hash and independently reran focused style/layout/scene tests (193/164/27), render smoke, diff check and the no-CI guard; all passed. `67f3ad5c77bb295f1c437138636e663b3513a2d3` corrected the record and its exact review found no actionable findings. That reviewer noted its raw predecessor report was unavailable and used the recorded finding/rerun evidence.
- Exact review of `2741237f1a0adea3b896c40da6a8b64f2ecadcbe` found the P3 wording issue above. The reviewer passed the exact-diff check and `./scripts/assert-no-ci.sh`; no code tests were needed. This handover correction removes the irrelevant shorthand reference.
- The shorthand follows CSS Flexible Box Layout Level 1 section 5.3 grammar (`<'flex-direction'> || <'flex-wrap'>`); the handover evidence links the direct section. No hosted CI was run or added.
- For `0f1a564`, focused style/layout/scene suites, the full local gate, and render/native render smokes passed; two benchmark runs recorded bounded sort scratch/capacity. Exact review found the scratch-accounting and architecture wording findings described above; both were corrected in separately reviewed commits.
- For `0e02c94`, the exact review reproduced the documented 233/737/2,753-byte selected scratch totals and found the remaining architecture wording issue. `fa43c8c` received a no-findings exact review; its documentation diff, format-independent diff hygiene and no-CI guard passed.
- For `ef8a169`, focused style/layout/scene suites passed (199/168/31), the full `./scripts/check-local.sh` gate passed, render smoke matched its updated trace fixture, and native render smoke matched all nine RGB baselines with tracked evidence unchanged. The native scene does not exercise `align-content`; tests cover layout and scene hit positions. Two benchmark runs measured definite wrapped `flex-start`/`stretch` medians at 8/32/128 items; differences were small and mixed, so no performance change is claimed. Exact review independently passed focused tests, render smoke, diff hygiene and no-CI guard and found no implementation issue.
- For `8c8c918`, exact review checked the commit identity, handover content, diff hygiene and no-CI guard and found no actionable findings.
- For `eaa91ad`, focused style/layout/scene suites passed (18/49/8), the full `./scripts/check-local.sh` gate passed, render smoke matched its trace fixture, formatting, diff hygiene and no-CI guard passed. The benchmark compared percentage and pixel bases at 8/32/128 items; medians were close and mixed, so no broad latency change is claimed. No native pixel capture exercises this basis behavior. Exact review independently passed focused tests, diff hygiene and no-CI guard and found no implementation issue.
- For `8802d3a`, focused gap tests passed (2 style, 8 layout, 4 scene), `./scripts/check-local.sh` passed the workspace/examples and strict Clippy gates, `render-smoke.sh` matched both general and percentage-gap traces, formatting, diff hygiene and the no-CI guard passed. Native render smoke matched all nine existing RGB baselines on retry after sandboxed LaunchServices failed with `-10822`; this native fixture does not exercise percentage gaps. Two optimized percent/pixel benchmark runs were small and mixed; `ComputedStyle` grew from 292 to 300 bytes and selected `FlexItem` storage remained 32 bytes per item with no new layout scratch. The exact reviewer independently passed focused tests, render smoke and diff hygiene.
- For `fc7c6d3`, `cargo fmt --all -- --check`, the no-CI assertion and diff check passed before commit; its exact review found the stale architecture sentence later corrected by `a9c09fc`.
- For `a9c09fc`, `cargo fmt --all -- --check`, the no-CI assertion and diff check passed. Its fresh GPT-6 Luna High reviewer verified the hash, clean state and source/document agreement and found no actionable findings; no tests were run for this documentation-only correction.
- For `c2a1098`, focused DOM and demo tests passed, including all 124 interactive-demo tests. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` matched all nine RGB baselines with tracked evidence unchanged. The preview app packaged successfully. Final `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. Its reviewer independently passed focused DOM tests (61 tests), all 124 demo tests and the diff check; it did not rerun the full local gate or native render smoke. This handover also corrects the older interactive-demo evidence that had said word selection was absent.
- For `545e819`, focused tests passed (95 script, 113 browser unit, 10 URL, 12 stylesheet and 126 interactive-demo tests); the full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate passed. `git diff --check`, Rust 1.87 formatting and the no-hosted-CI guard passed. No render smoke was needed because rendering was unchanged. Its fresh reviewer found no implementation issue and identified that the testing guide overstated `dblclick` capture coverage.
- For `046eb24`, the added capture/target/bubble regression passed. The full local gate, `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. Its fresh exact-commit reviewer confirmed the test order and documentation and found no actionable findings.
- For `c572451`, focused tests passed (96 `acro-script`, 115 `acro-browser` unit, 10 navigation URL, 12 stylesheet-reference and 126 interactive-demo tests). `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the full workspace/example gate, strict Clippy, formatting and no-hosted-CI guard. `git diff --check` and `./scripts/assert-no-ci.sh` passed. A first focused combined run exposed a timing race in a worker-wake assertion; the isolated test and complete focused rerun passed. A first full local gate caught `too_many_arguments` in the DOM bridge; grouping coordinates into one pair fixed it, and the complete rerun passed. The macOS demo binary built and started, but LaunchServices reported connection errors and no controllable window was observed; no physical/native click was verified. Its exact-commit GPT-6 Luna High review found no actionable findings and independently checked the source and diff, but did not run tests.
- For `67e1d10`, the focused Rust 1.87 script event test and label-forwarding runner test passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed all workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard; the interactive demo suite passed 126 tests. Rust 1.87 formatting, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The fresh exact-commit reviewer withdrew an initial `isPrimary` concern after checking Pointer Events Level 4 §3.3.12.1 and the `PointerEventInit` default (`false`); the final review found no actionable issues. No render smoke or native-input acceptance was run because rendering did not change.
- For `e9d9f97`, `git diff --check` passed and the worktree was clean; the fresh exact-commit reviewer also confirmed that `.github/workflows/` is absent. No tests were needed for this handover/evidence-only change. Its review requested the commit and these checks be recorded here; the CSS target and behavioral limits were accepted.
- For `f21f0df`, the focused browser worker diagnostic test and the full local gate passed. Its exact review found that an already-published diagnostics state could bypass the wake and empty-snapshot assertions. `ae5b3c9` corrected the ordering; its exact review independently passed the focused repeated-task test and `git diff --check` with no actionable findings.
- For `32511bf`, the pointer-disabled-text drag regression and scene pointer-events test passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard; `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched fixtures; staged diff hygiene passed. The fresh exact-commit review independently passed both focused tests and `git diff --check`, with no actionable findings. The earlier full-gate attempt exposed the worker test race fixed by `f21f0df`/`ae5b3c9`; the gate passed after that correction.
- For `96f95cd`, the exact-commit reviewer confirmed the commit identity, inspected its target against CSS UI 3 and the current source paths, and passed `git diff --check 96f95cd^ 96f95cd`. The review found the empty-canvas root-cursor gap and missing handover record described above; no implementation changes were requested.
- For `1a721f0`, the exact-commit reviewer confirmed the prior cursor-plan findings were addressed and passed `git diff --check 1a721f0^ 1a721f0`. The review identified the no-root-box platform-default exception described above. This documentation-only commit also passed `./scripts/assert-no-ci.sh`; no code tests were applicable.

## Verification not performed

- No physical pointer, text-entry, IME or double-click acceptance, Windows/Linux verification, allocator/RSS measurement, full CSS 3.0 or ECMAScript 2026 conformance run, or broad real-page performance measurement was performed. The packaged preview was visible in the app inventory, but this session did not bind it to exercise native click/detail/coordinate delivery. No native pixel capture exercises percentage gaps or click event fields.
- For `cc10deca`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` exited 1 at `tests/fixtures/basic.trace`: current trace output includes `user_select: Auto`, which the checked-in trace lacks. The parent commit `869af40292f7e5394ea99596bc695af2e136c6de` already contains the `user_select` style field, and neither render fixture includes radios or a `user-select` declaration, so this mismatch predates and is unrelated to the radio-owner behavior. The script stops before checking the second trace; direct generation confirms that its snapshot also omits the field. Preview packaging and plist validation passed; LaunchServices rejected `/usr/bin/open -n` with `-10822`, direct executable launch exited 137, and CUA app binding timed out. No native input or pixel presentation was observed.
- The align-content native render smoke is not targeted coverage for wrapped rows, and no cross-platform, full CSS/ECMAScript conformance, physical input or real-page performance run was performed.

## Before/after observations

- Before this text-input slice, layout called the complete clean input-value accessor, scanning the full default for CR/LF and allocating its complete sanitized value when any line break existed. Layout now borrows dirty values and clean prefixes without CR/LF, and normalizes only the bounded render prefix when removal is needed. The complete `.value` accessor is unchanged; tests bound the temporary capacity to 4,100 bytes and preserve grapheme boundaries. No matched before/after benchmark or allocator/RSS measurement establishes a runtime speedup.
- Before `137abb4`, layout called the complete clean textarea-value accessor, which could allocate a normalized copy proportional to the entire default even though render output was capped. Layout now uses the bounded render-only accessor for textarea values; DOM value reads keep full normalization semantics. Tests prove bounded row-source length and grapheme-safe fallback truncation, but do not measure allocator calls or process memory.
- Before `cc10deca`, a connected explicit `form` attribute isolated a radio even when its ID resolved to a form elsewhere in the same tree. Radios now resolve one shared group key; wrong-kind first duplicates block later forms, empty/missing references have no owner, and detached radios use nearest-ancestor fallback. The key feeds live `:checked` and keyboard focus. Referenced-ID changes normalize groups through a rebuilt bounded index.
- The explicit owner lookup table plus copied ID keys used 108 bytes of indexed table capacity plus five ID-key bytes in the fixture measurement. The synthetic maximum-size referenced-ID mutation measured 946.604 µs; this rate is a mutation-path cost observation, not a broad input-latency result. No matched before/after benchmark establishes a performance change.

- Before these changes, `flex-direction` values fell through the parser and no `flex-flow` declaration was accepted. Horizontal flex layout now uses row reversal where requested; shorthand direction/wrap pairs reach layout through ordinary cascade precedence, and vertical tab is rejected as a separator.
- Source order, line membership, item size, fixed gaps, tree-order identity and visual link hits remain covered. The direction slice added no retained scratch; allocator metadata and process/RSS remain unmeasured.
- Two optimized reverse-row benchmark runs measured normal/reverse medians of 2.235/2.239 and 2.277/2.233 µs at 8 items, 5.833/5.796 and 5.791/5.906 µs at 32 items, and 18.187/18.125 and 18.104/18.021 µs at 128 items. The small mixed differences establish no latency change.
- Before the latest slice, wrapped rows always used their natural cross size and ignored `align-content`. They now distribute lines in eligible definite-height rows; auto-height rows retain the previous geometry. `ComputedStyle` grew from 288 to 292 bytes on the measured arm64 target, while flex-item scratch stayed at 32 bytes per item. Auto-height benchmark medians varied across runs; definite-height `flex-start`/`stretch` results were close and mixed. No broad performance claim follows.
- Before `eaa91ad`, percentage `flex-basis` was rejected and the width remained the flex base. Eligible rows now resolve it against the container content width before sizing and distribution. `ComputedStyle` remains 292 bytes; selected flex-item storage remains 32 bytes per buffered item. Percentage/pixel benchmark differences were small and mixed; no broad latency claim follows.
- Before `8802d3a`, percentage gaps were rejected and eligible rows used only fixed gaps. Column percentages now resolve against content width; row percentages resolve against definite content height and use zero for cyclic auto-height wrapping. `ComputedStyle` is 300 bytes on the measured arm64 target, selected flex-item storage remains 32 bytes per buffered item, and no new layout scratch was added. Percent/pixel benchmark differences were small and mixed.

- Before `c2a1098`, the fixture text input supported caret placement and drag selection but not word selection on double click. It now selects the Unicode default word-boundary segment after a same-target, focused, same-generation second press inside the fixed fallback thresholds. Existing drag behavior and the bounded selection task path remain intact. The app packaged, but CUA could not bind the preview window, so native double-click delivery remains unobserved.
- Before `545e819`, a qualifying click pair could select a word in the input but scripts received no DOM `dblclick`. Now one bounded task dispatches the second click and its defaults followed by `dblclick`; tests cover frozen event fields, capture/target/bubble order, cancellation, listener errors and microtask ordering. The trusted-fixture event remains a bounded MouseEvent subset without `isTrusted` or a `dblclick` default action.
- Before `7481fbc`, frozen fixture events exposed no `detail`. Click listeners now receive 1 for a pointer single click, 2 for the second click and `dblclick`, and 0 for keyboard activation; labels preserve that value when forwarding activation.
- Before `c572451`, click and `dblclick` coordinates were zero for every input source. Pointer-generated clicks now carry the finite content-viewport release point as `clientX`/`clientY`; paired `dblclick` reuses it, while keyboard activation remains `(0,0)`. `67e1d10` adds the bounded click pointer fields and keyboard defaults; paired `dblclick` keeps its existing field subset.
- Before `db22bc0`, generated boxes always participated in pointer target, link and cursor scans. Those scans now respect `pointer-events:none`; after `32511bf`, text selection still works over disabled text as specified, while disabled images remain excluded from image-selection gestures. No rendering geometry changed.
- Before `60483c7`, all generated page text participated in selection and copy. Supported `user-select` values now independently control geometric selection eligibility, visible ranges and copied characters while pointer targeting and focused-input caret/editing remain separate.

## Known limitations and risks

- Double-click recognition uses fixed 500 ms/4 logical-pixel thresholds because Winit exposes no click count or event timestamp; system-configured thresholds and native acceptance remain open. Pointer-generated clicks expose bounded detail, coordinates and the five documented metadata fields; neither click nor `dblclick` implements a full MouseEvent/PointerEvent interface, and `dblclick` has no default action. Language-specific dictionary segmentation, paste and full text-widget behavior also remain open.
- Flexbox remains a bounded subset: columns, grid/multicol gap layout, content/intrinsic `flex-basis`, full intrinsic sizing and RTL/writing-mode mapping remain unsupported; min/max-height-constrained wrapping and wrapped flex growth/shrink keep their existing fallback behavior. Definite-height wrapping and `align-content` work only for the documented eligible cases.
- External-page scripts remain disabled. The JavaScript DOM/WebIDL and interaction surface remains trusted-fixture-only and bounded; external scripts require process isolation, origin/resource policy and adversarial security validation.
- `user-select` currently omits `contain`, `all`, pseudo-element behavior and editable-host exceptions. The latest native text-selection gesture was not exercised; benchmark data has no before/after baseline and does not measure RSS.
- Textarea and single-line input controls bound text-resource rendering to 4,096-byte grapheme-safe prefixes; later value text remains unavailable to current control geometry. Ordinary DOM text and broken-image alternative text share immutable source payloads through DOM snapshots and layout, but full shaping, fragments and hit data still scale with page content rather than viewport size. The fixed-measurer 64 KiB workloads retained 6.6–7.6 MiB of layout/display vector capacity, unchanged at 120- and 20,000-pixel viewport heights. The shaped-text benchmark measures a 24-byte horizontal `ShapedGlyph`; an opt-in 8,386,560-byte broken-image `alt` retains 201,277,440 bytes of glyph-vector capacity and 209,670,727 combined render/scene bytes. A direct run of the opt-in benchmark process reached 657,326,080 bytes maximum RSS on the measured macOS host; this covers all benchmark workloads and is not attributable to a single render or a memory bound. The large case remains opt-in. See [display text retention evidence](../evidence/display-text-retention.md) and [shaped text retention evidence](../evidence/shaped-text-retention.md).
- `Attribute.value` and `NodeKind::Text` now expose `Arc<str>` instead of `Box<str>`, and `TextResourceMemoryStats` gained a public field. Downstream code using those concrete public types may need source updates; the repository contains no published compatibility promise.
- This work does not establish full CSS 3.0, ECMAScript 2026 or production-browser readiness. Native physical interaction and cross-platform acceptance remain open.
- Connected referenced-ID mutation scans and rebuilds owner/group indexes; the 946.604 µs maximum-size synthetic measurement should be revisited if document-scale dynamic ID churn becomes a workload. The benchmark is not a representative-page result.

## Completed bounded work — near-ceiling broken-image alternative text

**Before and after:** the native shaped-text retention benchmark stopped at a 1 MiB image `alt`, which left the aggregate 8 MiB DOM-string ceiling uncharacterized. It now has an opt-in 8,386,560-byte single-image `alt` case. The routine benchmark remains at its previous 20 rows; setting `ACRO_SHAPED_TEXT_INCLUDE_NEAR_LIMIT_ALT=1` adds four rows with three samples each and reports sample count plus DOM string payload. The benchmark asserts that the complete alt source reaches text resources and that DOM payload remains within the 8 MiB limit and 2,048-byte headroom.

**Observed result:** on macOS 14.7.1 arm64 with Rust 1.87.0, the parsed DOM retained 8,386,595 bytes of logical string payload, leaving 2,013 bytes under the limit. All 8,386,560 source bytes produced shaped glyphs. Their vector capacity was 201,277,440 bytes (24 bytes/glyph); render plus scene accounted 209,670,727 retained bytes. At 120- and 20,000-pixel viewport heights, output counts and capacities were identical. Cold render medians ranged from 558,774 to 561,160 µs, and warm medians from 562,882 to 574,367 µs; this is a single synthetic run without a matched baseline and supports no latency claim. A separate direct executable run under native `/usr/bin/time -l` reported 657,326,080 bytes maximum resident set size across the whole benchmark process, not one render. The high case stays opt-in. Full output and limits are in [shaped text retention evidence](../evidence/shaped-text-retention.md).

**Why this bounded slice stops here:** it establishes that the logical document limit does not bound shaped-output memory and gives a measured high-water observation; it does not justify truncating visible page content or imposing a new memory rejection policy. The existing renderer and copy semantics remain unchanged. Exact GPT-6 Luna High review of `b295152d01ab1a952bb9fdb7fc5de1bb82b97e0c` found no actionable findings. The overall product-readiness goal remains active.

## Completed bounded work — near-ceiling image-alt selection and copy

**Target and scope:** add an `acro-interaction` regression that selects an image with an 8,386,560-byte ASCII `alt` value and verifies `copy_alt_text` returns the complete source. The test builds text resources directly, so it exercises the user-visible selection/copy contract without allocating the benchmark's 201 MiB shaped-glyph vector. No document limit, renderer or copy behavior changed.

**Before/after:** the existing test covered an 18,432-byte value. The new regression covers the same controller path with the near-ceiling value used by the opt-in shaping benchmark and compares the entire copied value byte-for-byte.

**Verification:** the focused Rust 1.87.0 test passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed the full workspace/example tests, strict Clippy, formatting and local policy gate, including 134 interactive-demo tests and two native-render example tests. `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and the absence of `.github/workflows/` were verified. Rendering smoke was not rerun because no rendering source or fixtures changed.

**Native UI observation and limits:** the authorized `dev.acrolium.preview` app launch returned through the UI bridge as a 30-second timeout, though the app inventory then reported it running. A second bind/screenshot attempt also timed out. No native interaction was observed, and this deterministic scene/controller regression does not establish system clipboard delivery or native pointer acceptance. The product-readiness goal remains active.

## Completed bounded work — CSS Backgrounds and Borders Level 3 solid-background clipping

**Target and before/after:** before this slice, computed style had no `background-clip` value and painted solid element backgrounds across the border box. Commit `10dc274d6a2f1d02268ddfa54ee1d0563f180fd1` adds non-inherited `border-box`, `padding-box` and `content-box` values, defaulting to `border-box`. Solid fills now use the selected edge and supported rounded corners; border paint, hit geometry and canvas-background propagation stay unchanged. Wrapped inline fills apply horizontal padding only at fragment edges with inline decoration. Background images, gradients, shorthand syntax and CSS-wide keywords remain unsupported. The author-CSS pixel frame now makes the content-edge clipping visible.

**Invariants and memory:** sparse `[f32; 4]` padding insets are stored only for painted content-box fills that need them; `LayoutMemoryStats` counts their retained capacity. Inset assignment reuses the existing border-radius finalization pass. On the measured Apple arm64/Rust 1.87.0 target, `ComputedStyle` stayed 300 bytes and `BoxFragment` grew from 116 to 120 bytes; the sparse inset entry is 16 bytes. The synthetic benchmark medians overlap parent variance and support no broad latency claim. Full limits, benchmark observations and visual metrics are in [CSS background-clip evidence](../evidence/css-background-clip.md).

**Commit and review:** `10dc274d6a2f1d02268ddfa54ee1d0563f180fd1` was reviewed against `4f2604049c95c37092eff38ba533c4b4e87de695` by a fresh GPT-6 Luna High agent. The reviewer found no actionable code/evidence findings and identified the stale handover target, which this update corrects. It verified commit identity/parent, clean worktree, `git diff-tree --check` and the no-CI guard, but did not rerun tests, benchmarks or rendering.

**Verification performed:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and local policy checks. `cargo +1.87.0 fmt --all -- --check`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`, `./scripts/assert-no-ci.sh`, `git diff --check` and the visual-diff report validator passed. The trace snapshots match after accounting for the new style/fragment fields and the intentional `basic.html` declaration. Native smoke matched all nine baselines with tracked evidence unchanged.

**Native-input observation and limits:** the CUA inventory showed `dev.acrolium.preview` running, but binding it for accessibility and screenshot capture timed out after 30 seconds. No native click, keyboard or selection action was observed. Windows/Linux and full CSS 3.0/ES2026 conformance remain unverified. No hosted CI, push or PR was created.

**Stop reason:** this bounded rendering slice is implemented, locally green and reviewed. The subsequent timer slice is recorded below; keep page scripts limited to trusted fixtures.

## Completed bounded work — one-shot trusted-fixture timers

**Target and before/after:** the trusted fixture runtime had no timers. `be215c260f9647676bbba8dca5bbfccf015c1667` adds `setTimeout` and `clearTimeout` for function callbacks, with at most 64 active timers per document generation, monotonic deadlines, reusable positive IDs protected by registry/incarnation identity, page-worker wake/sleep integration, and the normal bounded task microtask checkpoint. Cancellation, generation replacement and shutdown release pending callback roots. `3e09f78881fca9be3dbfbea46cace3289038961c` corrects delay normalization: positive fractional milliseconds truncate toward zero; negative, non-finite and zero delays normalize to zero; nested-delay clamping follows conversion. Finite positive delays cap at 2,147,483,647 ms, an explicit resource limit that differs from Web IDL `long` modulo conversion for larger inputs.

**Verification:** after the correction, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard. The focused timer-registry suite passed all six tests; `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The fresh exact reviewer of `3e09f78` independently passed the timer-registry tests and nine browser/script timeout tests and found no actionable findings. Native render smoke was not rerun because this correction changes only timeout conversion. Later, `./scripts/package-preview-macos.sh` passed and rebuilt the packaged app from this branch. `open -n ... --args --verify-interactions` failed with LaunchServices `-10822`; direct execution of the bundled binary exited 137 both inside and outside the sandbox. The focused `ime_commits_are_focus_gated_and_emit_one_bounded_ordered_transaction` adapter test and `text_input_label_focuses_control_and_routes_committed_text` demo test both passed. CUA did not attach to a window, so no native text-entry result was observed. A read-only source audit confirmed the focus-gated `Ime::Commit` route and bounded chunk tests without finding an application-side defect.

**Limits and stop reason:** intervals, string callbacks, extra callback arguments, external-page script execution, general Web IDL timers, native event-loop latency and broad ES2026 conformance remain unsupported or unverified. The source commit's exact reviewer caught the fractional-conversion mismatch; the separately reviewed fix now aligns that conversion and documents the cap deviation. Native text entry could not be exercised because LaunchServices was unavailable and the packaged binary was killed at startup; deterministic adapter and demo-route tests passed, and no source defect was established. Keep page scripts restricted to trusted fixtures.

## Completed investigation — committed-text route

The packaged preview rebuilt successfully, but this host could not launch it: LaunchServices returned `-10822`, and direct execution of the bundled binary exited 137 both inside and outside the sandbox. CUA could not attach to a preview window. The focused macOS adapter test and label-to-worker Unicode text-input demo test passed. The existing tests cover the bounded UTF-8 chunk contract and worker snapshot/input-listener update, so there is no evidence for a code correction. Native keyboard, IME and visible text-entry acceptance remain unverified.

## Completed bounded work — text-decoration shorthand colors

Source commit `5d2755bc5b30dfe2178e844beddbedfced71cdec`, parent `464cf2c5ad9e0c63868888ff94f69a04856e0b1b`, extends the existing line/style shorthand with one CSS color or `currentColor` component. `split_top_level_components` preserves supported color-function whitespace and the five-slot array covers three supported line keywords plus style and color. The parser accepts components in any order, emits all three longhands with initial-value resets, and rejects duplicate/unsupported components atomically. Ordinary and placeholder cascade tests cover the resolved values and existing importance/longhand ordering; the author-CSS fixture uses the shorthand for the same decoration values.

The exact fresh GPT-6 Luna High review found no actionable findings. It verified the exact parent, clean worktree, absent hosted-CI directory and diff check; it did not rerun tests or capture pixels. The coordinator's full local gate, 211-test style package, render trace smoke and nine-baseline native WGPU smoke passed. No latency/RSS measurement or physical-input acceptance was performed.

The detailed behavior and verification are recorded in [CSS text-decoration evidence](../evidence/css-text-decoration.md), [placeholder evidence](../evidence/css-placeholder.md), architecture, testing and roadmap docs. Preserve the existing line-set restrictions, all three shorthand resets, ordinary cascade/importance semantics, placeholder isolation, bounded scratch and no-unsafe-Rust policy in future changes.

## Invariants to preserve

- `order` changes only visual layout/painting within implemented flex contexts. DOM order, listener path, sequential keyboard navigation, source ranges and node identity remain stable; ties preserve source order.
- Preserve row-reverse physical placement, flex shorthand resets, source-order/`!important` cascade, fixed and percentage gap arithmetic, sizing constraints, hit geometry and current unsupported-case fallback.
- Preserve the input pointer-drag gesture's focus/generation checks, grapheme-safe offsets, bounded task delivery and reset behavior while adding any double-click recognition.
- Preserve click detail (0/1/2), finite viewport-relative coordinates, label forwarding, word-selection defaults and `dblclick` timing; only eligible same-target/generation pointer activations carry primary-mouse fields.
- Keep keyboard-generated activation distinct from pointer-generated click metadata and use verified specification defaults; `dblclick` remains its bounded MouseEvent subset.
- Keep pointer hit testing separate from text selection/caret queries. `pointer-events:none` must not suppress selection, keyboard focus, or `auto` descendants; event propagation still follows the actual hit target's DOM path.
- Keep CSS cursor resolution distinct from pointer target existence: the root element supplies the cursor over empty canvas space, while exiting the native window or losing focus restores the visible default cursor until the page is entered/refocused again. Cursor hiding must not alter target selection or gestures.
- Keep text-selection eligibility distinct from pointer target eligibility. `pointer-events:none` remains selectable when allowed; `user-select:none` blocks selection without redirecting pointer targeting, and an explicit `text` descendant can restore selection.
- Keep paint and hit precedence consistent, use bounded storage/scratch, and add no unsafe Rust.
- Keep main-size eligibility, known cross sizes, gaps, hidden-item behavior, unsupported-case block fallback and retained-capacity accounting deterministic.
- Keep external-page scripts disabled, hosted CI absent, and the no-PR/no-push rule in force.

## Do not assume

- Do not infer native keyboard, pointer, text-entry or IME acceptance from render captures or synthetic tasks.
- Do not infer broad CSS 3.0 or ECMAScript 2026 conformance from selected features.
- Do not claim production browsing readiness from the trusted-fixture runtime.
- Do not treat older render captures as verification of a later behavior change.

## PR / CI constraints

- Do not push or create a PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

### Completed bounded target — CSS `flex` shorthand

**Target and scope:** support the common CSS `flex` shorthand by compiling supported forms into one grouped cascade declaration. Keep the existing row Flexbox algorithms and fallback conditions; do not add wrapping, percentage/intrinsic sizing or min/max freezing.

**Before/after:** no `flex` shorthand was parsed. The parser now accepts `initial` (`0 1 auto`), `none` (`0 0 auto`), `auto` (`1 1 auto`), one or two finite nonnegative numeric factors, and one supported `auto`, pixel or unitless-zero basis in any valid component order. Omitted grow/shrink factors resolve to one and omitted basis to zero. A third unitless zero after two factors is recognized as the basis. Each valid declaration updates all three computed longhands together at its cascade position; invalid component lists produce no declaration. Eligible nowrap rows use the existing algorithms, while wrapped shorthand growth falls back to block flow.

**Invariants and risks:** `flex` remains non-inherited. `!important`, source order and longhand overrides continue through the existing cascade. `ComputedStyle` and `FlexItem` storage do not grow; the property/declaration representation was not benchmarked. The accepted basis/layout subset inherits the documented flex-basis limits and is not full Flexbox conformance.

**Verification:** focused parser/cascade/layout tests passed; the full style/layout suites passed 174/157. The full local gate passed workspace/example tests, strict Clippy, formatting and no-hosted-CI validation. Render smoke matched its fixture. Native render smoke matched nine baselines with tracked evidence unchanged. No dedicated visual shorthand fixture, native input acceptance or performance benchmark was run.

**Commit and review:** `7398995d91cce68496dec7ea652130488da99408` (`style: support bounded flex shorthand`) received a fresh GPT-6 Luna High review with no actionable findings. The reviewer passed the exact-diff check and focused shorthand tests; the author ran the full local gate and render smokes.

### Completed bounded target — uniform CSS `border-style: hidden`

**Target and scope:** accept case-insensitive `hidden` in the existing uniform `border-style` declaration and uniform `border` shorthand. Keep the existing three-component shorthand parser atomic, preserve its cascade ordering, and route hidden borders through zero used widths and no border paint. Collapsed-table conflict resolution is outside this target.

**Before/after:** the model and parser previously accepted only `none|solid`; `hidden` now reaches the existing `Border::used_widths()` path, so layout insets and border paint are zero while the stored width values remain available internally. Acrolium does not expose a CSSOM computed-style API, and no CSSOM computed-value claim follows from the internal width storage.

**Verification:** focused hidden-style parser/cascade and paint tests passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard; all 114 interactive-demo tests passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched its fixture. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No native pixel capture or performance benchmark was run for this style-only slice.

**Commit and review:** `91fcf69b2633a70702d4b02b2b287540ece2de22` received a fresh GPT-6 Luna High review with no actionable findings. The reviewer did not run tests.

**Known limits and stop reason:** hidden’s special border-collapsed-table conflict behavior remains unsupported, as do per-side colors and other line styles. Per-side styles are implemented in the current handover above. The `BorderStyle` enum is public, so downstream exhaustive matches must account for the new variant. Keep the product-readiness goal active.

### Completed bounded work — explicit trusted-fixture label activation

**Target and scope:** implement explicit `label[for]` activation for the supported visible Index fixture controls. Resolve the first same-tree target in tree order, submit label then associated-control clicks, preserve checkable pre-activation/cancellation/input/change behavior, and apply app-side focus only after a correlated worker result. Keep implicit labels, form submission, general WebIDL behavior and accessibility semantics out of scope.

**Before and after:** label text clicks previously reached the label listener but did not activate the associated control. The fixture now routes explicit checkbox/radio captions through the existing bounded worker path. App-side focus waits for the matching result; if combined pending-default capacity is saturated, one bounded activation slot retains the click and later input waits behind it.

**Verification performed:** the focused saturation test passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard, including all 106 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its fixture. `./scripts/assert-no-ci.sh` and `git diff --check` passed. CUA on the packaged preview showed radio-two caption selection; checkbox-caption interaction remained inconclusive. No physical hardware input or performance benchmark was run.

**Commit and review:** `65ea3e6` received a fresh GPT-6 Luna High review with a P2 finding: a full combined pending-default queue could submit the label click without a result ID, preventing the app from applying focus. `f222421` fixes this with deferred correlated submission, input ordering and a deterministic saturation test. A fresh GPT-6 Luna High review of `f222421` found no actionable findings. Reviewers did not run tests.

**Known limits and stop reason:** this slice covers explicit fixture labels and does not establish general HTML label conformance. Native CUA checkbox-caption response did not visibly change checkedness, and physical input remains unverified. Continue with the explicit text-input label path; keep external-page scripts disabled and do not create a PR or hosted CI.

### Completed bounded work — named radio controls

**Target and scope:** add checkedness for named radio inputs across the DOM, script property, browser task runner and trusted Index fixture. Enforce group exclusivity on explicit checkedness writes and user activation, preserve click cancellation rollback, dispatch bounded input/change events, support disabled controls, and add benchmark and evidence coverage. Keep explicit form-owner association, mutation-triggered group normalization and arrow-key navigation outside this slice.

**Before and after:** radio inputs previously exposed their initial checkedness for selector matching but rejected `input.checked` and did not have interactive group behavior. They now share the compact dirty checkedness state, and a compact node-ID index avoids scanning unrelated DOM nodes. User activation pre-checks before click listeners; canceled or interrupted activation restores the prior bounded state. Allowed activation dispatches input then change before the task's microtask checkpoint. The fixture adds two named options with separate Tab stops, pointer and Space activation, disabled routing, clipped focus outlines and live `:checked` paint.

**Invariants and risks:** groups use a nonempty exact name, same tree and nearest ancestor form. An explicit `form` attribute is isolated because owner resolution is not implemented. Each candidate performs live ancestry checks, so deep dense groups can take `O(R × D)`; the recorded sibling benchmark does not measure this shape. The radio index capacity is included in DOM memory accounting. The document root is derived from node index zero to avoid a new snapshot box allocation. This is not full HTML form-control, accessibility, CSS or JavaScript conformance.

**Verification performed:** focused DOM, script, browser and demo radio tests passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard, including all 100 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the deterministic trace. The CSS source-preserving lexical scan passed its strict lexical checks and adversarial self-test; grammar status was unknown, and a byte comparison confirmed existing fixture CSS was unchanged outside the inserted radio rules. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The optimized benchmark measurements and limits are recorded in `docs/evidence/radio-control-interaction.md`.

**Commit and review:** source commit `1c2a34dda3a44f198cf2742e6bf8709a91f30d5c` received a fresh GPT-6 Luna High review against `e8f18512cc4ebe3735ffd33bc435f80e22f37e84`. The reviewer found no actionable implementation findings and identified only the stale handover corrected here. It ran the exact-diff check and did not run tests. No code changes were made by the reviewer.

**Verification not performed:** the Mac was locked during CUA inspection, so no live window, physical keyboard/pointer input or pixel capture was observed. The benchmark is synthetic and does not establish page-level interaction latency, allocation or RSS.

**Known risks and stop reason:** explicit `form=` resolution, arrow-key radio navigation, form submit/reset, label activation, checkedness normalization after content-attribute/name/type/tree/connection changes, accessibility semantics, external scripts and native input acceptance remain open. This handover correction is required by the review finding before continuing to the normalization target.

### Completed bounded work — pressure-aware retry for page input

**Target and scope:** preserve focused input-selection tasks rejected because the page worker's fixed ingress queue is full or its admission lock is contended. Keep UI submission non-blocking, bound retained work, preserve task order and generation scope, and recover the final selection state.

**Before/after:** previously, a rejected release update could leave the DOM at an earlier selection with no retry. `PageWorker` now parks and unparks its owner thread for queued work, and `spawn_with_update_wakeup` also emits a coalesced capacity-only wake after rejected submissions can be retried. The interactive demo keeps rejected tasks in a second fixed 64-task FIFO and retries from its front when a worker update arrives. It clears that queue when the page generation changes and logs/drops excess if the deferred queue fills. Snapshot-only wake behavior remains unchanged.

**Invariants and limits:** ingress and deferred queues remain fixed-capacity; no UI-side waiting or unbounded backlog was added. Retry preserves FIFO order relative to later submissions. Capacity callbacks can arrive without a snapshot and coalesce with other update notifications. `spawn_with_snapshot_wakeup` does not issue capacity wakes, and `spawn` uses a no-op wake callback; owners of those workers must arrange another retry path. The extra pending queue reserves roughly 8 KiB of text payload at 128 bytes per task, excluding metadata. This does not guarantee lossless input under sustained overload.

**Verification:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the full local workspace/example tests, strict Clippy, formatting and no-hosted-CI guard. The browser crate passed 78 unit and 22 integration tests; the interactive demo passed 84 tests, including FIFO retry and final selection read by a later click. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`; pinned rustfmt, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No benchmark or native interaction run was performed for this slice.

**Commits and fresh review:** `a4c72f8136e41b529d2387cc60147da110243999` added the retry behavior. Its exact GPT-6 Luna High review found one P2 documentation mismatch, corrected in `fef21d049c50cdbf5f9cf42b219df0ab0631c4da`; a fresh exact review of that correction against `a4c72f8` found no actionable findings. Handover/evidence commit `5adab11` received a fresh GPT-6 Luna High review against `fef21d0`; its only finding was that capacity retries use a separate atomic flag instead of the one-slot snapshot/diagnostic notification. Correction commit `849ccf6` documents the distinction, and its fresh review found no actionable findings. The CSS target plan was refined to include literal HTML line-ending normalization before source work begins.

**Known risks and stop reason:** the bounded queue can still overflow, and capacity wakes are only available through the update-wakeup constructor. No measured UI-latency or memory/RSS claim is available. The slice is locally green and reviewed; continue with the planned CSS Text `white-space: pre` subset while preserving the review-per-commit and no-hosted-CI constraints.

### Completed bounded work — pointer-drag input selection

**Target and scope:** add generation-scoped pointer-drag selection to the existing focused trusted-fixture text input. DOM state stores an anchor/focus range on extended grapheme boundaries; the fixed-capacity browser task queue accepts selection updates and coalesces only adjacent updates with the same target and anchor. The macOS demo maps pointer-down, movement past the shared click threshold, and release into those updates.

**Before/after:** pointer-down previously positioned only a collapsed caret and dragging could initiate page selection. It now establishes a collapsed range and extends it during in-field drags, while preserving ordinary click caret behavior. A changed eligible focus offset is submitted during movement or release. Focus loss, Tab, pointer exit, reload and invalid target snapshots clear the captured gesture. A worker snapshot published while the pointer remains down preserves the active gesture.

**Invariants and limits:** input selection never enters page text/image selection. Pointer offsets are grapheme-safe UTF-8 byte positions. Selection tasks do not dispatch script callbacks or mutate the input value. Queue coalescing retains FIFO order around intervening events and uses fixed storage. Dragging outside the input currently holds the last in-field focus offset. If a changed release update is neither admitted nor coalesced because the worker queue is full or contended, the demo logs the outcome and does not retain that task for retry; the DOM can remain at an earlier admitted range.

**Verification:** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`. `cargo +1.87.0 fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. Focused range-setter, task-runner, queue-coalescing, demo routing, snapshot-interleaving and cancellation tests passed.

**Commit and review:** `fe9cd4276ddc9fe870d939b5a837b3344e05f75e` (`interaction: add pointer-drag input selection`) was reviewed against parent `05d4563a95f84bac0e2567016ba6de972d23b5fb` by a fresh GPT-6 Luna High agent. Its initial chrome-release concern was withdrawn after confirming the existing cleanup call chain. No actionable findings remain. The reviewer did not modify files.

**Native observation and limitations:** the demo compiled and started with interaction verification enabled, but CUA could not bind the duplicate app bundles. No native pointer gesture or pixel capture was observed. Selection is scoped to the focused fixture input, and dragging outside its hit region does not extend the range. IME, general text widgets, selection DOM APIs and external-page scripts remain unsupported.

**Stop reason:** this bounded source slice is implemented, locally green and reviewed. The queue-rejection behavior is a known interaction gap; address it with the planned fixed-capacity admission correction before continuing with CSS Text `white-space: pre`. Preserve the review-per-commit and no-hosted-CI constraints.

### Completed bounded work — focused text-input range selection

**Target and scope:** extend the bounded focused text-input contract across DOM state, the task runner, layout, paint and the trusted fixture's Shift-key mapping. Add an anchor/focus range on grapheme boundaries, post-keydown default movement, selected-range replacement/deletion, a clipped highlight behind text and deterministic worker/platform regressions. Keep selection APIs, pointer-drag, composition and external scripts outside this slice.

**Before/after:** focused text inputs previously had a caret and adjacent-grapheme editing only. The new range is visible and supports Shift+Left/Right, directional collapse, replacement and Delete/Backspace. Same-text replacement collapses the range without dispatching `input`; changed edits dispatch one bubbling composed `input` after mutation. Caret and anchor share one per-node state vector, so the selection state does not add another `Vec` field to `Document` or another sidecar allocation.

**Verification performed:** the full local workspace gate passed, including 71 browser tests, 46 DOM tests, 111 layout tests, 13 paint tests and 80 interactive-demo tests, along with strict Clippy and formatting. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the deterministic trace. `git diff --check` and `./scripts/assert-no-ci.sh` passed. No performance benchmark was run; memory-capacity accounting is covered by deterministic DOM tests.

**Commit and fresh review:** `acaae2edb97a0c384df8a8ec6c348575bf9a1d3f` (`interaction: add grapheme-safe input range selection`) passed a fresh GPT-6 Luna High source review with no actionable findings. The reviewer independently passed focused DOM, task-runner, layout and paint tests and the exact diff check. No native physical input or pixel capture is claimed.

**Known risks and stop reason:** this remains host-controlled keyboard selection for one focused, single-line trusted fixture control. Pointer-drag selection, bidi runs inside the control, horizontal scrolling, IME and the native display path remain unverified or unsupported. Continue toward full user interaction in small worker-bounded increments.

### Completed bounded work — CSS Text `white-space: normal|nowrap`

**Target and scope:** implement inherited `white-space: normal|nowrap`, leaving preserved-space modes and general CSS Text conformance out of scope. Updated `acro-style`, `acro-text`, `acro-layout`, the deterministic render trace, architecture coverage and testing strategy.

**Behavior and evidence:** declaration parsing accepts case-insensitive `normal` and `nowrap`; computed style inherits the property and `normal` is initial. The text planner can suppress allowed Unicode soft-wrap opportunities while retaining mandatory breaks. Layout applies the mode across inline descendants and images; `<br>` remains a forced break. Tests cover default and inherited values, explicit override, unsupported values, normal wrapping, no-wrap overflow, the override inside a no-wrap parent and forced breaks. The layout override test now selects the text node under `#reset`.

**Before/after and render comparison:** `normal` keeps the previous collapse/wrap path. The computed-style trace changed only by adding the default `white_space: Normal` field across styles; after removing that field, the new trace matched the old trace byte-for-byte. The native smoke passed its nine existing fixture frames, but none is a dedicated no-wrap pixel case.

**Verification and performance:** the corrected head passed the full local gate, formatting, render trace, native render smoke, no-CI guard and `git diff --check` as recorded above. Three optimized Unicode-layout benchmark processes per revision showed broad timing variation on both baseline and updated sources; the evidence supports no comparative performance claim.

**Commit and fresh review:** `9cc9947` introduced the feature. Its exact GPT-6 Luna High review found one P2 test-selection issue. `4541ace` corrected the test; its exact GPT-6 Luna High review found no actionable findings before subsequent work began.

### Completed bounded work — CSS Selectors Level 3 `:lang()`

**Target and scope:** implement `:lang(C)` over inherited HTML `lang` attributes, preserving nearest-ancestor overrides and treating a present empty value as unknown. Match ASCII-case-insensitive exact and hyphen-delimited prefix values, accept bounded unescaped CSS 2.1 identifier arguments, include pseudo-class specificity and one-simple-selector `:not()` matching, and verify indexed matching and rendered paint. Keep protocol/default language, XML `xml:lang`, CSS escapes, DOM-cached language state and full browser conformance out of scope.

**Before/after:** author stylesheet parsing previously rejected `:lang()`. The selector now walks from each matched element to the nearest HTML `lang` attribute and lazily memoizes that source, including the absent-language result, in pass-local scratch. A readiness bitset distinguishes uncached nodes from cached absence. The index and bitset are dropped after each style pass and do not alter DOM node size. Tests cover inheritance, overrides, empty values, case and prefix boundaries, negation, specificity, indexed candidates, mutation between passes and an engine text-paint result.

**Invariants:** a nearer empty `lang` blocks inherited language; `xml:lang` and protocol/default values do not participate; matching uses equality or a `C-...` boundary; scratch belongs to one immutable document and one style pass; no persistent language cache or full conformance claim is introduced.

**Verification and performance:** focused language style/engine tests passed, and `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 with workspace tests, strict Clippy and local policy checks. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, default-toolchain formatting, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The pinned Rust 1.87.0 rustfmt component was missing, so formatting used the installed default rustfmt. Two optimized full style-pass runs measured 6.3–7.8% added synthetic time over `.target` and 828 bytes to 25,380 bytes of language scratch payload; the documented maximum logical payload at 65,536 nodes is 264 KiB on the measured macOS arm64 target. The benchmark is not an isolated predicate, allocator/RSS or real-page bound. See [selector evidence](../evidence/style-selector-combinators.md#selectors-level-3-lang).

**Commit and fresh review:** `792e77cb6e2f2c8da59e85175c6430e69be8ab31` (`style: support CSS language selectors`) follows `5281ea9da22a7e0fa4b984605ea322dde5d10344`. A fresh GPT-6 Luna High reviewer found no actionable findings, independently passed 101 style and 31 engine tests, and confirmed `git diff --check` before the next commit began.

**Native observation:** the `--verify-interactions` app was launched at the reviewed source head. Injected CoreGraphics events produced link navigation, text selection, image selection, wheel scrolling at unchanged scene rebuild count, and the trusted-fixture JavaScript status update through its snapshot. These are OS-level injected events, not physical-device acceptance; clipboard and touchpad interactions remain unverified. See the current handover above for the exact native evidence.

**Stop reason and next target:** the language-selector slice is implemented, checked, benchmarked and reviewed. Continue with the bounded interactive CSS `:hover` target in the current handover, preserving scene-hit order and avoiding recomputation while the hovered element path remains unchanged.

### Completed bounded work — final adjacent-sibling selector combinator

**Target and scope:** add CSS Selectors Level 3 adjacent-sibling matching for `+`, only as the final combinator in a selector. Existing descendant/child chains may precede it. Preserve the selector candidate index, specificity and source-order cascade, then verify that the winning style reaches the engine's rendered text command.

**Before/after:** the style engine previously rejected `+`. It now finds the immediately previous element sibling while ignoring text and comment nodes, checks the left-hand compound, and applies any preceding descendant/child chain to that sibling. A per-style-pass scratch vector is built lazily only when an adjacent candidate needs it; it is indexed by arena `NodeId`, released with the style pass, and adds no retained DOM state. Tests cover comments/whitespace in selector source, malformed and unsupported chain placements, specificity and cascade, sibling boundary cases, indexed candidates and end-to-end render output.

**Invariants:** support only a final `+`; reject `~` and `+` followed by another combinator; ignore non-element siblings per Selectors Level 3; preserve existing candidate selection, declaration ordering and CSS property behavior. No persistent sibling cache or broad performance claim is introduced.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` passed 78 style tests and 21 engine tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI gate. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `cargo fmt --all -- --check`, `git diff --check`, `./scripts/assert-no-ci.sh` and the bundled strict CSS lexical scanner passed; the scanner reported `lexical_status=OK`, `grammar_status=UNKNOWN`, 18 nonempty tokens and no nesting errors. Two adjacent-fixture benchmark runs and one baseline run are recorded in `docs/evidence/style-selector-combinators.md`. They show about 10–13% added time on the measured synthetic workload, including sibling-map construction, and do not establish broad page performance. Native input and pixels were not observed for this selector slice.

**Commit and fresh review:** source commit `6868356` (`style: add bounded adjacent-sibling matching`) received a fresh GPT-6 Luna High review with no actionable findings. The reviewer independently ran the focused style/engine tests (78/21) and `git diff --check c0f4c54 6868356`; the author ran the full local gate and render smoke listed above. The review did not run the full workspace gate.

**Next bounded target:** this handover's native input attempt is recorded at the top. The UI bridge could not bind the demo bundle and delivered no pointer, keyboard or scroll event. The bounded `:first-child` and `:last-child` work follows this adjacent-sibling change; see the current handover for its commit, review, and next target.

### Completed bounded work — budgeted `className` mutation

**Target and scope:** expose existing-element `className` reads and writes in the trusted-fixture bridge. Preserve other attributes/order and enforce per-document attribute and aggregate-string limits atomically. Prove that a trusted worker click publishes the class change and that the supported class rule changes computed style through the full render pass.

**Before/after:** the binding previously exposed existing text-node mutation but no class mutation, so JavaScript could not change a class-based style. It now supports `element.className`; equal writes are no-ops, direct Symbol values are rejected, other values use the captured `String` intrinsic, and changed writes update the document revision. The demo's delegated action adds `script-ran`; the worker snapshot contains it and a full fixture render computes CSS green `(0, 128, 0)` for the status text.

**Invariants:** no node creation/removal, exact lowercase `class` attribute updates, stable unrelated attribute order, existing generation/wrong-kind checks, atomic document budgets, no incremental renderer claim, external scripts disabled.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-dom` passed 20 tests; `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed 47; the focused worker/render test passed; `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and the no-hosted-CI policy gate; `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The tests establish CPU-side snapshot and computed-style behavior, not native presentation. App inventory showed two demo bundles with the same identifier; binding by bundle ID was ambiguous, and binding the exact app path timed out after 30 seconds. No native click or selection was observed.

**Commit and review:** `7a07b95` (`script: support bounded className mutation`) was reviewed by a fresh GPT-6 Luna High subagent, which found the P1 invalid-UTF-8 conversion bug and stale handover status. Commit `cce3454` fixes the conversion and was reviewed by a fresh GPT-6 Luna High subagent. Documentation commit `707da8f` attempted to record its review; its fresh review found a moving `HEAD` claim and a missing commit record. Commit `c0f4c54` attempted that correction; its fresh review found that it did not identify itself or state its review status. This handover now records `c0f4c54` and that finding. Each reviewer passed its exact-diff check and did not run tests. The UTF-8 correction passed the focused and full local gates listed below.

**Next bounded target:** the selector review and native input attempt recorded in this handover are complete; see the current handover at the top for the `:first-child` slice and the next review-gated target.

### Completed review correction — validate JavaScript UTF-8 boundaries

**Target and scope:** close the P1 in `7a07b95` by using `JsString::to_string()` at every JavaScript-to-Rust string boundary in `acro-script`, including element lookup, class/text mutation and primitive string results. Reject strings containing unpaired surrogates safely because DOM and public result strings currently use Rust UTF-8 `String`.

**Before/after:** the pinned `to_cstring().as_str()` path relied on QuickJS's invalid UTF-8 CESU-8 representation for unmatched UTF-16 surrogates and rquickjs's unchecked `from_utf8_unchecked`. The current fix uses rquickjs's UTF-8-validating `to_string()` and reports conversion errors through existing script evaluation failure paths. Tests cover an unpaired surrogate for lookup, `className`, text-node data and returned primitive strings; rejected DOM writes preserve attributes, text and mutation revision.

**Invariants:** no unsafe Rust; keep document byte caps after validated conversion; normal Unicode strings preserve existing outputs; no external scripts or API broadening.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 47 tests after the fix. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the full workspace, strict Clippy, formatting and no-hosted-CI gate. Final `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` also passed.

**Commit and review:** corrective commit `cce3454` (`script: reject invalid UTF-8 from JavaScript strings`) is committed and reviewed by a fresh GPT-6 Luna High subagent. The reviewer confirmed the conversion, byte-cap placement and atomic mutation behavior, and found stale handover wording. Documentation commit `707da8f` attempted to correct it; its fresh reviewer found a moving `HEAD` claim and an omitted commit record. Documentation commit `c0f4c54` attempted that correction; its fresh reviewer found the handover did not identify `c0f4c54` or state its review status. This handover now names that commit and records the P2 finding. Reviewers passed exact-diff checks and did not run tests. The author reran the 47-test script suite and full local gate after the code correction.

**Next bounded target:** CSS Selectors Level 3 adjacent-sibling matching was completed and reviewed below. Native input observation was attempted as recorded in the current handover, and the UI bridge could not bind the app. The current handover records the next review-gated CSS target.

## Repository state at preceding handover

- Repository: `acolium/acolium-dev`.
- Branch: `codex/product-readiness-css-js-2026-10-23`, based on merged `main` at `774aab3`.
- Commit `2ed02e3` (`demo: delegate trusted fixture click`) adds a fixture-body click delegate guarded by the explicit `#run-script` target and body `currentTarget`. A fresh GPT-6 Luna High review found no implementation issues and one P2 stale handover target; this handover update records the completed integration and continuation. The reviewer did not run tests.
- Handover correction `ed593ac` (`docs: clarify delegated click target`) received a fresh GPT-6 Luna High review with no actionable findings. The reviewer confirmed that `#run-script` is the clickable link and `#script-action` its fragment destination; `git diff --check ed593ac^ ed593ac` passed. The reviewer did not run tests.
- Handover commit `de2fcb7` (`docs: record click listener review outcome`) received a fresh GPT-6 Luna High review with no actionable findings; `git diff --check d50db72 de2fcb7` passed. The reviewer did not run tests.
- Commit `97e3b9f` (`script: support click listener removal`) received a fresh GPT-6 Luna High source review. It found a P2 dispatch-iteration bug when a callback removes an earlier registration and itself, which could skip later eligible listeners, and a P2 stale handover statement that said the commit was still pending. The reviewer did not run tests. Commit `7881205` (`script: preserve pending click listeners`) fixes the iterator and adds the regression; its fresh GPT-6 Luna High review confirmed the implementation and test, found no implementation findings, and flagged one stale handover status. The reviewer did not run tests; `git diff --check 7881205^ 7881205` passed. This documentation follow-up corrects that status before work continues.
- Commit `1696083` (`docs: record click listener iterator review`) received a fresh GPT-6 Luna High review with no actionable findings. The reviewer confirmed that the handover accurately distinguishes the reviews, test evidence and unresolved native input; `git diff --check 1696083^ 1696083` passed. The reviewer did not run tests or the app.
- `f3dfc88` (`script: add bounded trusted click listeners`) received a fresh GPT-6 Luna High review with three actionable findings: page code could call the global dispatcher with no arguments to clear the registry and reset the 64-listener cap; one throwing callback prevented later callbacks on that target from running; and callback references remained rooted until a later wrapper/dispatch noticed the new generation. Commit `d50db72` addresses these with a private Rust-held dispatcher/reset control, per-listener exception handling and eager map clearing. Its fresh GPT-6 Luna High review found no actionable findings. The reviewer did not run tests.
- Commits `2709cfa`, `170c2b8` and `b435cf2` passed fresh GPT-6 Luna High source reviews with no implementation findings. Documentation follow-ups corrected stale handover wording; `9e17ea5` (`docs: mark wake bridge handover under review`) passed a fresh review with no actionable findings and `git diff --check 1a8f19e 9e17ea5` passed. Reviewers did not run tests. The live trusted-fixture worker is committed as `ef009fc` and reviewed; `4feb34f` corrected its example-only direct dependency placement. Commit `628d1d6` clarified that the library source lacks direct references but the example uses both crates. Reviewers of `628d1d6` and `8189423` found successive P3 stale handover status claims; `def58ad` corrected the latter and passed a fresh GPT-6 Luna High review with no actionable findings. Native Winit event-loop delivery and a real user click remain unverified.
- The trusted-fixture worker commit `bbc1a5a` received a P2 review finding because a callback panic left ingress accepting tasks; `6d663ff` added panic retirement, and its fresh review found a shutdown-notification race. `0748cc4` keeps the notification sender alive until ingress retirement, closing that race. A fresh GPT-6 Luna High review of `0748cc4` found no actionable findings and `git diff --check 6d663ff 0748cc4` passed. At that head, the focused browser tests and full local workspace gate passed, including strict Clippy, formatting and the no-hosted-CI policy check.
- `ef009fc` (`macos: connect trusted fixture worker to live demo`) received a P2 finding from a fresh GPT-6 Luna High review: `acro-foundation` and `acro-script` should remain target-specific dev-dependencies because the package library source does not directly use them. `4feb34f` (`macos: keep demo script deps optional`) moves them back to target-specific dev-dependencies. Its fresh GPT-6 Luna High review found a P3 handover wording issue: the example directly uses both crates although the library source does not. `628d1d6` clarified that distinction; its review found a P3 stale repository-state summary, corrected by `8189423`. Review of `8189423` found another P3 stale claim that the status correction still needed pre-commit checks even though they had passed; the reviewer confirmed the dependency graph and ran source inspection and `git diff --check`, not tests. `def58ad` records the completed status correction; its fresh review found no actionable findings. Native wake delivery and real native click behavior remain unverified.
- The aggregate document-budget commit `86b9abaa3ce4791924aa264b3f0c376893ad5e52` was reviewed by GPT-6 Luna High with no actionable findings. The trusted-fixture binding commit `cc422b298f7bc9e0608f98a7a69fe7f51d29e946` received a P2 review finding because same-node wrappers lacked object identity. Commit `b02f0e2` corrected this with generation-scoped weak wrapper caching and identity tests; a fresh GPT-6 Luna High review found no actionable findings before this queue work began. `e62eba27b227ca83bc7dafd0fd5d4472afe42583` added the bounded generation-scoped task queue and was reviewed by a fresh GPT-6 Luna High agent with no actionable findings. `9fbc3a81d98373467c49764c69884fc87d484b30` added bounded task checkpoints; its fresh GPT-6 Luna High review found no actionable findings and confirmed the checkpoint/job bounds, retirement and handover claims. The initial snapshot implementation `a536dd864a100f24c80be474a8e9604fa54e8925` received a P2 review finding because concurrent captures could clone full documents in parallel. `978d6282bc0ac99b216215020a2180ccd945f4bc` added a per-mailbox in-flight reservation; a fresh GPT-6 Luna High review found no actionable findings. Documentation commit `030bd40` records that finding and correction; a fresh GPT-6 Luna High review against `978d628` found no actionable findings, and `git diff --check 978d628 030bd40` passed. Reviewers performed source reviews and diff checks only, not tests.
- The plan commit `5c2fe8c` received a fresh GPT-6 Luna High review that found a P2 wording issue: the worker acceptance could imply that a consumer observes every revision, despite latest-only coalescing. This correction states that intermediate revisions may be coalesced and the latest stable revision is the observable guarantee. `git diff --check 030bd40 5c2fe8c` passed; no tests were run.
- Correction commit `8de9dbf` was reviewed by a fresh GPT-6 Luna High agent with no actionable findings. It confirmed the worker plan matches the mailbox's latest-only behavior; `git diff --check 5c2fe8c 8de9dbf` passed, and no tests were run.
- The current stylesheet-media work is committed as `9b13367` (`style: apply embedded media attributes`), following `8bad520` (`style: reject empty media groups`) and `61d3594` (`style: support viewport media groups`). `8bad520` received a fresh GPT-6 Luna High review with no actionable findings. The fresh review of `9b13367` found no behavior defects and one stale API-doc sentence. Commit `1099abc` corrected that sentence; its fresh review found that the API docs still claimed positive `print` queries match, although the viewport models a screen environment. `d447e96` corrects the API contract and synchronized architecture, evidence, roadmap and handover claims; it received a fresh GPT-6 Luna High review with no actionable findings. Earlier commits `5368bf7`, `fd78817`, `9b5d8e8`, `edc3763`, `7ef8ec8` and `67e469c` are recorded below. The first review of `9b5d8e8` found that an unmatched parenthesis at the end of a comma-separated list erased an earlier valid match; `fd78817` fixed this and passed a fresh review. Reviewers performed source reviews only and did not execute tests.
- PR #17 is merged at the base. This branch has no upstream or known PR association. Do not create a PR without explicit human instruction.
- No hosted CI configuration is present. Keep `.github/workflows/` absent.

## Long-term target

Move Acrolium toward a usable browser with growing CSS capability, an ES2026-aligned JavaScript runtime, and reliable mouse, trackpad, keyboard, text/image selection, navigation, and accessible interaction. The project remains far from full standards coverage; each increment must name its supported subset and carry deterministic evidence.

## Completed bounded work — trusted-fixture click bubbling

**Target and scope:** bubble validated trusted-fixture clicks from an element target through its ancestor elements in target-to-root order. Expose stable `event.target`, per-callback `event.currentTarget`, `event.bubbles`, and `stopPropagation()`. Keep the path internal to the owner-thread bridge; do not add capture, options, other event types, parser-discovered scripts or external scripts.

**Before/after:** click callbacks previously ran only on the direct target. Dispatch now also reaches ancestor listeners, including when the target itself has none. The frozen event keeps the original target, changes `currentTarget` and `this` for each listener element, reports `bubbles: true`, and returns `currentTarget` as `null` after dispatch. `stopPropagation()` finishes the current element's listeners before stopping ancestors. Listeners added during dispatch wait for the next click; a listener removed before its turn is skipped. Callback errors do not prevent other listeners allowed by propagation from running. The private listener map uses numeric node IDs inside the generation map, and dispatch walks the existing parent links without materializing an event-path array.

**Invariants:** preserve the 64-active-listener cap, duplicate suppression, registration order, private Rust dispatch control, runtime/document-generation checks, eager release on removal/rebind, callback exception continuation and runtime interrupt budget. Work remains bounded by the document node maximum and listener cap. No dispatch latency benchmark is claimed. Keep capture, listener options, `stopImmediatePropagation`, keyboard events and external scripts unsupported.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 45 tests, including target-to-root order, ancestor-only delivery, event target/currentTarget identity, currentTarget reset, propagation stop and cross-path listener mutation/error handling. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and the no-hosted-CI policy gate. `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo` passed all 25 tests. Format, no-hosted-CI and diff checks were rerun after the handover edit. No native input was observed; CUA could not bind the demo window in the earlier run.

**Commit and fresh review:** `7cf8588` (`script: bubble trusted fixture clicks`) is committed. A fresh GPT-6 Luna High source review found no implementation issue and one P2 handover finding: this section still described the implementation as awaiting commit and review. Commit `8cadcd9` records that result; its fresh GPT-6 Luna High review found one P2 planning typo because the next target named the fragment destination as the clicked anchor. The reviewer found no other issues, confirmed this section's review/test and verification claims, and passed `git diff --check 8cadcd9^ 8cadcd9`. Neither reviewer ran tests. This documentation follow-up identifies the actual clickable node before demo integration.

**Continuation recorded at that handover:** the delegated interactive-demo integration is completed below. The bounded `className` target described in the current handover is its successor.

## Completed bounded work — delegated trusted-fixture click

**Target and scope:** exercise the event bubbling path in the live demo's trusted worker by registering the fixed click listener on the fixture body. Keep task submission restricted to activation of the explicit `#run-script` link whose destination is `#script-action`.

**Before/after:** the worker previously registered its listener directly on the action link. It now delegates to the body, and the callback runs only when `event.target` is the action link and `event.currentTarget` is the body. The visible status text still changes through the worker snapshot path; the same document generation retains its action count across fragment navigation.

**Invariants:** preserve the explicit native route and node allowlist, owner-thread runtime and snapshot handoff, bounded worker ingress and full UI-owner style/layout/paint rebuild. The callback ignores other bubbled targets. No general native event forwarding, parser-discovered scripts or external scripts are enabled.

**Verification performed:** the focused delegated-worker test passed; all 25 `interactive_demo` tests passed; `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and the no-hosted-CI policy gate. `git diff --check` passed. These CPU tests prove the worker callback sees the required target/currentTarget because the status update is gated on both identities. No native input was observed in this turn; the earlier GUI binding attempt remains inconclusive.

**Commit and fresh review:** `2ed02e3` (`demo: delegate trusted fixture click`) is committed. A fresh GPT-6 Luna High review found no implementation issues and one P2 stale handover target, recorded above. The reviewer confirmed the event guard, allowlist, worker lifecycle and regression, and passed `git diff --check 2ed02e3^ 2ed02e3`; it did not run tests. Commits remain local; do not create a PR without explicit instruction.

**Continuation recorded at that handover:** expose `Element.className` on existing wrappers and route writes through the document's bounded attribute mutation. This target is the implementation being completed in the current handover; its succeeding target is listed above.

## Completed bounded work — trusted-fixture click listener removal

**Target and scope:** add `removeEventListener("click", callback)` for trusted fixture element wrappers. Remove only the matching callback from that element in the current generation, reclaim one of the 64 active-registration slots immediately, and preserve the order of remaining callbacks. Do not add listener options, other event types, bubbling or parser-discovered scripts.

**Before/after:** the prior listener subset supported registration only. It now supports node-local removal; missing/repeated removals are no-ops, removing the final callback releases the registry entry, and successful removal immediately frees capacity. Fresh review found that index-based iteration could skip a still-pending callback when the running listener removed itself and an earlier registration. Dispatch now marks each eligible record pending at event start and consumes pending records by state, without allocating a callback array; removed listeners are skipped and additions wait until a later dispatch. A regression covers removal of an earlier and the current callback while a later one remains eligible. Captured `Map.delete` and `Array.splice` intrinsics keep page monkeypatches from changing registry cleanup.

**Invariants:** preserve the 64-active-listener cap, duplicate suppression, registration order, runtime/document-generation ownership, private Rust dispatch control, callback exception continuation, and bounded dispatch behavior. Keep listener maps and wrapper maps clearable on rebind/extraction. No parser-discovered or external-page script execution is enabled.

**Verification performed:** after the review correction, `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 41 tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and the no-hosted-CI policy gate. `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo` passed all 25 tests. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The application command launched the interactive demo and printed its initial scene and verification targets, but CUA could not bind the window: bundle-ID lookup found duplicate app bundles and path-qualified lookup timed out. No native click or other native input was observed.

**Commit and fresh review:** `97e3b9f` received the two findings recorded above. `7881205` contains the dispatch-iteration fix and regression; its fresh GPT-6 Luna High review confirmed both, found no implementation findings, and identified the stale status corrected by `1696083`. The reviewer did not run tests. `1696083` corrected the handover and passed a fresh GPT-6 Luna High review with no actionable findings; the reviewer did not run tests.

**Next bounded target:** click bubbling and its interactive-demo integration are recorded above. Continue with the bounded class mutation target described there.

## Completed bounded work — correct trusted-fixture click dispatch

**Target and scope:** close the three findings from the fresh review of `f3dfc88` while preserving its bounded click-listener contract. Keep callbacks on the owning runtime, scope registrations to the current runtime/document generation, validate each native target before dispatch, and run callbacks under the existing QuickJS interrupt budget. The demo uses only a fixed trusted-fixture script. Do not enable parser-discovered or external-page scripts.

**Before/after:** `f3dfc88` added `Element.addEventListener("click", callback)` for functions on elements, duplicate suppression and a 64-registration generation cap. Review found that the page-visible dispatcher could reset the registry, callback failure could skip remaining listeners, and old callback closures remained rooted after rebind. The correction stores dispatcher/reset functions as private Rust-side QuickJS handles, clears listener and wrapper maps synchronously before document replacement or extraction, and continues through later callbacks before reporting the first callback error. The registry cannot be cleared by evaluated code. Bubbling, capture, listener removal, options and other event types remain unsupported.

**Invariants:** preserve page-worker ownership, document mutation budgets, task ordering, microtask checkpoints and latest-only snapshot behavior. The callback registry retains at most 64 callback references per document generation; rebind/extraction removes registry roots before changing document state. The private cleanup calls no page callbacks and clears maps bounded by the active document and listener cap. Closure graphs remain bounded by the QuickJS heap. Do not claim general DOM/WebIDL or external-script support.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 34 tests, including regressions for the private dispatcher, cap-bypass resistance, later listener execution after a callback throws and collection of the old callback after rebind. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace check/tests, strict Clippy, formatting and the no-hosted-CI policy check. `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo` passed all 25 tests. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The `f3dfc88` and `d50db72` reviewers did not run tests. CUA could not attach to the running app bundle after two 30-second timeouts, so a real mouse click remains unverified.

**Commit and fresh review:** `d50db72` (`script: close trusted click listener review gaps`) is committed. A fresh GPT-6 Luna High review found no actionable findings; the reviewer did not run tests.

**Known risks and stop reason:** at the `d50db72` checkpoint, native Winit click delivery and the visible click-count update remained unverified. That checkpoint had direct-target click listeners only; later bounded work adds removal and bubbling. Keyboard event callbacks, parser-discovered scripts and network scripts remain unsupported. Startup latency and dispatch latency are unmeasured.

Keep `.github/workflows/` absent and do not create a PR without explicit human instruction.

## Completed bounded work — coalesced snapshot-ready callback

**Target and scope:** let a live event-loop owner wake when a new document snapshot is published, while keeping the existing one-slot worker notification and latest-only mailbox bounded. Add an optional `PageWorker::spawn_with_snapshot_wakeup` callback; preserve `spawn` as a no-callback convenience. Clear the coalesced notification before each non-blocking or timed snapshot take so a later publication can signal again. Update runtime, performance, testing, evidence, roadmap and handover docs.

**Before/after:** the worker had an internal one-slot channel used by blocking tests, but a UI owner with an idle event loop had no non-blocking wake callback. The callback now runs only when a changed snapshot first fills that slot. Revisions published while the slot remains full replace the pending snapshot without enqueueing additional wake requests. Snapshot consumption drains the slot before reading the latest document.

**Invariants:** callbacks run on the worker thread and must return promptly; they only signal the owning event loop and must not render or mutate UI state. A callback panic retires the worker through the existing panic boundary. The notification capacity remains one, intermediate document revisions may coalesce, and a publication racing a snapshot read either appears in that read or leaves a fresh pending signal.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-browser page_worker::tests::snapshot_wakeups_coalesce_until_the_latest_snapshot_is_taken` passed. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and the local no-hosted-CI policy gate. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The focused regression proves first wake, no repeated wake while occupied, latest document delivery and wake rearming after take. Strict Clippy first flagged helper argument count and one collapsible condition; grouping the callbacks and simplifying the condition resolved both, and the full gate then passed.

**Commit and review:** `170c2b8` (`browser: add coalesced snapshot wake callback`) passed a fresh GPT-6 Luna High source review with no actionable findings; the reviewer did not run tests.

**Completed bounded target:** add the macOS user-event route that a live worker can use to wake the UI owner. The newer integration section above connects that route to the fixture worker; only the fixture action is forwarded, and page listener semantics remain unimplemented.

## Completed bounded work — macOS Winit user-event bridge

**Target and scope:** let a worker callback wake the native UI owner without exposing Winit types to browser or demo core. `MacWindowHandler` accepts an opaque `Arc<dyn Fn() + Send + Sync>` waker and receives a `user_wakeup` callback; `run_native` backs the waker with `EventLoopProxy<()>`, and the Winit handler dispatches user events on the UI thread, synchronizes the cursor and requests redraw. At this commit, the live demo did not yet own a `PageWorker`; the current integration is recorded above.

**Before/after:** the worker can request a wake through a coalesced callback, but the platform adapter had no route to the event loop. The adapter now provides a Winit user-event path to its application handler.

**Invariants:** the opaque callback only calls `EventLoopProxy::send_event`; it does not touch UI state. `user_wakeup` runs on the event-loop owner. Closed-loop send failures are ignored because the UI is no longer available. The wake event requests redraw after the handler has had a chance to apply state.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-platform-macos --all-targets` passed (7 platform adapter tests, 22 interactive-demo tests and 1 native-render example test), including a deterministic check that user wake dispatch reaches the application handler. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, strict Clippy, formatting and local policy gates. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The test dispatches a user wake directly to the UI handler; it does not execute a real OS event-loop proxy.

**Commit and review:** `b435cf2` (`macos: route worker wakes through user events`) is committed. A fresh GPT-6 Luna High source review found no implementation findings and one P2 documentation finding: this handover incorrectly said the bridge was uncommitted and awaiting review. Documentation commit `23ee4f8` records that outcome. Its fresh review found one P2 stale status phrase in the top-level summary, while confirming this bridge record is accurate; the reviewer ran no tests. Commit `9e17ea5` corrects the summary and passed a fresh GPT-6 Luna High review with no actionable findings; `git diff --check 1a8f19e 9e17ea5` passed. Native macOS event-loop proxy delivery remains unverified.

**Completed bounded target:** create the live demo's worker from its retained trusted fixture document, forward the fixture action non-blockingly, consume snapshots on the owner callback and retire/restart workers across document-generation changes. The current bounded follow-up is listed at the top of this plan. Native gesture acceptance remains unverified.

## Completed bounded work — latest-only document snapshots

**Target and scope:** add a generation/revision-tagged, one-pending-slot `Document` snapshot mailbox, enforce configured logical DOM budgets before cloning, coalesce obsolete pending revisions, suppress unchanged captures and reject stale generations/revisions. Let `PageTaskRunner` capture only after its task checkpoint completes. Update the system/runtime architecture, testing, performance, roadmap and handover documentation.

**Before/after:** the runner previously preserved a mutated document but had no bounded way to hand an updated immutable document to another owner. `LatestDocumentSnapshot` now clones only a changed, within-limit document, stores at most one pending snapshot, and exposes that data to another thread. `PageTaskRunner::capture_document_snapshot` rejects capture while a checkpoint remains pending. Renderer/worker integration remains for a later target.

**Invariants:** never capture while microtasks remain; keep clone work and destruction outside the mailbox lock; retain at most one pending snapshot and one in-flight clone per mailbox; retry `CaptureInProgress`; do not claim logical DOM counts bound allocator capacity, RSS or clone latency; do not claim page-worker, renderer or native-event integration.

**Review finding and correction:** the first implementation commit `a536dd8` received a P2 finding from a fresh GPT-6 Luna High reviewer: concurrent `capture` calls could each clone a full document before the one-slot mailbox serialized publication. This correction adds one in-flight capture reservation per mailbox. Other callers get `CaptureInProgress` and can retry; a reservation guard clears the state on all return paths. A regression verifies the retry outcome and release of the reservation. The reviewer did not run tests.

**Correction validation performed at `978d628`:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed (32 unit tests, 10 navigation URL tests and 12 stylesheet-reference tests). `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the workspace suite, strict Clippy and local policy gates. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. Render and native interaction smokes were not run because this slice does not change rendering or native event behavior.

**Commit and fresh review:** `a536dd864a100f24c80be474a8e9604fa54e8925` received one P2 finding: concurrent capture calls could allocate duplicate full-document clones. `978d6282bc0ac99b216215020a2180ccd945f4bc` added a one-in-flight reservation, explicit retry outcome and guard cleanup. A fresh GPT-6 Luna High review of `978d628` against `a536dd8` found no actionable findings; `git diff --check a536dd8 978d628` passed. The reviewer did not run tests. The reservation regression simulates an active reservation rather than racing two complete capture calls; the state admission path is serialized by the mailbox mutex.

**Known risks and stop reason:** snapshots are full `Document` clones; logical DOM caps do not bound allocator capacity, clone latency, RSS or consumer-held copies, and no clone benchmark was run. The worker has no native event, page listener, renderer or UI consumer connection. The worker slice is complete; the overall CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Completed bounded work — dedicated trusted-fixture page worker

**Target and scope:** place `PageTaskRunner` on a dedicated owner thread with the required native stack; accept generation-scoped tasks through bounded, non-blocking ingress; finish each task's microtask checkpoint before dispatching the next; publish changed DOM snapshots after completion and expose worker shutdown/runtime-retirement outcomes.

**Before/after:** the task queue, checkpoint runner and latest-only snapshot mailbox were independent scheduler primitives. `PageWorker` now composes them on a 2 MiB owner thread with a 64-record fixed queue ingress, non-blocking admission, adjacent pointer-move coalescing, a one-slot wake notification with an optional coalesced callback, and a latest-only versioned mailbox. The initial document revision seeds the mailbox so a no-op first input does not publish a redundant full clone. Checkpoint-limited runtime retirement preserves and publishes the last document snapshot when it fits. No native event, page listener, renderer or scene integration was added.

**Invariants:** `ScriptRuntime` and handles stay on the worker thread; the trusted host dispatch callback must return promptly and cannot perform network/UI round trips; each task completes or retires before another dispatch; microtasks remain bounded to 256 jobs per slice and 4,096 per task; ingress holds at most 64 queued tasks; snapshots publish only after checkpoints and may coalesce intermediate revisions; caller submission does not wait on worker execution; shutdown rejects later submissions and discards queued/unpublished work after the current synchronous host callback or pump slice returns; explicit `shutdown` joins, while dropping a worker requests stop and detaches to avoid blocking page teardown; the worker stack is explicitly 2 MiB. A worker thread and runtime limits are not security isolation.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed 38 unit tests, 10 navigation URL tests and 12 stylesheet-reference tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the complete workspace suite, strict Clippy, formatting and no-hosted-CI policy check. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` also passed. A fresh commit review will be recorded before stopping. No renderer, native-input or live app evidence is claimed.

**Review findings and corrections:** the fresh review of `bbc1a5a` found that a panic in the trusted dispatch callback could unwind the worker before ingress was marked stopped, allowing later submissions to report `Queued`. Commit `6d663ff` catches worker-loop unwinds, retires ingress, exposes `WorkerPanicked`, and adds a panic regression. Its fresh review found a race because snapshot-channel disconnection could wake a consumer before `finish_worker` retired ingress. The current correction keeps the notification sender alive until after `finish_worker`, making disconnection observable only after submissions have been stopped; the regression then checks that later submissions return `WorkerStopped`.

**Corrective verification:** after `6d663ff`, `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed 39 unit tests, 10 navigation URL tests and 12 stylesheet-reference tests, and `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the complete workspace suite, strict Clippy, formatting and no-hosted-CI policy check. Commit `0748cc4` passed focused browser tests, the complete local workspace gate, formatting, `./scripts/assert-no-ci.sh` and `git diff --check`; its fresh GPT-6 Luna High review found no actionable findings. The reviewer verified sender/disconnect ordering and the post-wait `WorkerStopped` regression; the review was source-only.

**Completed bounded target:** connect the live macOS demo to worker lifecycle, the trusted fixture action's typed click task and UI-owner snapshot rendering through the routed wake event. Same-document fragments preserve the worker generation; reload and cross-page navigation replace it. Only the fixture action is forwarded. Native gesture acceptance remains separate and still needs observation in a functioning GUI session.

## Completed bounded work — UI-model snapshot consumer

**Target and scope:** add a render-owner model consumer that rejects stale generation/revision snapshots, runs full style/layout/paint using the current UI-owned measurer, replaces the scene and synchronizes link/text/image controllers. Prove the path with a real `PageWorker` snapshot in deterministic demo-model tests.

**Before/after:** the worker published versioned snapshots but no UI-side code applied them. The model now validates generation/revision before render, installs accepted output, retains the updated document for later viewport rebuilds, and scene replacement clears old text/image selection while link state is refreshed against the new geometry. The app event loop still does not own or poll a worker; native inputs are not submitted to it and the new platform wake route is not yet connected to a live worker in the demo.

**Invariants:** all rendering and interaction-controller mutation stays on the UI model; snapshots with stale generation/revision are rejected before rendering; full style/layout/paint runs on each accepted snapshot; later resize re-renders the retained updated DOM; no incremental rendering or live page-event support is claimed.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-platform-macos --example interactive_demo --locked` passed all 22 tests, including worker snapshot consumption, changed text hit data, resize persistence, stale version rejection, link-focus reset and stale text/image-selection removal. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace check/test and strict Clippy gates, formatting and the no-hosted-CI policy check. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The not-yet-wired consumer method carries a scoped dead-code annotation; remove it when the live event loop calls the consumer. Live application input was not run because the app does not yet own a page worker.

**Commit and review:** `2709cfa` (`demo: consume worker snapshots on the render owner`) passed a fresh GPT-6 Luna High source review with no actionable findings; the reviewer did not run tests.

**Known risks and stop reason:** applying snapshots is presently a model-level path, not an end-to-end application path; snapshot consumption must not block the UI; the adapter now routes the ready callback through a user event, but live worker ownership and snapshot consumption remain unconnected. The bounded model-consumer target is complete; continue immediately with live worker/event-loop wiring. The broader CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Completed bounded work — CSS box sizing

**Target and scope:** support `box-sizing: content-box|border-box` for explicit non-replaced block width/height, width min/max constraints, table-cell heights, and replaced-image dimensions. Updated `crates/acro-style/src/lib.rs`, `crates/acro-style/src/css.rs`, `crates/acro-layout/src/lib.rs`, the baseline render trace and the architecture, testing, performance and roadmap documents.

**Before/after:** explicit CSS dimensions were always interpreted as content-box sizes. They now follow the computed box-sizing mode; inner sizes floor at zero when padding and borders exceed the specified border-box size. `auto` remains content based, and image geometry uses the same used-size rule.

**Invariants:** percentages still resolve against containing-block content width; min/max constraints clamp content size; fragment geometry remains shared by paint and interaction; `ComputedStyle` remained 140 bytes on the measured macOS arm64/Rust 1.95.0 target.

**Commit and review:** `fba7f75` was reviewed against `a953d2e` by a fresh GPT-6 Luna High subagent, which reported no findings before any subsequent commit.

**Verification performed at `fba7f75`:** `cargo fmt --all`; `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style` (40 passed); `CARGO_NET_OFFLINE=true cargo test --locked -p acro-layout` (80 passed); `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` (workspace tests, strict Clippy, format and local policy gates passed); `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` (trace matched after expected debug fields were updated); and `git diff --check` passed before commit. The first render-smoke run exposed the new computed-style debug field in the golden trace; the fixture was updated and the exact smoke then passed.

## Native interaction observation and gap

`CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed at `74c4958`, capturing all nine frames with tracked evidence unchanged. The interactive demo also built and launched. After the user authorized commands outside the sandbox and application runs, CUA still could not attach: the bundle identifier matched two apps, and opening `/Users/cyfung/Documents/GitHub/acolium-dev/target/AcroliumInteractiveDemo.app` timed out. No pointer, live cursor delivery, keyboard, drag-selection, clipboard or scroll input was observed. Treat native interaction acceptance as unverified, not failed or passed. CPU replay and native pixel captures are available deterministic evidence, but neither proves live input works.

## Completed bounded work — inherited CSS cursor

**Target and scope:** support inherited `cursor:auto|default|pointer|text` through CSS parsing and cascade, shared layout fragments and hit testing, interaction state, and the macOS cursor adapter. Link UA styling supplies `pointer` while author and inline declarations can override it. `auto` resolves to text over selectable text and default over boxes and images. Updated `acro-foundation`, `acro-style`, `acro-layout`, `acro-paint`, `acro-scene`, `acro-interaction`, the macOS adapter and demos, fixtures, and architecture/testing/performance/roadmap docs.

**Before/after:** cursor was not represented in computed style or scene hit results, and the native demo inferred only link-pointer versus default. Hit testing now determines the topmost link and cursor together in one reverse-order pass, including blockers and inline text gaps; pointer motion updates native cursor state without rebuilding layout.

**Invariants:** existing link activation, text/image selection and keyboard focus arbitration remain intact; cursor refresh follows scroll, scene replacement, pointer leave and deactivation; no unsafe engine code or per-pointer heap work was introduced.

**Commit and review:** `b524eb9807bcbdd6026d33e4a94a24d7394d5139` was reviewed against `a1922443206de31a109dea439f464901406616f0` by a fresh GPT-6 Luna High subagent, which reported no actionable findings before any subsequent commit.

**Verification performed at `b524eb9`:** `cargo fmt --all`; `CARGO_NET_OFFLINE=true cargo test --locked -p acro-scene -p acro-interaction` (11 scene and 29 interaction tests passed); `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` (workspace tests, strict Clippy, format and local policy gates passed); `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` (trace matched); `git diff --check`; and `CARGO_NET_OFFLINE=true cargo bench --locked -p acro-interaction --bench input_workload` (two runs). On macOS 14.7.1, M1 Pro arm64, Rust 1.95.0, pointer-miss p50 was 198.459/193.334 µs versus 225.083/226.625 µs at link-only baseline `fba7f75`; after-scroll miss was 84.042/80.458 µs versus 95.834/96.333 µs. Synthetic benchmark only; no native input latency or broad page-speed claim.

**Native evidence limit:** the interactive demo built and ran, but the UI bridge could not attach or uniquely bind its window. Native cursor delivery and physical input remain unobserved, not passed or failed.

## Completed bounded work — single-line Flexbox rows

**Target and scope:** add a limited one-line row formatting context for `display:flex` with direct fixed-main-size block and replaced-image items, `justify-content: flex-start|center|flex-end|space-between`, and `align-items: flex-start|center|flex-end|stretch`. Negative free space overflows from the start. Unsupported direct children, positioned/margined items, auto-width blocks and indefinite-height containers fall back to block flow. Percentage width, min-width and max-width resolve against the flex container's full content width. Painted fragments and hit regions share the resulting geometry. No full Flexbox conformance is claimed.

**Before/after:** rows previously used block-flow placement. They now position the supported items in document order and retain item-list capacity in the selected layout-scratch metric. `ComputedStyle` measures 144 bytes on the macOS arm64/Rust 1.95.0 target. The synthetic 8/32/128-item flex cases measured 1.758/4.500/13.708 microseconds per layout versus 1.377/3.119/9.416 for matching block cases; these measurements show overhead for this workload, not a speedup claim. The native 800×600 fixture changed 9,129 of 1,920,000 pixels (0.4755%), with the intended link row and following content shifted down 36 CSS pixels.

**Invariants:** document order and shared paint/hit geometry are preserved; item collection is bounded by parsed children; no unsafe Rust or pointer-motion allocation was added. The percentage-width correction ensures later items and their min/max constraints use the full row content width.

**Commits and review:** `f82bd85` was reviewed by a fresh GPT-6 Luna High subagent, which found two P2 issues: later percentage sizing used the remaining row width, and two memory-accounting inventories omitted flex-item capacity. `74c4958` corrected percentage sizing and the evidence test counts; its fresh reviewer reported no actionable findings. `8b97441` extended the regression to cover percentage `min-width`; its fresh reviewer reported no actionable findings. Each review completed before the next commit.

**Verification performed:** at `8b97441`, `cargo fmt --all`, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` (workspace tests, strict Clippy, format and local policy checks), and `git diff --check` passed; the full suite included 87 layout tests. At `74c4958`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed. The flex benchmark and pixel comparison are recorded in [Flexbox layout evidence](../evidence/flex-layout.md). Physical native input remains unobserved, and Windows/Linux runtime verification was not performed.

**Known risks and stop reason:** the supported Flexbox surface remains narrow; auto-height rows add a small measured overhead over definite-height rows in the synthetic workload, both flex cases are slower than block flow in that fixture, and the native UI bridge did not permit live interaction observation. The definite-height and bounded auto-height row slices are complete with local gates; continue with the fixed-gap extension below. The overall CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Completed bounded work — auto-height single-line flex rows

**Target and scope:** allow a flex row with automatic height only when every direct in-flow item has a known used cross size before child layout. Blocks need an explicit used height after the existing box-sizing/min/max rules; images need intrinsic or explicit height information. The parent derives content height from the tallest item's outer cross size and applies its min/max constraints. Updated layout, scene interaction evidence and architecture/testing/performance/roadmap/evidence documentation.

**Before/after:** auto-height rows previously fell back to block flow. Supported rows now derive height and align items while explicit-height rows preserve their existing behavior. Items with indefinite auto heights still use the tested block-flow fallback.

**Invariants:** preserve document order, box edges and constraints; paint, hit and selection geometry consume the same fragments; item storage remains bounded by parsed children; no unsafe engine code or pointer-event allocation was added.

**Commit and review:** `9b23b63f4ada868e9c837acf61f02a1a9250e25b` was reviewed by a fresh GPT-6 Luna High subagent, which reported no actionable findings before any subsequent commit.

**Verification performed at `9b23b63`:** `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy gates; the layout suite had 90 passing tests and the style suite had 43. `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style -p acro-layout` passed (43 style, 90 layout). `CARGO_NET_OFFLINE=true cargo test --locked -p acro-scene auto_height_flex_links_remain_clickable_in_their_painted_locations` passed. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` (all nine tracked native frames), `cargo fmt --all -- --check` and `git diff --check` passed.

**Before/after cost observation:** on macOS 14.7.1, Apple M1 Pro arm64, Rust 1.95.0, optimized seven-sample medians after two warmups were 1.356/1.781/1.847 µs per layout for block/definite-flex/auto-flex at 8 items; 3.088/4.453/4.848 µs at 32; and 9.396/14.125/15.187 µs at 128. Flex item capacity was 32 bytes per item. Auto-height was 3.7–8.9% slower than matching definite-height rows in this synthetic fixture. This is a cost observation, not a general performance claim; see [Flexbox layout evidence](../evidence/flex-layout.md).

**Known limitations:** only blocks with explicit used heights and images with known used heights qualify; content-measured auto-height blocks remain unsupported. The Flexbox subset remains narrow. Physical native input is unobserved, and Windows/Linux runtime verification was not performed.

## Completed bounded work — fixed gaps in single-line row Flexbox

**Target and scope:** support `gap`, `row-gap` and `column-gap` in the existing one-line row subset. `normal` and unitless zero compute to a zero used gap; nonnegative pixel values are supported. The shorthand accepts row-gap and optional column-gap in that order. Percentages are valid CSS but unsupported here and are ignored; negative values are invalid. Only column-gap affects placement until wrapping is implemented. Updated style parsing/cascade, layout, scene hit evidence, the render trace, benchmark and architecture/testing/performance/evidence/roadmap docs.

**Before/after:** computed styles had no gap values and row items were adjacent unless `justify-content` distributed free space. They now retain two f32 gap values (target `ComputedStyle` size rose from 144 to 152 bytes on macOS arm64/Rust 1.95), place a fixed column gap between visible adjacent items, and distribute only remaining positive free space. There is no trailing gap; negative free space preserves start placement and overflows without shrinking. `row_gap` is represented but unused for one-line rows.

**Invariants:** default-zero gaps preserve geometry; hidden children do not create phantom gaps; document order, auto/explicit row sizing, shared paint/hit geometry, bounded item storage and block-flow fallback remain intact. No unsafe engine code or pointer-event work was added.

**Commit and review:** `82ae83e2c8f3a5646e4a0e010f27c4194cde211e` was reviewed against `ada2cfa03ea4d0c8a950080e70cb6e87113e76e` by a fresh GPT-6 Luna High subagent. It found no actionable issues in shorthand/longhand cascade, supported values, fixed-gap placement, trace drift or the bounded benchmark claims. The reviewer did not run tests or benchmarks.

**Verification at `82ae83e`:** `cargo fmt --all -- --check`, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` (nine visual baselines), `./scripts/assert-no-ci.sh` and `git diff --check` passed. The final local gate includes the hidden-child regression. Native pixel smoke preceded that final test-only insertion; production code was unchanged afterward. Targeted style/layout/scene tests also passed. Two optimized flex benchmark runs are recorded in [Flexbox layout evidence](../evidence/flex-layout.md): gap rows measured 1.758/1.772 µs at 8 items, 4.489/4.526 µs at 32 and 14.041/14.062 µs at 128. These synthetic results showed no consistent penalty relative to definite-height rows; they do not establish general page performance. The one new pair of f32 fields costs eight bytes per computed style on the measured target.

**Known limitations and stop reason:** only fixed pixel gaps and one-line rows are supported; row-gap has no visible placement effect while wrapping is absent. Physical native input remains unobserved, and Windows/Linux were not verified. The bounded gap target is complete and locally green. The overall CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Completed bounded work — opt-in native pointer diagnostics

**Target and scope:** expose the native pointer sample, content viewport, topmost scene classification, controller outcome, redraw state and scene rebuild count in the interactive demo's existing `--verify-interactions` mode. Preserve the Winit adapter's cached logical point for pointer-down/up, whose native button event carries no position. Make a topmost scene hit query available for diagnostics and deterministic tests.

**Before/after:** the earlier verification trace already reported logical pointer positions, event counts, route, redraw and clipboard summaries, hover/focus and selection state, overlay revision, scene generation, and page rebuild count. It did not correlate a native physical cursor sample and conversion scale with pointer events, report the content viewport or topmost scene target, or summarize controller outcomes. Those fields are now included in verification mode. Raw physical position and conversion scale are retained only when verification is enabled; pointer events stream to stderr without a retained history. Existing scalar page-rebuild summaries continue in normal mode. `Scene::hit_test_topmost` uses the scene's ordered hit records and includes merged linked-text bounds, so clickable inline whitespace gaps classify consistently with link targeting while text-selection queries still require the text fragment bounds.

**Commits and review:** `4555be0` added the trace and topmost query. Its fresh GPT-6 Luna High reviewer found that linked inline whitespace gaps could activate a link while the trace showed no topmost hit. `c7f0452` extended only the topmost classification to the associated merged link rectangle; `hit_test_text_region` and `hit_test_image_region` keep their original bounds. A fresh GPT-6 Luna High reviewer found no actionable regression in `c7f0452`.

**Verification at `c7f0452`:** the linked-text-gap regression failed before the fix and passed afterward. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy gates; `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace; `cargo fmt --all -- --check` and `git diff --check` passed. The local suite included six macOS adapter tests, 19 interactive-demo tests and 12 scene tests. The original diagnostics commit's check-local, scene/macOS all-target tests, formatting, diff check and render smoke also passed.

**Invariants:** logical pointer event coordinates and click/drag behavior remain unchanged; raw physical samples are unavailable before the first cursor move and are not collected when verification is disabled; click events use the last cached cursor sample; reverse paint order and text-selection hit behavior remain intact; no per-event history or engine unsafe code was added.

**Not verified:** no real native click, touchpad tap, drag selection, scroll or clipboard action was observed. The existing `.app` resolution was ambiguous and CUA could not attach to the running demo in the prior application-run attempt. Do not treat this as proof the input path succeeds or fails. `native-render-smoke.sh` was not needed for this non-rendering change and was not rerun. Windows/Linux remain unverified.

## Completed bounded work — keyboard page scrolling

**Target and scope:** map macOS PageUp/PageDown keys into a one-logical-viewport scroll in the fixture and render demos. Reuse bounded scroll clamping, hover refresh and selection-overlay updates; do not rebuild the document pipeline.

**Before/after:** wheel scrolling existed, but the native adapter discarded PageUp/PageDown. Those keys now reach both demos and scroll by the logical viewport height while preserving existing text caret, focus and pointer gesture behavior.

**Verification:** `cargo fmt --all -- --check`, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --all-targets` and `git diff --check` passed on the implementation. The workspace gate passed strict Clippy and all workspace tests. Targeted tests passed six macOS adapter tests, 20 interactive-demo tests and one native-render example test. Native pixel smoke was not rerun because painting and fixtures did not change.

**Invariants:** scroll stays within the current document extent, leaves the layout/scene generation unchanged, refreshes scroll-dependent hover and selection overlays, and does not change pointer or caret semantics. At that work checkpoint, native key delivery remained unverified; the current handover records later native Tab/Enter observations.

**Not verified at this checkpoint:** the app inventory reported two Acrolium applications with the same bundle ID. The path-qualified CUA lookup for `AcroliumInteractiveDemo.app` timed out after 30 seconds, and display-name lookup was rejected; no native keyboard or pointer event had yet been observed. The current handover records later native Tab/Enter observations, while pointer, selection, clipboard and scrolling input remain unverified. Do not infer input success or failure from bridge errors. Windows/Linux remain unverified.

## Deferred Stage 0 acceptance — observe native input when a usable UI path is available

The source trace now exposes the relevant native-to-scene/controller state. An earlier UI-bridge attempt observed no pointer or selection input; later packaged-preview CUA evidence in the current handover records synthetic native-window link clicks, scrolling, text drag selection, image selection and control interaction. The original report remains unresolved for physical touchpad/keyboard behavior, clipboard delivery and native text commits. Keep Stage 0 open; do not describe the diagnostic commits or synthetic CUA observations as physical-device acceptance.

**Deferred acceptance action:** the current packaged-preview CUA run already observed link/Back clicks, scrolling, text drag selection, image selection, control activation and text-input focus. When a native input path can deliver the remaining events, exercise physical touchpad/keyboard behavior, clipboard delivery, blur/refocus, display-scale change and committed text/IME input. Compare the raw/logical point, topmost hit, controller outcome, overlay revision and rebuild counters with deterministic replay. If a reproducible mismatch appears, change only its owning adapter/controller contract and add a CPU regression before retesting that gesture. If the available input surface still cannot deliver the event, record that exact gap and continue with the bounded target in the current handover; do not infer physical-device behavior from synthetic CUA or CPU replay.

**Invariants:** keep the latest pointer sample semantics, scene generations, paint/hit/selection geometry and bounded allocations; never infer success or failure from app launch, pixel smoke, CPU replay or a CUA timeout. Preserve the user's branch and commit-review workflow; no PR, hosted CI, publication or merge is authorized.

**Stop condition for this deferred native acceptance target:** record exact app build/commit, macOS/hardware, gestures actually observed, trace output and local checks. Native input remains unverified for every gesture that could not be exercised. The overall CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Invariants and handoff rules

- Keep HTML/style/layout/paint platform-neutral and keep unsafe code out of engine crates.
- Preserve deterministic render traces, shared paint/hit/selection geometry, bounded work and resource ownership.
- Review each commit with a fresh GPT-6 Luna High subagent before making the next commit.
- Do not add `.github/workflows/`, create a PR, publish, or merge without explicit human authorization.
- Do not treat a CUA timeout or CPU replay as proof that native input works or fails.

---

## Historical handover — PR #17 review and preview plan (2026-10-21)

## Authoritative repository and PR state

- Repository: `acolium/acolium-dev`. **PR #17:** https://github.com/acolium/acolium-dev/pull/17 — `macos: clear stale modifiers after focus loss`. Branch: `codex/preview-shell-2026-10-21`. Base: merged PR #16 on `main` at `dc5cdff73358f8281a0dc27b26b8ae257b0c3007`.
- Review-start head: `0f0a46ffb52d6c336c9382ec8b397aad0e95c4a8`. Author's executable changes: `2cfff99` applies canonical Rust 1.95 formatting to merged navigation-owner counter; `08e4e80` clears pressed Shift/Command-Control on window focus loss with a deterministic adapter test. Remaining author changes are documentation/evidence.
- Reviewer commits: `131f836c197063712ac1348a298a78d1d7bf1283` extends the focus-loss regression to prove ordinary `C` is not misread as Copy after refocus and a fresh modifier update restores Copy; `60b09efb3f961d3114e7e3077449d2b621b3f116` corrects README/architecture/roadmap/platform/testing/evidence drift. This final handover is another commit on the same PR.
- The **human** performs final PR verification and merge. Do not merge, force-push, create a new PR or add hosted CI without explicit authorization. Keep `.github/workflows/` absent. Never expand this narrow review into an unapproved security-sensitive network/scripting deployment.
- Treat all **feasible work phases as one continuous autonomous task** without routine reviewer approval or back-and-forth. Decide normal APIs, tests and small architecture tradeoffs from project invariants; ask only for genuinely missing credentials, security/product policy authority, destructive changes, PR/merge authorization, or a blocker stopping all remaining safe work.

## PR #17 code review: correctness, robustness, performance and memory

The native `PressedModifiers` struct contains only two booleans, replacing separate modifier flags on the Winit application. `WindowEvent::ModifiersChanged` updates them. `WindowEvent::Focused(false)` clears the state **before** notifying the higher-level controller; `Focused(true)` does not restore stale flags. Key and pointer-down mapping consume the same flags. This fixes the narrow case where modifier key release was delivered to another focused application, and a later event in Acrolium inherited Shift or Command/Control.

The author's deterministic macOS adapter regression resets the struct across blur/refocus. The reviewer adds a downstream key-mapping check that a stale Command+C cannot be dispatched as Copy and that a newly observed Command state can be dispatched again. The test is tiny and allocates no unbounded objects. Native per-event cost stays fixed; `PressedModifiers` remains stack/struct-owned and uses no heap or cache.

Source audit found no further established blocker in the narrow focus reset/formatting diff. This **does not** prove the native event loop actually receives touchpad taps/clicks, pointer-up, drag selection, scroll, copy, accessibility focus or browser navigation events reliably. The user's report of touchpad click and text-selection failure is **still unresolved**. Do not claim PR #17 repaired either behavior or turn a successful app-bundle open into a passing live-input test.

The broader browser baseline remains a fixture-only two-route macOS demo plus `acro-browser::NavigationController` with bounded per-tab history, owner-scoped navigation tokens and Back/Forward/Reload/Stop state (no Stop UI). CSS support is limited to embedded, inline and caller-supplied linked text with partial selectors, cascade and layout. `acro-browser` discovers bounded direct-head linked stylesheet candidates and resolves them under its HTTPS/base policy; `acro-style`/`acro-engine` apply caller-supplied linked source text at its DOM tree position and evaluate a bounded screen-environment media subset (`all`/`screen`, `not`/`only`, width/height pixel boundaries and orientation); positive `print` queries do not match. Embedded `<style media>` is part of the current bounded slice; its validation and verification are recorded below. There is no fetch or response decoder; MIME is checked only for already-completed response records, and alternate sheet selection is not represented. A trusted-fixture, synchronous, primitive-only `acro-script` runtime now exists, and one host-mapped fixture action executes on its page worker; parser-discovered/external page scripts, general DOM scripting, complete CSS layout and broad website compatibility remain unsupported. No Test262 report or public page-job pump exists. The history bound is an entry-count cap, not a cap on `Location` byte length. `acro-profile` ledger estimates category capacities but does not own tabs or reclaim memory.

## Verification provenance and required final-head checks

The **author** recorded on macOS arm64/Rust 1.95 at executable head `08e4e80`:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy gate.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib`: **5 passed** (including the focus-loss state test).
- Separate native renderer smoke run with normal macOS GUI privileges at unchanged merged base `dc5cdff`: all **nine RGB baselines passed**, checked-in files unchanged. Sandboxed command execution could still trigger LaunchServices `-10822`. This is renderer/base evidence, not post-review native pixel evidence or UI input acceptance.
- Interactive demo compiled and launched through a temporary `.app`, but the CUA automation bridge timed out attaching to both known app-bundle paths and listing running apps. **No actual touchpad click, text selection, clipboard or keyboard input was observed.**

The reviewer has **no Cargo/rustc or functioning macOS session**. Reviewer test/doc changes have **not been executed on their final head**. Run the exact final PR head before human merge:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
CARGO_NET_OFFLINE=true cargo test -p acro-browser
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

In a real macOS GUI session additionally run `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` with appropriate host GUI access and launch `interactive_demo -- --verify-interactions`. Personally exercise mouse/touchpad click, drag selection, linked images, Command+C, Tab/Shift+Tab, Back/Forward/Reload, window blur/refocus and scale/scroll. Record input event counts, hit result, logical/physical positions, overlay revision, clipboard intent and scene redraw/rebuild. A CUA timeout must be reported as an unavailable observation, **not** proof of an engine failure or success. Do not regenerate canonical pixel baselines to hide unexplained drift. Windows/Linux runtime remains unverified.

## Product objective: users can experience real CSS and JavaScript pages

**Near-term deliverable:** a reproducibly installable, Finder-launchable macOS `Acrolium Preview.app` that renders a small documented set of actual/static HTTPS sites with externally loaded CSS and PNG/JPEG, provides a visible address bar plus Back/Forward/Reload/Stop, allows native link click/scroll/text and image selection, and demonstrates a narrow, controlled JavaScript/DOM click-update scenario on **explicitly trusted test pages**. Expose loading/errors/unsupported features instead of silent blank results.

The preview must have a **written, defensible compatibility and security boundary**. Do not interpret "CSS and JavaScript support" as permission to run arbitrary untrusted third-party code inside the native UI/renderer process. Arbitrary site JavaScript requires actual isolation/sandboxing, origin/network/permissions policy, enforceable time/heap limits and adversarial testing. No user credential/cookie reuse, scripts opening OS processes, unrestricted filesystem access or privileged network requests.

Acceptance matrix (each item needs deterministic CPU evidence and native macOS evidence where possible):

1. **Fixture and native input:** cold start, reliable touchpad primary click versus drag, selection highlight/copy, link/image click precedence, Back/Forward/Reload, scroll, keyboard focus and text caret after blur/refocus; no layout rebuild on unchanged pointer motion.
2. **Static HTTPS page:** user enters a supported URL; HTML loads over validated TLS; relative links, a separate author CSS file and PNG/JPEG load within explicit time/body/decoded budgets; fonts/colors/background/borders/wrapping are visible and deterministic. Handle wrong MIME, offline, TLS error, timeout, redirect loop and oversized/decompression-bomb responses with a useful error UI.
3. **CSS layout and interaction:** exercise selective cascade, `display:none`, box sizing, percentage dimensions, an extensible minimal flex foundation, clipping/overflow, viewport resizing, and consistent painted/hit/selection geometry. Declare unsupported CSS instead of making falsely confident full-standards claims.
4. **Controlled JavaScript demo:** a trusted JS script registers a click event, updates text/content or a CSS class/attribute, schedules a bounded timer, and causes DOM → computed style → layout/paint → retained scene changes. Verify text selection and links still target the updated node/scene generation. Capture before/after output and resource costs.
5. **Stress and safety:** malicious/oversized HTML/CSS/script, navigation cancellation and late callbacks, script infinite loop/heap abuse, rapid Back/Reload, 10k/100k hit regions, long mixed-bidi lines, repeated page switches and memory pressure. Fail within explicit caps, not UI hangs/unbounded growth.

## Continuous work program — prioritize visible user experience

### Stage 0 — native gesture correctness with no speculative shortcuts

- Complete final-head PR #17 local gate. On the next authorized merged-main task, use a native macOS session to instrument the whole path: Winit events → button/modifier state → content inset/scale/scroll coordinates → retained scene hit order → link or text/image controller → selection overlay → requested redraw/Metal. Reproduce the user-reported click/selection failure; do not infer its cause from the CUA bridge timeout.
- Test physical press vs tap-to-click, moving during click, drag threshold, lost focus or missed release, scroll while dragging, resize/2× scale, link over image and pointer on clipped content. Cross-check native event logs against deterministic synthetic replay. Fix reproducible bugs with small regressions.
- A failed native automation tool blocks only live native acceptance; continue safe platform-neutral contracts. Never start a broad CSS/JavaScript implementation by dismissing broken basic pointer input.

### Stage 1 — installable one-tab shell and typed navigation

- Extract a reusable `PageViewController` from `interactive_demo`, keeping page DOM/style/layout/scene and browser chrome separate. Add a real native app target with an address/location input, page title, Back/Forward/Reload/Stop, loading state, start page, error/status view and keyboard shortcuts; keep the existing two fixture routes for offline tests.
- Reuse `acro-browser::NavigationController` with owner-scoped load generations and actual asynchronous work cancellation. A navigation-state `stop()` alone does not cancel a loader/decode/script worker. Preserve explicit URL length/history entry limits, correct fragment and redirect behavior, and avoid automatic shell/file URL delegation.
- Provide a reproducible local unsigned `.app` build/launch script and real manual smoke checklist. Signing, entitlements and notarization need owner credentials and must not be falsely claimed or bypassed.

### Stage 2 — bounded HTTPS and external CSS

Current progress: bounded direct-head stylesheet candidate discovery is implemented in `acro-browser::discover_stylesheet_references`. It preserves tree order and source node identity, resolves through the current page/base HTTPS policy, and applies caps to document/head lookup, head-child scan, link count and canonical URL bytes. `StylesheetResponseSet` validates already-completed successful `text/css` UTF-8 responses against their navigation generation, retains at most 1 MiB across 32 sources, and exposes them in discovery order. `acro-style` and `acro-engine` apply bounded supplied text at the source node's DOM position and evaluate a bounded linked `media` subset against the render viewport. No transport, streaming/decompression limit, redirect policy, alternate set selection or native document invalidation is implemented. See [external stylesheet reference evidence](../evidence/external-stylesheet-references.md), [stylesheet response evidence](../evidence/stylesheet-response-set.md) and [linked stylesheet cascade evidence](../evidence/linked-stylesheet-cascade.md).

- Establish one typed URL resolver/security policy above `acro-browser` and the engine. Reject unexpected schemes (`javascript:`, `file:`, `data:`, etc.), credentials, dangerous redirects, loopback/private-network targets on Internet navigation (or require explicit host allowlisting), non-TLS/mixed-content resources and excessively long inputs. Use an audited maintained TLS/HTTP library with certificate validation; never improvise TLS.
- Fetch HTML, CSS and image bytes asynchronously with fixed concurrency, timeouts, redirect count and body/decompressed-size limits; enforce memory backpressure and generation checks at enqueue, completion and publication. Reuse `PageResourceOwner` for already-obtained bounded image bytes rather than teaching decoders networking.
- Parse `<link rel="stylesheet" href="...">` into document-owned ordered stylesheet requests. Resolve resource URLs against page URL/base and follow CSS `@import` only if bounded and necessary. Preserve cascade/source order/specificity for embedded, linked and inline styles. Recompute affected style/layout/scene on stylesheet arrival and discard late responses on navigation. Test deterministic fixture HTTP responses, failure states and one curated external CSS page end to end.

### Stage 3 — CSS capability to recognize and use web pages

- Prioritize normal flow, box model, CSS Text wrapping, a measured limited `display:flex`, layout percentage/auto sizing, overflow hidden clipping, viewport/media rules and basic positioning. Preserve a composable standards-inspired model; don't hardcode a screenshot's dimensions or load full flex/grid implementations prematurely.
- Ensure clipping/painting/selection/hit-testing share the same visible bounds, including nested scroll and overlays. A clipped link cannot stay clickable. Add deterministic CPU paint/hit tests and decoded-RGB native fixture evidence.
- Build a small, frozen HTML/CSS page corpus for headings/links, images, CJK/RTL, tables/forms subset, narrow/mobile width and responsive stylesheet. Track fidelity and page memory/cold load before and after each change. Display an unsupported-content hint when essential behavior is missing.

### Stage 4 — staged, explicitly bounded JavaScript/DOM runtime

- Evaluate a maintained embeddable JS engine versus an in-repo VM with **licensing, platform footprint, heap/stack/instruction interruption, FFI attack surface and maintenance** evidence. Choose an engine only after ensuring scripts cannot monopolize the macOS event thread and memory use has enforceable caps; if not safely isolatable, restrict JS to non-networked trusted test pages and keep untrusted script execution disabled.
- Add independent `acro-script`/DOM binding + browser scheduler layers, with page/realm/generation ownership. Implement a deliberately small but real subset: ordered inline/external scripts, `DOMContentLoaded`, `document.getElementById`, `textContent`, `classList`, bounded attribute/style mutation, `addEventListener('click', …)`, timer task and microtask ordering. Do not expose OS, file, unrestricted network, secret storage or arbitrary native handles.
- Make DOM mutation/version counters trigger bounded style/layout/paint invalidation and retained scene replacement while preserving the event and selection identity rules. Measure mutation and rerender CPU/bytes; avoid unconditional DOM reparse on each click/keypress.
- Test click → JS handler → DOM update → CSS restyle → visible pixels; cancellation on Back/Stop/tab discard; script exception and infinite-loop/GC/heap-pressure behavior; timer cancellation; stale callback rejection and no cross-document handle aliasing. Track language/WebIDL/Web API gaps explicitly, rather than claiming full JavaScript interoperability.
- Before broadening beyond explicitly allowlisted fixtures, require reviewed origin/isolation, script heap/time/stack containment, hostile-page parser/property/fuzz tests, CSP/CORS/mixed content/network permission decisions and a security threat model.

### Stage 5 — user preview release, performance and memory budgets

- Test a controlled handful of real static sites plus at least one trusted dynamic JS page through the **actual** native app; verify URL input, Back/Forward/Reload/Stop, loading/errors, touchpad/click, scroll, text/image selection/copy and loss/recovery of focus. Record macOS version, hardware, exact commit, reproducible fixtures, screenshots/pixel diffs and known unsupported features.
- Profile real pages and repeated navigation, 1/10/50 tabs *when implemented*, native p50/p95/p99 input delay, cold load, idle redraw, CSS parse/style/reflow, script heap/GC and decoded image/renderer CPU/GPU capacities. Distinguish unique `Arc` payloads, allocator overhead, GPU driver reservation and process RSS. Measure `PageResourceOwner` drops and real renderer trim—`acro-profile` ledger categories alone do not free memory.
- Supply a small About/limitations page, visible failure UI, crash-log location with privacy-safe defaults, and documented minimum macOS/arm64 requirements. Do not advertise authenticated web browsing, general JavaScript/CSS compatibility, Windows/Linux or signed/notarized distribution without their real gates. Limit external script execution to trusted fixtures until credible isolation.

### Stage 6 — expand real-page coverage and standards based on evidence

- Progressively add DOM/HTML5 insertion-mode conformance, CSS positioning/flex/table/overflow, JS event delegation, microtasks, forms and IME, accessibility semantics/VoiceOver, safe history/storage and incremental style/layout invalidation. Prioritize ordinary page failures and measured Pareto improvements over new synthetic-only metrics. Keep modular source/fixtures/docs evidence synchronized and avoid GPUI/egui code or runtime dependencies.

## Completed bounded work — viewport-aware stylesheet media queries

**Target and scope:** match linked `<link media>`, embedded `<style media>` and CSS `@media` groups in embedded and linked stylesheets against the render viewport in a screen environment (`all` and `screen` match; positive `print` queries do not). Supported syntax also includes comma-separated query lists, `not`/`only`, exact/minimum/maximum width and height in CSS pixels or unitless zero, and `orientation: portrait|landscape`. A group contributes rules when at least one query matches and every containing group matches; flattened rules preserve source order. Type-only queries can match without a viewport, while viewport features require the viewport-aware entry point. A missing link or style media attribute applies unconditionally; empty link media retains its established match-all behavior, while an explicitly empty style media value does not match. Query lists are bounded to 4,096 bytes, 32 queries and 16 features per value. Each stylesheet source is limited to 1 MiB, nested groups to eight levels, and emitted author rules to 4,096 per style pass. `acro-engine` passes the render viewport. Updated parser, cascade and engine tests plus architecture, evidence, performance and testing documentation.

**Before/after:** linked stylesheet rules previously ignored their `media` values, CSS `@media` bodies were not applied, and every embedded `<style>` sheet applied regardless of its `media` attribute. Linked and embedded conditions now filter supplied sources; matching group rules flatten at their original stylesheet position while preserving DOM and source order.

**Commits and review:** `9b5d8e8` added the evaluator and viewport integration. Its fresh GPT-6 Luna High reviewer found a P2 parser recovery issue: an unmatched parenthesis in a later list entry erased an earlier match. `fd78817` fixed per-entry recovery and received a fresh GPT-6 Luna High review with no actionable findings. `5368bf7` added orientation and received a fresh GPT-6 Luna High review with no actionable findings. `cf19ab8` clarified that native-input acceptance is deferred behind the current CSS target; its fresh GPT-6 Luna High reviewer found no actionable findings. `61d3594` added bounded CSS `@media` groups. Its fresh GPT-6 Luna High review found one bug: an empty group condition matched everything because empty `<link media>` values intentionally match all. `8bad520` rejects empty CSS group conditions and received a fresh GPT-6 Luna High review with no actionable findings. `9b13367` adds viewport-aware `<style media>` evaluation; its fresh GPT-6 Luna High reviewer found no behavior defects and identified the stale API-doc sentence corrected in this commit. The CSS slice verification is listed below.

**Verification at `5368bf7`:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style orientation_matches_viewport_axes_and_includes_square_as_portrait` passed. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests and strict Clippy, including all 69 style tests and the linked viewport engine integration test. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh`, `git diff --check`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed; all nine native RGB baselines matched and tracked evidence remained unchanged. The render checks establish unchanged existing fixtures, not live input or a visual orientation-specific fixture.

**Verification of the current CSS `@media` change:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style` passed all 75 tests. `CARGO_NET_OFFLINE=true cargo test --locked -p acro-engine stylesheet_media_groups_track_the_render_viewport` passed its viewport/render integration test. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests and strict Clippy. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace fixture. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed with all nine RGB baselines matched and tracked evidence unchanged. The render smokes verify unchanged existing fixtures, not media-specific pixels or live input.

**Verification of the empty-condition correction:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style malformed_media_groups_recover_at_the_following_rule_and_nesting_is_bounded` passed with the new empty-condition regression. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests and strict Clippy. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace fixture, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed with all nine RGB baselines matched and tracked evidence unchanged. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. Its fresh GPT-6 Luna High review found no actionable findings.

**Verification of embedded `<style media>`:** `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style` passed all 77 tests. `CARGO_NET_OFFLINE=true cargo test --locked -p acro-engine stylesheet_media_groups_track_the_render_viewport` passed the render-viewport integration test for link media, CSS groups and the style media attribute. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests and strict Clippy. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace fixture. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed with all nine RGB baselines matched and tracked evidence unchanged. These existing fixtures do not provide a dedicated media-specific pixel capture or live-input evidence.

**Verification of API contract documentation corrections:** `1099abc` corrected the stale statement that `<style media>` was not evaluated, but review found an inaccurate claim that print media matched. `d447e96` updates the supported environment to screen and synchronizes the API, architecture, evidence and roadmap contracts. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed before commit; no tests were run for this documentation-only correction. Its fresh GPT-6 Luna High review found no actionable findings.

**Known limitations and stop reason:** relative units, range syntax and other media features remain unsupported; this is not full Media Queries conformance. Network loading and document invalidation remain absent. Native user input remains unverified: the app inventory showed two Acrolium bundles sharing `dev.acrolium.interactive-demo`; name lookup was rejected as invalid and selecting `/Users/cyfung/Documents/GitHub/acolium-dev/target/AcroliumInteractiveDemo.app` timed out. No pointer, keyboard, selection or clipboard action was observed. This does not block safe platform-neutral work. The bounded stylesheet-media slice is complete; the broader CSS, ES2026 JavaScript and user-interactivity goal remains active.

## Completed bounded work — JavaScript runtime evidence refresh

**Target and scope:** refresh the runtime candidate decision and JavaScript roadmap using current primary sources. Documentation only; no dependency, MSRV or script-execution changes.

**Before/after:** the prior decision treated published `rquickjs` 0.14.0 / QuickJS-NG 0.16.2 as the only current wrapper path. The audit confirms that package remains the latest published release, while upstream source commit `c0bef90967bd91fbe12ce882b81d280db94843d0` pins a `sys/quickjs` submodule at QuickJS-NG 0.17.0 commit `6d46d07d04041b40f4f49eaa7fdebe44c314c699`. Static inspection of the pinned engine finds source implementations for all named 2026 additions, but the wrapper README describes ES2020 and no Test262 suite was run. A disposable locked consumer compiled with Rust 1.87 and 1.95 after Cargo fetched the C submodule. Acrolium's locked workspace checks fail on both Rust 1.85 and 1.87 at unstable let-chain syntax in `acro-style`; a broad scan found sites in `acro-interaction`, `acro-layout`, `acro-html`, `acro-gpu-wgpu` and macOS examples. The candidate is not approved for external scripts or a full ES2026 claim.

**Commits and review:** plan commit `5722308` recorded this bounded target and received a fresh GPT-6 Luna High review with no actionable findings. Runtime documentation commit `f4449b8` received a fresh GPT-6 Luna High review with no actionable findings. Follow-up `375d92a` records the disposable build and Rust 1.87 workspace-check evidence. Its fresh GPT-6 Luna High review found that the compatibility target omitted let-chain sites in `acro-html` and `acro-gpu-wgpu`; `de7b4d1` expanded the plan and inventory. A fresh review of `de7b4d1` found the architecture next-slice summary still reported only Rust 1.87; `89bd6bd` synchronized the summary. Its fresh review found that the handover omitted its own verification and current head; `61c05c1` recorded the pre-update head. Its review requested the formatting, no-hosted-CI and diff results; `a39c92d` added them. Its fresh review found that the verification sentence read as future work; this correction records the checks as passed before commit.

**Verification:** `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed for documentation commits `375d92a`, `de7b4d1`, `89bd6bd`, `61c05c1` and `a39c92d`; no code tests were run for these documentation-only changes. The same three checks passed before this handover correction was committed; no tests were run for it. Source evidence was refreshed from ECMA-262 17th edition, crates.io package sources, upstream `rquickjs` and QuickJS-NG repositories, Boa 0.22.0 documentation and the official Test262 repository. Test262 revision `d53ebc8b1931d9f1541e43d59650776e4b766248` was recorded as the observed suite snapshot but was not run.

**Known limitations at the original runtime-evidence audit:** the pinned upstream Git source and submodule compiled in a disposable locked consumer on Rust 1.87 and 1.95, but clean-machine/offline reproducibility was not tested. At that audit head, Acrolium workspace checks failed on Rust 1.85 and 1.87 because of let-chain syntax; the compatibility gap is resolved in the completed work below. The source inventory is not conformance evidence, and no Test262 suite was run.

## Completed bounded work — Rust source compatibility

**Target and scope:** restore locked all-target workspace builds on Rust 1.85 and 1.87 without changing the declared minimum, dependencies or script execution. Replaced let-chain syntax with equivalent nested conditions or a guarded loop in `acro-style`, `acro-interaction`, `acro-layout`, `acro-html`, `acro-gpu-wgpu` and macOS examples. Synchronized the JavaScript-runtime decision and roadmap with the verified toolchain state.

**Before/after:** both toolchains previously stopped on unstable let-chain syntax. The locked workspace now checks on Rust 1.85 and 1.87. Existing render output is unchanged: the trace fixture matched and all nine native RGB baselines matched.

**Invariants:** preserve short-circuit order, branch behavior, controller outcomes, clip traversal and adjacent GPU draw-batch merging; retain Rust 1.85 as the workspace floor. No dependency, unsafe code, script-execution path or CI configuration changed.

**Commit and review:** `df8274f` (`compat: restore Rust 1.85 and 1.87 builds`) received a fresh GPT-6 Luna High review. It found no code defects and one P2 handover issue: the initial next target raised the workspace floor before recording the engine decision. This handover and the runtime decision now document the selected engine and compatibility tradeoff.

**Decision-doc commit and review:** `624d43a` (`docs: record JavaScript runtime decision`) passed `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` before commit; no tests were run for the documentation-only change. Its fresh GPT-6 Luna High review found one P2 handover issue: the current-head and verification record were stale. This correction records the reviewed head and checks.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.85.0 check --workspace --all-targets --locked` and the equivalent Rust 1.87 command passed. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace check, tests, strict Clippy, formatting and the no-CI guard. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine visual baselines with tracked evidence unchanged; the shell printed locale warnings but exited successfully. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The let-chain scan has one false positive where `||` occurs inside a closure. A separate locked check of the pinned runtime consumer on Rust 1.85 was rejected because both `rquickjs` and the consumer declare Rust 1.87; the same consumer compiled on Rust 1.87 and 1.95.

**Known limitations at this handover:** JavaScript is still not integrated and Test262 has not been run. The recorded runtime decision adopts the pinned candidate; the workspace-floor update is completed below. Native physical input remains unverified; the native render smoke verifies pixels and renderer invariants only.

## Operating discipline and precise next action

Use safe Rust engine APIs, compact arena identities, explicit generation/invalidation, bounded parser/network/decoder/script work and cancellation, demand-driven frames, platform-neutral layout/paint and narrow native/GPU/FFI interfaces. One coherent concern per commit; check Rust format/Clippy/unit tests/CPU trace and native pixels when actually available. Report precisely what passed at which head, don't call synthetic controller timings process RSS or native input proof. Do not add hosted CI or merge/create PRs without authorization. Sweep README/architecture/roadmap/platform/testing/performance/evidence drift whenever functionality changes.

## Completed bounded work — align the Rust floor with the selected wrapper

**Target and scope:** raise the workspace's declared minimum Rust version from 1.85 to 1.87 to honor the selected pinned `rquickjs` wrapper's declared minimum. Updated the workspace manifest, JavaScript-runtime decision, roadmap and navigation evidence. No dependency or runtime code was added.

**Before/after:** the workspace had passed locked checks on Rust 1.85 and 1.87, but the selected wrapper requires Rust 1.87. The workspace now declares 1.87, and active support statements match. Cargo rejects Rust 1.85 with the packages' declared `rust-version` requirement.

**Invariants:** honor dependency minimums; keep browser-page script execution disabled; preserve the no-hosted-CI rule. The compatibility floor changes but browser behavior does not.

**Commit and review:** `5b52cb7` (`runtime: align workspace floor with selected wrapper`) received a fresh GPT-6 Luna High review. It found no source or documentation inconsistencies in the floor change; it found one P2 handover issue because this handover still described the floor change as the next target. This correction records the completed work and the next bounded target.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets --locked` passed. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed on Rust 1.95.0, including workspace checks, tests, strict Clippy, formatting and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true cargo +1.85.0 check --workspace --all-targets --locked` was rejected as expected because workspace packages now require Rust 1.87. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. Rendering checks were not rerun for this manifest/documentation-only change.

**Known limitations:** JavaScript is still not integrated and no Test262 tests have been run. Rust 1.85 is no longer supported for the full workspace. Native physical input remains unverified; the earlier native render smoke verifies pixels and renderer invariants only.

## Previous handover — 2026-10-23 (before the resumable job pump)

The code state recorded here ends at commit `1c555a4` on branch `codex/product-readiness-css-js-2026-10-23`, based on merged `main` at `774aab3`; there is no upstream or known PR. Runtime commit `5e2066b` added the bounded trusted-fixture `acro-script` crate after handover commit `9642a83`. Its fresh GPT-6 Luna High review found P2 risk from allowing a QuickJS stack limit larger than a small native thread stack and P3 weakness in the async-disposal regression assertion. Follow-up `1c555a4` caps QuickJS stack configuration at 256 KiB, documents the caller requirement for a dedicated thread with at least 2 MiB native stack, and asserts that disposal rejection handling runs. A fresh GPT-6 Luna High review of `1c555a4` found no actionable findings. Handover commit `b219a4d` recorded the next bounded pump target; its GPT-6 Luna High review requested exact exception/batch/pending-work semantics. This correction defines those semantics; code state and verification remain at `1c555a4`.

**Before/after:** before `5e2066b`, the workspace had no JavaScript evaluator. It now has a single-thread-owned, trusted-fixture runtime that evaluates synchronous source and returns copied primitive results under source, result, allocator, stack and interrupt-callback limits. It exposes no DOM, Web APIs, page tasks, module loading or external scripts. No Test262 suite has been run, and no ECMAScript 2026 conformance claim is made. Browser CSS remains a bounded partial subset; physical native input acceptance remains unverified.

**Verification at `1c555a4`:** `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets --locked`, `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` (9 passed), and `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed before this handover update. The full local script includes workspace tests, strict Clippy, formatting and the no-hosted-CI guard. Rendering smokes, native application input and Test262 were not run for this JavaScript slice; physical native input remains unverified. Two evaluation benchmark runs on Apple M1 Pro arm64/macOS 14.7.1/Rust 1.95.0 measured 9,066 ns and 8,977 ns per 64-integer fixture evaluation; this synthetic workload supports no comparative performance claim. The wrapper revision is `c0bef90967bd91fbe12ce882b81d280db94843d0`, and its tree contains QuickJS-NG submodule gitlink `6d46d07d04041b40f4f49eaa7fdebe44c314c699` at `sys/quickjs`.

**Known risks and stop reason:** the 256 KiB engine stack limit depends on callers constructing the runtime near the top of a dedicated thread with at least a 2 MiB native stack; the crate does not provision or verify it. The engine allocator limit is not a process RSS cap, and interrupt callback counts are not wall-clock deadlines or process isolation. `ScriptRuntime::evaluate` is synchronous and must not run on the UI thread. The trusted-fixture foundation and its review fixes are complete; the product-readiness goal remains active.

Hosted CI remains prohibited. Do not create or publish a PR without explicit human instruction. Keep external-page scripts disabled. Continue recording exact local evidence and do not claim native interaction or broad CSS/ECMAScript coverage without it.

## Historical plan — resumable owner-thread JavaScript job pump

**Target:** extend `acro-script` to drive QuickJS pending jobs in bounded batches while keeping the runtime and all JavaScript handles on its owner thread.

**Decision basis:** the pinned wrapper's `Runtime::execute_pending_job` runs one queued job and returns `Result<bool, JobException>`. `Ctx::execute_pending_job` instead returns only a boolean and drains a thrown job exception, while `Promise::finish` drains until settlement with no job-count bound. The runtime must retain its `Runtime` handle to report job failures and must not use the unbounded helper for a public pump.

**Scope:** add a bounded pump API accepting a requested batch size from 1 through a hard cap of 256 jobs. Return jobs attempted, whether work remains, and a stop reason. Each pending job that is attempted counts toward the batch, including one that throws or is interrupted. Stop at the first thrown/interrupted job; report the failure and the queue's pending state after consuming that job. A later call may resume the remaining queue; a failed job is not replayed. Apply a fresh interrupt-callback budget to each attempted job. Add deterministic finite Promise/microtask ordering, exact batch limits, pending-work resumption, thrown-job continuation and infinite-job interruption tests. Update architecture, testing, roadmap and evidence docs. Keep DOM/WebIDL, browser task queues/timers, page integration, external code and Test262 execution outside this slice; Test262 feature reporting follows after bounded async behavior is observable.

**Invariants:** no `unsafe` Rust in Acrolium engine crates; no JavaScript handles escape; preserve owner-thread affinity; never auto-drain an unbounded queue; expose pending work so a future host scheduler can yield between batches; do not run synchronously on the UI thread. Preserve the existing 256 KiB QuickJS stack cap and caller-owned 2 MiB native-thread requirement. Do not enable page scripts or hosted CI.

**Acceptance:** tests prove exact job ordering; a throwing/interrupted attempt counts once and stops the batch; the result reports remaining work; a later call resumes without replaying the consumed job; and the requested batch size cannot exceed 256. The evaluation API remains usable after a finite queue drains. Workspace checks pass on Rust 1.87, and the full local suite, strict Clippy, formatting, no-CI and diff checks pass. Docs state that the pump is a runtime primitive, not a complete browser event loop or ES2026 conformance evidence.

**Stop condition:** the bounded pump has deterministic tests and an explicit resumable contract. Then update this handover with the reviewed commit, exact verification, limitations and next bounded target before continuing.

## Previous handover — 2026-10-23 (before the pinned Test262 slice)

The prior handover at `571b4a9` recorded the completed resumable `acro-script` job pump and selected a bounded Test262 report as the next target. That plan matched the branch and was completed below. The branch remains `codex/product-readiness-css-js-2026-10-23`, based on `774aab3`, with no upstream or known pull request.

## Completed bounded work — pinned Test262 feature report

**Target and scope:** add `scripts/test262_feature_report.py` and deterministic Python unit tests, then run selected 2026-feature-tagged Test262 method directories with the pinned QuickJS-NG C runner. Record results in [scoped Test262 evidence](../evidence/javascript-test262.md), update the runtime/testing/roadmap claims, and preserve the boundary between upstream-engine evidence and Acrolium integration. No engine/runtime code, dependency or hosted CI configuration changed.

**Before/after:** before this slice, no Test262 tests had been run and coverage was based on source inventory only. The reporter now verifies Test262 revision `d53ebc8b1931d9f1541e43d59650776e4b766248`, QuickJS-NG revision `6d46d07d04041b40f4f49eaa7fdebe44c314c699`, and clean relevant source trees. It selects 312 files under the nine named feature buckets, builds the runner in a temporary directory, and reports per-feature strict/non-strict execution totals. The run produced 618 passes, zero failures and zero skips.

**Commits and review:** `8ee244b72e1011272163fdf9c04a6427a7cfd451` (`script: report pinned Test262 feature slice`) adds the bounded reporter and six deterministic tests. Its fresh GPT-6 Luna High review reported no actionable findings. Documentation commit `2fb1019828d4168dc134d34908c6935ee53de3d1` (`docs: record pinned Test262 feature results`) records the report, corrects runtime and roadmap claims, and sets the next target. Its fresh GPT-6 Luna High review found one P2 handover gap: this section omitted the docs commit's full hash and per-commit verification. This correction records both; the documentation commit itself was reviewed before proceeding.

**Verification:** at `8ee244b72e1011272163fdf9c04a6427a7cfd451`, `python3 -m unittest discover -s scripts -p 'test_*.py'` passed six tests and `python3 -m py_compile scripts/test262_feature_report.py scripts/test_test262_feature_report.py` passed. A clean end-to-end run of the reporter rebuilt QuickJS-NG in a temporary directory and completed all nine buckets: 312 files, 618 passed, zero failed/skipped, on macOS 14.7.1 arm64 with Apple clang 16.0.0 and Python 3.13.2. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard. At documentation commit `2fb1019828d4168dc134d34908c6935ee53de3d1`, `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --cached --check` passed before commit; no tests were rerun for that docs-only change. The generated report is not committed as a machine-specific artifact; the evidence document records its results and reproduction command.

**Known limitations:** this exercises QuickJS-NG through its upstream C runner, not Acrolium's Rust `ScriptRuntime`. The selection covers the named method directories, not the full Test262 corpus or all language prerequisites. There was no standalone harness-only batch. No DOM/WebIDL, browser-task, native interaction, security-isolation or full-edition conformance evidence follows from this run. Native physical input remains unverified, CSS remains a partial subset, and external-page scripts remain disabled.

**Stop reason and next target:** the bounded engine-only report is reproducible and reviewed. Continue with native macOS acceptance for the existing interactive demo before designing new script/page plumbing. The product-readiness goal remains active.

## Completed bounded work — native macOS interaction acceptance attempt

**Target and scope:** launch the interactive demo with `--verify-interactions` and try to inspect and exercise its native window. The launch used checkout HEAD `2fb1019828d4168dc134d34908c6935ee53de3d1`; the demo example's last source change was `df8274f0be5fcbb495c6fee5001ca1284bfc8608`. `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions` built and launched successfully on macOS 14.7.1 / Apple M1 Pro arm64. The terminal reported the logical target map, initial `SceneGeneration(1)`, resize and focus changes. No pointer or key event was observed. Later attachment attempts were made after the docs-only handover correction commit `2c8253c0f1556186440e74c6f7a8d48d0050c0e5`; application sources were unchanged.

**Before/after and verification:** the live native path was unverified before and remains unverified. CUA listed two app bundles sharing `dev.acrolium.interactive-demo`; bundle-ID selection was ambiguous, display-name selection was invalid, and binding `/Users/cyfung/Documents/GitHub/acolium-dev/target/AcroliumInteractive.app` timed out after 30 seconds. A second prior binding attempt for `AcroliumInteractiveDemo.app` also timed out. The launched process was stopped with Ctrl-C after the bridge failed. No native click, drag, keyboard, copy, scroll or touchpad gesture was exercised, and no app test was run as part of this observation. A successful build/launch is not input acceptance.

**Stop reason and limitations:** the available UI automation bridge cannot bind either duplicate app bundle. This isolates the live observation limitation; it does not establish that Acrolium input works or fails and does not block safe platform-neutral work. Keep Stage 0 acceptance unresolved until a functioning native UI path is available.

## Completed bounded work — exercise selected ES2026 additions through the runtime API

**Target and scope:** add one deterministic `acro-script` test that calls selected additions through the pinned Rust wrapper and returns only copied primitive values. The coverage includes `Math.sumPrecise`, `Iterator.concat`, `Array.fromAsync`, `Error.isError`, `Map` and `WeakMap` defaulting retrieval, `Uint8Array` hexadecimal/Base64 conversion, the `JSON.parse` reviver source context, and `JSON.rawJSON`. `Array.fromAsync` settles through a bounded `pump_jobs` call. Runtime evidence and the architecture, testing and roadmap summaries now distinguish wrapper-path smoke coverage from the upstream C-runner report.

**Before/after:** before this slice, the named additions had passed only through the pinned QuickJS-NG C runner; `ScriptRuntime` tests covered selected engine fixes but not the 2026 APIs. The new test observes all named APIs through `ScriptRuntime` and confirms its finite `Array.fromAsync` work drains with no pending jobs.

**Invariants:** this is selected wrapper-path smoke evidence, not full ECMAScript 2026 conformance or browser-page integration. The runtime remains single-thread-owned; no DOM/Web APIs, page events or external execution were added. The scoped C-runner results remain separate.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` passed all 14 tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks, tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. No rendering or native interaction checks were needed for this runtime-test/documentation slice.

**Known limitations and stop reason:** the selected APIs have one representative wrapper smoke test, not full individual Test262 coverage. The runtime still has no DOM/page integration, and external-page scripts remain disabled. Native click/selection acceptance remains unresolved because the UI bridge cannot bind either duplicate app bundle. This bounded verification slice is complete; the broader product-readiness goal remains active.

## Completed bounded work — bounded DOM text mutation and revision

**Target and scope:** add `Document::set_text_node_data` with a 1 MiB per-call UTF-8 byte cap and a monotonic document mutation revision. Revisions advance on node creation, changed element attributes, changed text data and successful insertion. Equal attribute/text replacements are no-ops. Revision exhaustion and invalid operations fail without partial mutation. `NodeId` remains stable. Updated DOM architecture, performance, testing and roadmap documentation.

**Before/after:** the DOM had no public text replacement API or mutation revision. It now supports bounded replacement of an existing text node and reports a revision for later invalidation consumers. Parser-created text remains on its existing path, and this revision is not consumed by style/layout.

**Invariants:** no unsafe code, recursive traversal, unbounded scratch, JavaScript binding, page script execution or renderer cache was added. The 1 MiB bound applies to each call to the new replacement API; it is not a total document-text bound. Failed size/type/insert/revision checks preserve both links/payloads and the revision.

**Commit and review:** `61f8ebd1df90f8c3d7e0bd77daeaf7864a3b55a9` (`dom: add bounded text mutation revisions`) received a fresh GPT-6 Luna High review before further commits. The reviewer found no actionable findings and independently ran the targeted DOM tests, workspace all-target check and diff check.

**Handover commit and review:** `79d5e6fd3a690da12b2574c13ccb438f05708e26` (`docs: record DOM mutation contract`) updated this handover and the roadmap. Before that commit, `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed; no tests were run because it changed documentation only. Its fresh GPT-6 Luna High review found one P2 handover omission: it did not list its own commit hash and verification. This correction records them. The reviewer confirmed the roadmap status and next target matched the implementation and runtime boundaries, and its commit diff check passed.

**Handover correction and review:** `b0f7350ec94f19c008062e5c8c5b1af5c15e7e91` (`docs: complete DOM handover record`) records the prior handover commit and its checks. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed for that correction. A fresh GPT-6 Luna High review found no actionable findings and verified the hash and recorded checks; no tests were run for this docs-only change.

**Verification at the committed source state:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-dom --locked` passed all 11 tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the workspace checks/tests, strict Clippy, formatting and local policy gates. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed before commit. The reviewer also passed `CARGO_NET_OFFLINE=true cargo check --workspace --all-targets --locked`. Rendering/native-input checks were not run for this non-rendering DOM API slice.

**Known limitations:** parser-created text has no new per-call cap; total document text is not bounded by this API. Style/layout do not consume the revision and no incremental rendering claim follows. No DOM is exposed to `ScriptRuntime`; external-page scripts remain disabled. Native physical input and broad CSS/ES2026 conformance remain unverified.

**Stop reason:** this bounded DOM foundation is implemented, locally green and reviewed. Continue the active product-readiness goal with the next contract prerequisite below.

## Completed bounded work — specify document binding and browser-task contracts

**Target and scope:** inspect the actual `acro-script`, `acro-dom`, `acro-engine` and interactive-demo ownership paths. Specify page-worker ownership, stable generation-scoped handles, bounded versioned snapshots, full style/layout/paint invalidation, one-task-at-a-time FIFO scheduling, a 64-event queue, 256-job microtask slices, a 4,096-job cumulative checkpoint cap and staged trusted-fixture integration. Update runtime/system architecture, testing, roadmap and handover documentation. No runtime behavior or JavaScript binding changed.

**Before/after:** the runtime and renderer had no page integration plan. The contract now states that `ScriptRuntime` and the mutable document live on a dedicated page worker, while the UI owns native rendering and its non-thread-safe-by-contract text measurer. The UI receives bounded, revision-tagged document snapshots and performs the existing full pipeline; snapshot budgets, DOM bindings and the browser-task scheduler are not yet implemented.

**Invariants:** no JavaScript handle or borrowed DOM reference crosses threads; do not execute scripts on the UI thread; reject stale page/scene generations; do not treat the revision as incremental-render evidence; no external-page scripts, network access, origins or hosted CI are enabled.

**Handover evidence:** preceding correction commit `b0f7350ec94f19c008062e5c8c5b1af5c15e7e91` was reviewed by GPT-6 Luna High with no actionable findings. The reviewer passed format, no-CI and diff checks and verified the previous handover hash; no tests were run for that docs-only correction.

**Known limitations:** the contract is design only. `RenderOutput` is still dropped by the demo after scene construction; the owner-thread runtime does not depend on `acro-dom`; there are no event listeners, document bindings, browser task queue, document aggregate limits or mutation-triggered render rebuilds. Native input, the external-page security boundary, broader CSS and full ES2026 conformance remain open.

**Stop reason:** this design prerequisite is reviewable. Proceed with the first enforcement layer below; keep page script execution disabled until the staged contract is implemented and reviewed.

## Completed bounded work — enforce aggregate DOM budgets

**Target and scope:** cap document-owned arena growth at 65,536 nodes (including the root and detached nodes), 65,536 aggregate attributes and 8 MiB of aggregate UTF-8 tag-name/attribute/text payload. Keep the 1 MiB per-call text replacement cap. Add `DocumentLimits` plus `Document::with_limits` and `acro_html::parse_with_limits` for explicit caller budgets; map parser failures to their source byte offset. Update DOM/parser tests and architecture, performance, testing, evidence and roadmap docs.

**Before/after:** node creation, attributes and parser-created strings previously had no aggregate document cap. These mutations now check maintained document totals before commit; aggregate accounting does not scan the arena. Exact-limit tests observe 3 nodes, 1 attribute and 7 logical payload bytes from `memory_stats()`. Checked-in HTML fixture sources total 9,475 bytes, with a largest source of 1,763 bytes; stress tests use 2,048 whitespace runs, 256 fostered runs, 128 whitespace/fostered runs and 32 distinct formatting entries. These are compatibility context for the defaults, not representative-web maxima.

**Invariants:** rejected mutations preserve node IDs/links, attributes/text and mutation revision; the root requires a node budget of at least one; detached nodes remain counted; the parser and later mutation APIs share the same totals; existing parser recovery is unchanged within limits. No unsafe code, JavaScript binding, page script execution or hosted CI was added.

**Prior handover review:** predecessor `c74578ac8df30631dc1189d205677104ed088a3e` (`docs: specify page script boundary`) received a fresh GPT-6 Luna High review before this implementation. The reviewer found no actionable issues, validated the documented ownership/task boundaries against source, and passed `git diff --check`; no tests were run for that documentation-only commit.

**Verification on this implementation:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-dom -p acro-html --locked` passed 17 DOM and 53 parser tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy checks. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the trace. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine RGB baselines with tracked evidence unchanged. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. No performance benchmark or native input test was needed; parser/runtime integration is not implemented.

**Known limits and review state:** logical count/payload caps exclude parser source/token scratch, allocator metadata, vector spare capacity and RSS. Parser temporary attribute/token buffers and caller-held input are outside the document counters. The preceding budget commit `86b9abaa3ce4791924aa264b3f0c376893ad5e52` was reviewed by a fresh GPT-6 Luna High agent before this implementation began; the review found no actionable issues and independently passed the targeted DOM/HTML tests and `git diff --check`. The binding commit hash and reviewer outcome must be recorded before the next commit.

**Stop reason:** this bounded prerequisite is implemented and locally green. Continue with the next contract prerequisite below; keep external-page scripts disabled.

## Completed bounded work — generation-scoped DOM bindings for trusted fixtures

**Target and scope:** bind one existing `acro-dom::Document` to `acro-script::ScriptRuntime`. Expose tree-order `document.getElementById`, node type/name, first-child/next-sibling traversal, copied `textContent`/Text.data reads, and bounded updates to existing text nodes. Keep node creation/removal, element `textContent` replacement, events, browser task scheduling, UI snapshots and external scripts out of scope. Add runtime, DOM, testing, performance, roadmap, evidence and handover documentation.

**Before/after:** `acro-script` previously had no DOM dependency or document binding. Trusted fixtures can now read existing nodes and change existing text-node data. Rust and JS handles include runtime/document-generation identity; old JS wrappers and Rust handles fail after document replacement, and cross-runtime Rust handles are rejected. The JS runtime still returns copied primitives only. Revisions and document/per-call limits are preserved through `Document::set_text_node_data`.

**Invariants:** runtime, `Document`, QuickJS objects and JS wrappers stay owner-thread-bound. `NodeHandle` is also `!Send`; borrowed DOM access is available only during synchronous callbacks. `getElementById` uses allocation-free tree traversal; wrapper/token objects are bounded by the QuickJS allocator limit, and the weak identity cache is bounded by one document's node limit. No benchmark, page-worker wiring, event semantics, renderer invalidation, external-page scripts, unsafe Rust or hosted CI was added.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` passed 24 tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy gates. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace fixture. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` matched all nine RGB baselines with tracked evidence unchanged. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed on the final diff. No native input acceptance or CSS/rendering behavior change is claimed.

**Wrapper identity correction and review:** `b02f0e2` (`script: preserve DOM node wrapper identity`) adds a `WeakRef` cache keyed by node index and document generation. JavaScript regression assertions prove lookup/traversal identity while references are live and distinct wrappers after rebind; stale wrappers continue to fail on host access. Its fresh GPT-6 Luna High review reported no actionable findings and passed `git diff --check`. `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` passed 24 tests; `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, format and policy gates; default-toolchain `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed. The Rust 1.87 rustfmt component was unavailable, so formatting was verified with the installed default rustfmt. Rendering and native-input checks were not relevant to this runtime-only correction.

**Stop reason:** this binding prerequisite and identity correction are implemented, locally green and reviewed. Continue with the fixed-capacity browser-task queue; external-page scripts remain disabled.

## Completed bounded work — fixed-capacity browser-task queue

**Target and scope:** add a 64-slot fixed-array FIFO in `acro-browser` for generation-tagged pointer-move, click and key-down records. Coalesce adjacent pointer moves, preserve click/key order, report stale/full/invalid-position outcomes, and discard stale queued records. No worker, native event wiring or JavaScript execution is included.

**Invariants:** one queue belongs to one `NavigationGeneration`; stale dequeue retires that queue. The ring has fixed storage and never allocates while enqueueing or popping. Only the tail pointer move can be replaced, so coalescing cannot move motion across click or keyboard work.

**Commit and review:** `e62eba27b227ca83bc7dafd0fd5d4472afe42583` (`browser: add bounded generation task queue`) passed a fresh GPT-6 Luna High review against `b02f0e2`; the reviewer found no actionable findings and passed `git diff --check`. This follows the offline lockfile refresh for the direct `acro-geometry` dependency.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed 17 unit tests plus the navigation URL and stylesheet integration tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed.

**Limitations:** no page worker consumes the queue, and no browser event listeners or native input adapters are connected. No latency, byte-size, renderer or native input claim is made.

## Completed bounded work — run one browser task and its microtask checkpoint

**Target and scope:** `acro-browser::PageTaskRunner` consumes the generation-scoped task queue, invokes one caller-supplied synchronous handler, and pumps that task's pending JavaScript jobs in slices capped at 256. Later tasks cannot overtake a pending checkpoint. A checkpoint retires its runtime when QuickJS reports an actual thrown job or interruption, or when 4,096 attempted jobs leave pending work. Retiring extracts the `Document` so it stays available for static rendering. `ScriptRuntime::take_document` invalidates prior handles. The queue now has explicit retirement that clears and rejects later work. No worker, native events, page listeners, timers, parser-discovered scripts, UI snapshots or renderer invalidation are included.

**Invariants and evidence:** the queue and checkpoint bookkeeping use fixed-capacity storage; the engine retains its existing allocator/stack/interrupt limits. Stale navigation generations discard queued and in-flight work and preserve the document. Deterministic tests cover task/checkpoint order, 256-job resumption, 4,096-job retirement, interrupt retirement, document extraction, stale task rejection, and promise rejection recovery. Promise callback throws become rejections and are not surfaced as `JobException` by QuickJS's pending-job pump; the standalone `acro-script` tests cover a true thrown engine job.

**Verification:** targeted Rust 1.87 locked tests passed: 25 `acro-script` tests, 25 `acro-browser` unit tests, 10 navigation URL integration tests and 12 stylesheet integration tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed on the final diff. Commit `9fbc3a8` received a fresh GPT-6 Luna High review with no actionable findings; the reviewer confirmed checkpoint/job limits, retirement and handover claims.

**Known risks and limits:** `PageTaskRunner` is an owner-thread scheduler primitive, not an actual dedicated worker or page event system. The caller still owns thread creation, native event translation and handler semantics. No rendering, native input, latency, allocator/RSS, CSS 3.0 or broad ES2026 claim follows from this slice. Keep external-page scripts disabled.

## Completed bounded target — versioned document snapshot and render replacement

This historical target is complete. `a536dd8` added generation/revision-tagged `Document` snapshots with logical limits and latest-only publication. Its fresh GPT-6 Luna High review found that simultaneous captures could clone multiple full documents; `978d628` added a per-mailbox in-flight reservation and retry outcome. The correction review found no actionable issues and passed the exact diff check. `2709cfa` connected snapshot consumption to the render owner; later worker, wake-route and fixture integration commits connected the live demo. The worker publishes after task microtasks, and the owner applies snapshots through full style/layout/paint; no incremental-render claim is made.

At `978d628`, focused browser tests passed 32 unit tests, 10 URL tests and 12 stylesheet-reference tests. The workspace check, strict Clippy, formatting and local policy gates passed. The demo-consumer integration passed 22 example tests, the full workspace gate and `render-smoke.sh`; its fresh review found no actionable issues. Later handover sections above record worker wake and fixture integration evidence. Snapshot copies remain full-document clones: logical DOM caps do not bound allocator capacity, RSS, clone latency or consumer-held copies, and pending intermediate revisions may coalesce. External-page scripts remain disabled. Continue from the current [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Superseded checkpoint 2026-11-04 accessibility role snapshot

Archived from the active handover before the `aria-labelledby` implementation follow-up. The copied handover named `943b70160ff66bf6c3af402c34823884fc178d7e` as latest source, although the actual source head had advanced to `f8f8107f53efbbbc76ee71940ce35d947c6d6187`. The old source-head field is retained below as written to preserve provenance; this checkpoint is superseded by the current [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

### Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- The copied handover identified `943b70160ff66bf6c3af402c34823884fc178d7e` (`interaction: recognize scoped section roles`), parent `029e924b539272f00c3a3e4934c767d22602950b`, as latest. This was stale by the time the handover was archived.
- Preserve the user-owned `.gitignore` change and untracked `latest_code_20261030a.zip` and `reference/`.
- `.github/workflows/` remains absent. No push or pull request was created.

### Static-review disposition

Items 1–9 were rechecked against the source then believed current. The owner-focus module held bounded FIFO queues with mixed-producer, saturation, stale-result and deactivation coverage. Shaped-range mapping failures used original-text identity fallback with malformed, empty, mid-codepoint, out-of-range and ligature-expanded tests. The six public `TextTransform` variants were unchanged while `TextTransformComponents` composed case, width and kana. Transform budget fallback was deterministic and counted. Final_Sigma context crossed adjacent CSS-visible inline text resources with bounded work and flow-boundary resets. Collapsed-gap adjacency used numeric equality, with signed-zero and one-ULP tests. The handover archive existed, focus/input queue logic had been extracted from `interactive_demo.rs`, and live native acceptance remained unavailable.

The focus test had a prior 20-run failure at iteration 4, then passed 50/50 after the FIFO dispatch-result barrier. In the 2026-11-04 follow-up, the copied handover recorded a focused pass, a full 302-test example-suite pass, one zero-test `--exact` filter, one deactivation-filter invocation without a captured result, and a subsequent exact deactivation run passing 1/1. Those outcomes and the initial failure remain part of the record; a later pass does not erase a failure.

The copied native-acceptance note said CUA listed `Acrolium Preview` (`dev.acrolium.preview`) as stopped and then running; app and `dev.acrolium.native-render` bindings timed out. A direct launch remained alive with LaunchServices/HIServices-XPC connection errors, while CUA exposed no inspectable surface. It therefore did not establish that the application could not launch. No native pointer/keyboard, accessibility-tree, VoiceOver or clipboard acceptance was obtained; Windows/Linux runtime acceptance remained open.

### Accessibility snapshot slice

The earlier handover described commits `6ab670072fea3683c12c6e302c27388757a21fe3`, `ba0138e93cd2a54be74bfe8630c04809c6a4e058`, `411e4b34c06ca3ba487853ad334548e95f9f0ebc`, `029e924b539272f00c3a3e4934c767d22602950b` and `943b70160ff66bf6c3af402c34823884fc178d7e` as a bounded link/control snapshot with role and presentational-role review fixes. It reported exact review of `943b7016` ACCEPTED, after earlier reviews found missing `separator`, `slider`, `spinbutton`, draft `image`, `sectionfooter` and `sectionheader` roles. Its documentation pointed to [accessibility snapshot evidence](../evidence/accessibility-snapshot.md), [render pipeline](../architecture/03-render-pipeline.md) and [testing strategy](../testing/00-testing-strategy.md).

The old handover reported 5/5 focused tests, 90/90 interaction tests, and a full gate before the final role correction; that full gate had not been rerun after the correction. It marked accessible-name IDREF computation, a hierarchical tree, full ARIA mapping and native accessibility as open. The subsequent `aria-labelledby` follow-up and its current test counts are recorded in the active plan, not here.

### Stop reason and limits

The copied checkpoint stopped because native acceptance could not be obtained, kept the broad CSS 3.0 / ES2026 / user-interactivity objective active, and named bounded `aria-labelledby` computation as its next target. Its older Final_Sigma characterization had no matched baseline and supported no performance claim. Do not use this superseded target or its verification counts as current status.

## Superseded handover correction — 2026-11-04

Commit `70e83caa65f8377413fe4dd208ebb1efa0fb60c5` (`docs: record static review closure handover`) passed local link, diff and no-CI checks. Its exact-SHA GPT-6 Luna High review rejected one handover issue: the next target asked the following agent to select any missing ES2026 behavior, without naming a focused test, invariants or stop condition. The reviewer found the other claims, chronology, archive links and standards citation consistent; it ran `git diff --check` and no tests. The active plan replaces that open-ended target with a bounded `Iterator.concat` regression and explicit acceptance criteria.

## Superseded checkpoint — 2026-11-04 `Iterator.concat` handoff

The active handover at commit `32aa81e4a908685ff430300d3ac4c5eb84f2365c` named `Iterator.concat` lazy opening and early close as the next target. Its exact-SHA GPT-6 Luna High review ACCEPTED the scope, ECMA-262 behavior, named test, invariants and stop condition. That target is now complete: `ec395515f4250100bdb0ceaa167d1add4f848562` was REJECTED because its test snapshotted the call log before one post-close `next()`; `4b57b61855c3376782b58cda56f9550a299d2934` added two post-close calls and asserted an unchanged log, then was ACCEPTED. `c34f427b2b472638c8ef9846b46d01c56582afda` adds a separate `Array.fromAsync` mapper-rejection/async-iterator-close regression and was ACCEPTED. The final source tree passed the focused tests, all 260 `acro-script` tests and `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` (exit 0); the gate also passed 95 interaction, 293 layout, 302 interactive-demo, 2 native-render example tests and strict all-target Clippy. Reviewers ran diff checks but did not run tests. The current plan continues with one separate `Array.fromAsync` next-rejection behavior and retains the broader CSS 3.0, ES2026 and user-interactivity goal.

## Archived active handover snapshot — 2026-11-04 before `9717a2479ac82b1f32e68940475340533c2c5034`

This is the verbatim prior active handover with its self-reference corrected. It was stale: the repository HEAD had advanced to `5017efc8b36160d55125f8b27a69271e562f0713`, and its stated next target had already been addressed. The history below is retained for provenance; the current state and continuation are in [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

# Next Agent Plan

## Current checkpoint

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Latest source commit: `c34f427b2b472638c8ef9846b46d01c56582afda` (`test: verify async iterator close on rejection`), parent `4b57b61855c3376782b58cda56f9550a299d2934`. Exact-SHA GPT-6 Luna High review: ACCEPT; the reviewer did not run tests. The earlier `aria-labelledby` source commit `f8f8107f53efbbbc76ee71940ce35d947c6d6187` was also accepted. Local verification is recorded below.
- Preserve the user-owned `.gitignore` change and untracked `latest_code_20261030a.zip` and `reference/`. `.github/workflows/` remains absent. No push or pull request was created.
- Superseded handovers and their provenance remain in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md); the current active checkpoint is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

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


## Superseded next-target selection — 2026-11-04

Commit 77871c4903738378fcbc4c5553ae77426d09cb26 selected cross-node word-break:break-all as a possible next slice. Before implementation, a split-versus-joined keep-all regression exposed a concrete mismatch: the joined CJK sequence occupied one line, while the same sequence split by an inline span occupied three. The active plan replaces the speculative break-all target with the observed keep-all suppression gap. The uncommitted regression was run twice and failed both times with the same 3-versus-1 line count; the fix remains pending in the active worktree.

## Superseded active handover archived 2026-11-04

Archived from the active handover at source HEAD `db80643d519161ed4b7d36c1ac4790c2a8c0f7f1` before this 2026-11-04 update. This snapshot preserves its verification history and original continuation statement. That next target is now implemented by `5b388e9c43a36ae3eeb4460afcbf8c62d651aa93`; exact-SHA review ACCEPTED it against `3e1e4dc4a3294a8b999fe1d1abc23bfbcdbebe19`. The old width-8 regression framing was not valid because its joined-text case also wrapped; a valid 40px cross-node fixture exposed the actual defect and now passes. The current status is in [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

# Next Agent Plan

## Current checkpoint

- Branch: codex/product-readiness-css-js-2026-10-23. Latest source commit: 9717a2479ac82b1f32e68940475340533c2c5034, parent 5017efc8b36160d55125f8b27a69271e562f0713. The latest source commit is vendor: preserve sync iterator close timing. Handover-only commits 77871c4903738378fcbc4c5553ae77426d09cb26, 3fa45d421c52f0dd41daafb37069d6f5de01830d and 4e69c88e46f43f6a26b2222bddd438c66596b765 follow that source commit.
- GPT-6 Luna High exact-SHA review ACCEPTED source commit 9717a2479ac82b1f32e68940475340533c2c5034 against parent 5017efc8b36160d55125f8b27a69271e562f0713. The reviewer confirmed the generated builtin header matches the JavaScript source and ran git diff --check; they did not run tests. Documentation commit 77871c4903738378fcbc4c5553ae77426d09cb26 was rejected for a leading plus preventing the handover title from rendering; follow-up 3fa45d421c52f0dd41daafb37069d6f5de01830d removed it and was accepted. Documentation commit 4e69c88e46f43f6a26b2222bddd438c66596b765 was rejected because it did not say the recorded green full gate predates the new failing regression; this handover now clarifies that chronology.
- Commit 5017efc8 had been rejected by exact review for awaiting a synchronous iterator close result after a yielded promise rejected. Commit 9717a247 separates synchronous and asynchronous close paths; the current regression proves a pending sync return promise does not delay the original rejection.
- Preserve the user-owned .gitignore modification and untracked latest_code_20261030a.zip and reference/. .github/workflows/ remains absent. No push or pull request was made; the current branch has no upstream configured. The worktree also contains an uncommitted layout regression that currently reproduces the keep-all boundary defect; do not commit it without its implementation.
- The active checkpoint is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md); this snapshot preserves the superseded handover.

## Third-party static review status

Findings 1–9 were verified against the current committed tree and addressed:

1. Focus changes use bounded FIFO owner-focus queues extracted from interactive_demo.rs. Tests cover mixed producers, saturation, stale-result ordering, and window deactivation with a transition pending.
2. Shaped-range mapping failures fall back to original text. Tests cover empty, malformed, mid-codepoint, out-of-range, and ligature-expanded ranges.
3. TextTransform retains its public variants and uses composable case/width/kana components, including lowercase/full-size-kana.
4. Transform resource-limit fallback is deterministic and increments the bounded transform_budget_fallback_count diagnostic, including at the 16 MiB rendered-resource cap.
5. Final_Sigma context crosses adjacent CSS-visible inline text resources with bounded scans and resets at supported block, flex-item, break, and atomic boundaries.
6. Collapsed-gap adjacency uses numeric coordinate equality; signed-zero and one-ULP boundary cases are tested.
7. The pointer-focus replay test's shutdown race was fixed with a FIFO dispatch-result barrier. Exact rerun history is retained below and in the archive.
8. Superseded handovers are archived, their historical self-reference was corrected, and current links were checked.
9. Focus/input queue logic is in the production owner-focus module with deterministic tests; interactive_demo.rs no longer owns that queue.
10. Native acceptance remains unavailable. Current cua.getState showed Acrolium and AcroliumPreview stopped and no Acrolium window. cua.getApp("Acrolium") timed out with error -10005. A prior local demo launch remained alive but logged LaunchServices/HIServices-XPC invalid-connection errors, and earlier bundle bindings timed out. No live native pointer/keyboard/text/IME event delivery, accessibility-tree capture, VoiceOver, or clipboard acceptance was obtained. Windows and Linux runtime acceptance are open.

## Verification and rerun record

For the Array.fromAsync correction, the first attempted next-rejection assertion observed true|open,next,return while expecting true|open,next; that fixture was superseded by the committed async-next regression. The first post-source-patch Array.fromAsync filter used stale rquickjs-sys artifacts and all three selected tests failed; cargo clean -p rquickjs-sys was then run. After rebuilding, next-rejection and normal-completion tests passed, while the mapper-close assertion failed because its fixture did not publish the call log before close settled. The fixture was corrected and the generated header rebuilt; the three-test Array.fromAsync filter then passed 3/3. Formatting check next reported only a rustfmt line-wrap difference; cargo fmt --all corrected it. The acro-script crate passed 262/262.

The baseline layout check CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-layout word_break passed 2/2. The new word_break_keep_all_does_not_reenable_cjk_breaks_at_inline_boundaries regression was run twice before implementation; both runs failed with joined text on one line and split inline text on three. The first formatting check reported one rustfmt wrap, cargo fmt --all corrected it, and the second run reproduced the same mismatch. The last green full local gate predates this new regression and has not been rerun against the current worktree. The first full local gate then failed in demo::tests::deferred_input_retries_in_order_and_preserves_final_text_selection because a legitimate Contended submission was asserted as Queued. The test was corrected to await capacity wakeup and flush the retained task; its focused run passed 1/1, and the next full gate passed. That completed gate preceded the sync-close correction. After commit 9717a247, the new pending-return regression passed 1/1, the Array.fromAsync filter passed 4/4, and cargo test -p acro-script passed 263/263 plus zero doctests. The pre-regression CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh run exited 0: formatting, all-target workspace check, workspace tests and doctests, example tests, strict Clippy, and the no-CI guard passed. It included 302 interactive_demo tests, 2 native_render tests, and 63 macOS platform tests; one live HTTPS test was ignored.

Focus-test history must retain failures as well as later passes: before the FIFO completion barrier, one focused pass was followed by a 20-run stress failure at iteration 4 during shutdown. After the barrier, 50/50 repetitions passed. One --exact invocation selected zero tests and is not a pass; one deactivation-filter run had no captured result and is not counted; the later exact deactivation test passed 1/1. The pointer-focus replay test also passed in the current 302-test example suite. Detailed prior observations remain in the archive.

Before the keep-all layout change, cargo bench --locked -p acro-text --bench line_planner reported reused-scratch keep-all/mixed-CJK medians of 156.078 µs at 4 KiB (93 lines, 66,320 retained bytes) and 2,708.875 µs at 64 KiB (1,489 lines, 1,061,140 retained bytes). cargo bench --locked -p acro-layout --bench inline_formatting reported 689.532 µs per layout for a 35,854-byte mixed-inline fixture. These are single-run baselines, not performance claims. No benchmark was run for the iterator correction.

## Next bounded target

Continue the broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness work; the project is not complete.

Target: support CSS Text Level 3 word-break:keep-all suppression across adjacent inline DOM text resources when both sides use the same computed value. The before-state regression shows the same CJK sequence stays on one line as a single text node but breaks into three lines when split around an inline span. CSS Text 3 says inline box boundaries do not create soft-wrap opportunities and keep-all suppresses opportunities between typographic letter units; values at boundaries with differing computed styles remain out of scope. See [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#word-break-property).

Before implementation, preserve the failing regression and inspect inline flow, line-planner emission, and existing keep-all tests. Keep grapheme and shaping clusters atomic; preserve mandatory breaks, whitespace, overflow-wrap emergency behavior, per-run styles, source ranges/copy order, and bounded scratch. Re-run the line-planner and inline-formatting before/after benchmarks if the fix changes hot-path work; report characterization only and make no performance claim without comparable evidence. Run focused tests, affected package suites, and the full local gate before the source commit. Review every commit at its exact SHA with GPT-6 Luna High before creating the next one.

## Constraints

Keep focus, transform, document traversal, name computation, and queue storage bounded. Keep external-page scripts disabled and .github/workflows/ absent. Preserve .gitignore, latest_code_20261030a.zip, and reference/. Do not push or open a PR without authorization. Do not claim complete CSS 3.0, ES2026, native accessibility, comparative performance, or production-browser readiness.


## Superseded active handover snapshot (2026-11-04, before capitalize-category correction)

Archived from `NEXT_AGENT_PLAN.md` before its rewrite, at source HEAD `545058c121df481c67afb0142b6907aa0d623750`. This snapshot preserves the previous checkpoint, verification, and now-completed capitalize target. The current handover is [`NEXT_AGENT_PLAN.md`](NEXT_AGENT_PLAN.md).

---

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


## Superseded active handover snapshot (2026-11-04)

Archived from `NEXT_AGENT_PLAN.md` immediately before its rewrite, at source HEAD `56f48571feedd49a0de7c18214f00bb2cf414920`. The checkpoint and next-target text below are historical. The current handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The copied archive self-reference points to this snapshot section; other relative links remain rooted in `docs/agents/`.

---

# Next Agent Plan

## Current checkpoint

- Branch: `codex/product-readiness-css-js-2026-10-23`. Latest code commit: `db80643d519161ed4b7d36c1ac4790c2a8c0f7f1` (`test: wait for worker state after update wake`), parent `5b388e9c43a36ae3eeb4460afcbf8c62d651aa93`.
- Exact-SHA GPT-6 Luna High reviews ACCEPTED `5b388e9c` against `3e1e4dc4` and `db80643d` against `5b388e9c`. The first review ran focused and full layout tests plus the new layout benchmark; the second inspected the test diff and ran `git diff --check` only.
- `1f053dc985636e457e49e3639caa1a5738faa5fe` (`docs: scope verification to change risk`) was read as requested. This handover supersedes the stale continuation target archived in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-active-handover-snapshot-2026-11-04).
- Preserve the existing uncommitted `.gitignore` edit and untracked `latest_code_20261030a.zip` and `reference/`. Do not stage or modify them. `.github/workflows/` remains absent; do not push or open a pull request.

## Third-party static review disposition

Findings 1–9 have been reconciled against the current committed tree; applicable source findings have regression coverage. The current bounded cross-node keep-all addition is documented in [`word-break-keep-all.md`](../evidence/word-break-keep-all.md) and the [roadmap](../roadmap/00-roadmap.md).

1. Focus transitions and deferred focus events use bounded FIFO queues in `crates/acro-platform-macos/src/owner_focus.rs`, not a single pending slot. Tests cover mixed producers, queue saturation, result reordering/staleness and deactivation while a transition is pending.
2. `merge_case_expansion_clusters` returns to original-text shaping when a transformed range is empty or cannot map safely. Regression cases cover empty, malformed, mid-codepoint, out-of-range and ligature-expanded ranges.
3. The public `TextTransform` enum remains compatible. `TextTransformComponents` composes case, full-width and full-size-kana operations without adding a variant for each combination; lowercase/full-size-kana is included.
4. Transform-budget exhaustion, including the 16 MiB rendered-resource cap, deterministically uses identity text and increments the bounded `transform_budget_fallback_count()` diagnostic.
5. Final_Sigma context crosses adjacent CSS-visible inline text resources using bounded traversal and resets at supported block, flex-item, break and atomic boundaries. Split/joined text, hidden/out-of-flow content, case-ignorable context and boundary behavior have regressions.
6. Collapsed-gap edge merging uses numeric coordinate equality through `same_inline_position`: signed zero is equal and a one-ULP difference stays distinct. Both boundaries have deterministic tests.
7. The focus replay failure was caused by test shutdown preceding worker task completion. A FIFO dispatch-result barrier fixes that cause; the historical 20-run failure and subsequent 50/50 pass, plus this turn's exact run, are recorded below.
8. Superseded handovers are archived with provenance. Relative Markdown links in the active plan and archive resolve; the old active plan's incorrect next-target status is explicitly superseded.
9. Focus/input queue logic was extracted from the large demo into the testable production `owner_focus` module.
10. Native acceptance remains open. The current desktop has Acrolium stopped and no window; `cua.getApp("Acrolium")` timed out with error `-10005`. No physical pointer, keyboard, text/IME delivery, accessibility-tree, VoiceOver or clipboard acceptance was obtained. Windows and Linux runtime acceptance also remain open. The application must be reachable for those checks.

## Verification and rerun record

- Definitive local gate: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 after the source and worker-test corrections. It covered formatting, workspace all-target check/tests/doctests, strict Clippy, example tests and the no-hosted-CI guard. It included 297 layout tests, 76 text tests, 302 `interactive_demo` tests, 2 `native_render` tests and 64 macOS platform tests; one live HTTPS test was ignored.
- Earlier full-gate attempts in this batch are retained: first Clippy reported `clippy::question_mark`; after that fix a worker-wake example test failed because one wake can carry only a dispatch-result update; after its synchronization fix Clippy reported `single_char_add_str`; a later gate process ended without a captured result (`write_stdin` returned unknown process ID). None counts as green. The next complete gate exited 0.
- `retained_fixture_document_starts_a_worker_that_wakes_and_runs_delegated_action` failed once in the full gate at a one-wake snapshot assumption. It now consumes updates until the fixture status is published; its focused rerun passed 1/1, then the complete example suite passed 302/302.
- `pointer_focus_waits_for_transition_result_before_replaying_input` had a historical stress failure at iteration 4 of 20 before the completion barrier; after the barrier 50/50 repetitions passed. This turn's `--exact` rerun passed 1/1 and it also passed in the complete example suite. One old `--exact` invocation selected zero tests, one deactivation-filter run had no captured result, and neither is counted as a pass.
- Keep-all fixture history: the first width-8 cross-node comparison was invalid because the joined text also wrapped. A valid width-40 fixture first had a test lookup typo, then exposed a real failure when a following separate whitespace node erased accumulated lookahead width. After correcting the fixture and preserving accumulated width at that separator, the regression passed. Focused word-break tests passed 4/4, lookahead tests 3/3, and `acro-layout` passed 297/297 plus doctests.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` is absent.
- `cargo bench --locked -p acro-layout --bench inline_formatting` was run for the new bounded layout path. One run measured mixed-inline at 711.100 µs/layout and cross-node-keep-all at 293.329 µs/layout; the exact-SHA reviewer also measured the cross-node fixture at 285.895 µs/layout. An earlier run before the output-header correction measured 674.137 and 286.871 µs/layout respectively. These are seven-sample synthetic medians within separate invocations; no equivalent before-state cross-node benchmark exists, so make no performance claim.
- The current CUA snapshot confirmed Acrolium/AcroliumPreview stopped with no windows; app binding timed out. Native interaction and accessibility are therefore unavailable, not passed or failed. The selected Test262 evidence remains limited to 498 tagged files/990 executions against upstream QuickJS-NG; it does not establish full ES2026 conformance in Acrolium.

## Next bounded target

Continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness work. The product is not complete. Start with a focused standards-to-implementation audit of the next unsupported CSS Text Level 3 behavior in `docs/roadmap/00-roadmap.md`; identify one normative case with a deterministic regression and the smallest coherent implementation before editing. Preserve source ranges, grapheme/shaping-cluster atomicity, queue and resource bounds, and public API compatibility. Run the relevant package checks and benchmark only when a hot path changes; commit one coherent slice and obtain GPT-6 Luna High exact-SHA review before the next commit. Continue independent code work even while native acceptance is unavailable, and retry native acceptance when the app can be launched and bound. Do not claim full CSS 3.0, ES2026, native accessibility, comparative performance or production-browser readiness.

## Superseded active handover snapshot (2026-11-05, before line-break loose support)

Archived from `NEXT_AGENT_PLAN.md` at source HEAD `d6e5209766289adbdcef652161e91595d22a5ea1`. The snapshot preserves the previous checkpoint and rerun history; its source-head summary and locked-Mac acceptance status had become stale by the time it was archived. One stale internal archive anchor was corrected; the current correction and continuation are in [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). Relative links are rooted in `docs/agents/`.

---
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
8. Superseded handovers retain provenance in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-checkpoint-2026-11-04-accessibility-role-snapshot).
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

## Focus test rerun ledger

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- Before the barrier fix, the test signalled from the dispatch callback before the page worker completed its checkpoint, so shutdown could race with a task still in flight.
- One correctly filtered focused run passed before stress. The pre-fix 20-run stress attempt stopped at iteration 4 with a shutdown assertion failure after the event-order assertions had passed; only four iterations ran.
- After the test-only FIFO dispatch-result barrier was added, the focused stress loop passed 50/50.
- Later archived handovers record two further focused 1/1 reruns, one qualified deactivation test passing 1/1 after an earlier deactivation-filter invocation with no captured result, and passes in complete 302-, 303- and 304-test example suites. The current source head also passed an explicit focused 1/1 rerun and the 304-test example suite.
- The native-accessibility evidence reports three explicit focused reruns during its test batch. That session summary may overlap the focused counts above; the original records do not provide unique run identifiers, so do not sum the summaries into a new total.
- An unqualified `--exact` invocation selected zero tests because it omitted the module prefix. It is not a pass. The deactivation invocation with no captured result is also not a pass; the later qualified result is.

The latest source-level record is in [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md); this ledger preserves the failure and rerun history from the superseded handovers above.

## Focus test rerun continuation (2026-11-05 readiness review)

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- One explicit focused rerun on the in-progress readiness tree passed 1/1. The test also passed in each of the five full `interactive_demo` suites below.
- Full gate attempt 1: `interactive_demo` passed 304/304; strict Clippy later stopped on `type_complexity` in the newly expanded style traversal frame.
- Full gate attempt 2: `interactive_demo` passed 303/304; `enter_submits_keydown_before_its_default_click` timed out. The pointer-focus test was among the passing tests; the suite failure was separate.
- Full gate attempt 3: after the Enter test switched to `consume_page_updates_until`, the complete gate exited 0 with `interactive_demo` 304/304 and `native_render` 2/2.
- Full gate attempt 4: after the first malformed-extension validation correction, the gate exited 0 with `interactive_demo` 304/304.
- Full gate attempt 5: after duplicate extension-singleton validation, the definitive gate exited 0 with `interactive_demo` 304/304 and strict all-target Clippy.
- The Enter test had one failing suite execution, one passing focused rerun before its test-harness correction, one passing focused rerun after the correction, and passes in full gates 3–5. The correction uses the normal ordered update consumer and its pending-task flush; no worker production code changed for this separate failure.
- The new language-tag test initially failed once because the first correction left a valid private-use subtag marked incomplete. Clearing that state on the first private-use value fixed it; the focused test passed, and the later duplicate-singleton-expanded focused test also passed.

## Superseded active handover snapshot (2026-11-05, before CJK language-conditioned line breaking)

Archived from `NEXT_AGENT_PLAN.md` at handover commit `f3d339e908fb4be9319f96bde7d0361180db2038`. Its current-head and next-target claims are superseded by [the current handover](NEXT_AGENT_PLAN.md). The snapshot preserves the prior dispositions and verification history.

# Next Agent Plan

## Repository state

- Branch: codex/product-readiness-css-js-2026-10-23; stay on this branch.
- Current source head: 0d70ead7a82b06da39df4cb4a17440d6de970e45, reviewed by GPT-6 Luna High and accepted with no findings. Review was static and did not run tests. The preceding Final_Sigma regression is d6e5209766289adbdcef652161e91595d22a5ea1.
- Preserve the existing user change in .gitignore and untracked latest_code_20261030a.zip and reference/. .github/workflows/ is absent. Do not push or open a PR without authorization.
- The prior active handover is preserved in [the earlier snapshot](#superseded-active-handover-snapshot-2026-11-05-before-line-break-loose-support).

## Third-party review disposition

1. Focus changes now use bounded FIFO queues in production [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs). Mixed window, pointer, radio and keyboard producers, saturation, stale/reordered results and deactivation while pending have deterministic tests.
2. merge_case_expansion_clusters in [acro-layout](../../crates/acro-layout/src/lib.rs) uses original-text shaping when transformed shaped ranges are empty or unmappable. Empty, malformed, mid-scalar, out-of-range and ligature-shaped cases are covered.
3. The public TextTransform enum stays compatible. TextTransformComponents in [acro-style](../../crates/acro-style/src/lib.rs) composes case, width and kana without a variant for each combination; lowercase/full-size-kana is included.
4. The 16 MiB rendered-resource cap has deterministic identity fallback and a bounded transform_budget_fallback_count diagnostic in [acro-text](../../crates/acro-text/src/lib.rs).
5. Final_Sigma context crosses adjacent inline DOM text nodes within DocumentLimits. The documented block/flex, br and replaced-inline boundaries are a narrow subset. Split/joined and pre-line cases are covered.
6. Collapsed-gap adjacency in [acro-layout](../../crates/acro-layout/src/lib.rs) uses numeric f32 equality; signed zero merges and a one-ULP difference stays separate in deterministic tests.
7. The intermittent pointer-focus test failure was a worker-shutdown race. A FIFO dispatch-result barrier fixes it; rerun history is below and in the archive.
8. Superseded handovers are archived with provenance; the active plan is concise and its links were checked.
9. Focus/input queue ownership and tests were extracted from the 38k-line demo; see [interactive_demo.rs](../../crates/acro-platform-macos/examples/interactive_demo.rs).
10. Native acceptance is partial. The preview built from this source head is visually reachable through CUA, but its accessibility tree exposes only the host window/menu and the pointer action returns -10005 noWindowsAvailable. Simulated Shift+Tab focused the input, direct typeText did not enter text, paste inserted “UI probe”, and Tab+Return reset the fixture input. Physical input, VoiceOver, outbound copy and IME remain unverified; Windows/Linux runtime acceptance is unavailable. See [native acceptance evidence](../evidence/native-accessibility.md).

## Verification and observations

- On source head 0d70ead7, the full local gate passed: workspace check, unit/doc tests, examples, strict Clippy and the no-hosted-CI guard. It included 304/304 interactive_demo tests and 2/2 native_render tests; one live HTTPS test was ignored. The named pointer-focus test passed in that suite and in a separate current-source 1/1 run.
- The full pointer-focus rerun ledger records the pre-fix iteration-4 shutdown failure, 50/50 post-fix stress pass, later focused reruns, complete example-suite passes, current-source 1/1 pass, and attempts that selected zero tests or had no captured result. See [the rerun ledger](#focus-test-rerun-ledger).
- The optimized reused-scratch line-planner benchmark characterized auto/loose at 135.319/266.141 µs for 4 KiB and 2,685.521/4,571.688 µs for 64 KiB on a punctuation-rich fixture with no loose-only boundary. This measures classification overhead, not dense loose wrapping or page latency; no general performance claim follows.
- The source-tree render smoke matched its trace fixtures. Native render smoke passed ten pixel baselines and probes with tracked evidence unchanged. The ad-hoc preview bundle built and validated.
- Focused pointer click was attempted on the running preview and failed with noWindowsAvailable. CUA did show the rebuilt fixture. The AX snapshot lists only the host window and menu; UI evidence is simulated and does not establish physical-device or VoiceOver acceptance.
- Exact-SHA review accepted 0d70ead7 with no actionable findings; it was static. No full CSS 3.0, ES2026, cross-platform, native accessibility or production-browser readiness claim is supported.

## Before/after and remaining limits

The single transition slot and stale-resend path are replaced by bounded FIFO ownership and correlation tests. The intermittent focus failure now waits for the worker’s dispatch result before shutdown. Invalid transformed shaper ranges retain a safe original-text path. Transform composition preserves the public enum. Final_Sigma scans are bounded across adjacent inline text nodes, with documented reset boundaries. The cap fallback remains deterministic and now exposes a bounded diagnostic.

The CUA app was reachable visually after packaging, but pointer operations and document-level accessibility inspection were not available. Text typing through the automation API failed; paste and keyboard navigation/reset succeeded. Native render capture is separate from native input acceptance. No accessibility performance benchmark was run. The line-planner timings above are workload characterization only.

## Stop reason and next bounded target

All ten review items have been reconciled against the current source. Item 10 remains only partially verified because the local CUA pointer and document accessibility surfaces are unavailable. Continue the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal.

Next bounded source target: audit CSS Text Level 3 language-sensitive punctuation tailoring for line-break normal/strict, whose current implementation uses the Unicode 15.0 default baseline. Select one normative prohibition with an explicit language condition, add planner and layout regressions, then implement only that case while preserving auto/loose output, mandatory breaks, grapheme/shaping-cluster atomicity, source ranges and bounded scratch. Verify the rule in [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#line-break-property) before coding, run the relevant tests and full local gate, and benchmark the planner if its hot path changes. Stop at the tested subset; do not claim full CSS Text conformance. Retry native UI acceptance when CUA exposes pointer and document AX surfaces.

## Invariants

- Keep queues, Unicode context, resource growth and layout scratch bounded and deterministic. Preserve original source ranges/copy order, shaping clusters and the public TextTransform API.
- Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Keep .github/workflows/ absent. Do not push or open a PR without authorization.
- Preserve .gitignore, latest_code_20261030a.zip and reference/. Keep the broader readiness goal active and do not claim completion without standards, runtime, cross-platform and performance evidence.

## Focus test rerun continuation — 2026-11-05 explicit soft-hyphen batch

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- Full local gate attempt 1 on the worktree leading to source `890d40a8`: the workspace tests and examples passed, including `interactive_demo` 304/304 and `native_render` 2/2; the pointer-focus regression was included and passed. The script then failed strict Clippy on the test-only old helper and two new private helper arity lints.
- After adding `#[cfg(test)]` to the compatibility helper and narrowly allowing the two private helper signatures, focused `acro-layout` all-target Clippy passed.
- Full local gate attempt 2 on the same source tree exited 0, including `interactive_demo` 304/304 and strict workspace Clippy; the pointer-focus regression passed in that suite as well.
- No pointer-focus assertion failure occurred in these two suite executions. This records both actual full-gate reruns in addition to the prior focused/stress and suite history above; do not count benchmark/test attempts as pointer-focus runs unless the named test was selected or its enclosing suite actually ran.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The superseded active snapshot before the explicit soft-hyphen source work is [archived separately](NEXT_AGENT_PLAN.archive-2026-11-05-before-explicit-soft-hyphens.md).

## Focus test rerun continuation — 2026-11-05 bounded text-value batch

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- On the worktree whose source changes were committed as `347998124dabea7a57f22c2e3dddf2aa91899104`, the test passed once within `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-interaction -p acro-platform-macos --all-targets`.
- It passed once within `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-browser -p acro-interaction -p acro-platform-macos --all-targets`.
- It passed once within `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`.
- These are three actual executions in this batch. No failure occurred. The earlier pre-fix shutdown failure, 50/50 post-fix stress result, and previous reruns remain in the preceding ledger; they are not replaced or recounted here.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The superseded checkpoint before bounded text-value replacement is [archived separately](NEXT_AGENT_PLAN.archive-2026-11-05-before-accessibility-setvalue.md).

## Focus test rerun continuation — 2026-11-05 native SetValue regression

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- The test passed once in the macOS all-target run before its test module was briefly relocated: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --all-targets`.
- After restoring the test to the `NativeApplication` owner module, it passed again in the final macOS all-target run with 71 library tests, 304 `interactive_demo` tests, and 2 `native_render` tests.
- It passed a third time in `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`.
- These are the three actual executions in the native SetValue regression batch. All passed; no other test invocation is counted as a pointer-focus rerun.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The preceding active handover is preserved in [the snapshot before the native queue regression](NEXT_AGENT_PLAN.archive-2026-11-05-before-native-queue-regression.md).

## Focus test rerun continuation (2026-11-06 CJK fixture correction)

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- Suite run 1: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo` ran 304 tests after the sample was inserted before existing controls: 292 passed and 12 coordinate-based pointer tests failed because the fixture shifted their targets. The named pointer-focus test passed within this run.
- Suite run 2: the same command after moving the sample to the end passed 304/304.
- Gate run: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0, including `interactive_demo` 304/304 and the pointer-focus test.
- Focused run: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture` passed 1/1.
- Suite run 3: after exact-SHA review required the sample to be one text run, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo` passed 304/304, including the pointer-focus test. A subsequent `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 build --locked -p acro-platform-macos --example interactive_demo` exited 0; it did not run the test.
- These are all actual pointer-focus executions in this work session: one in the initial failing suite, one in the 304/304 relocation rerun, one in the full local gate, one separate focused run, and one in the post-review-correction suite. All five executions passed. The suite's 12 unrelated coordinate failures are recorded above and were corrected by moving the sample, not by changing production focus behavior.

This failure episode does not change the historical diagnosis: the intermittent pointer-focus shutdown assertion was a test teardown race. The dispatch-result barrier is test-only; production queue correctness is covered separately by [OwnerFocusQueue tests](../../crates/acro-platform-macos/src/owner_focus.rs). Earlier pre-fix stress failure, 50/50 post-fix stress, and all prior sessions remain in the preceding ledger sections.

## Focus test rerun continuation — 2026-11-06 CJK line-break batches

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- The full local gate for the U+30FB loose-break implementation passed `interactive_demo` 304/304; the named test ran and passed once.
- The full local gate for the nine additional centered punctuation marks also passed `interactive_demo` 304/304; the named test ran and passed once.
- These are two actual pointer-focus executions in the CJK line-break batches. No failure occurred. The benchmark runs and focused text/layout tests did not run this pointer test.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The superseded handover before centered-punctuation expansion is [archived separately](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-centered-set.md).

## Focus test rerun continuation: 2026-11-06 locale-context batch

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- Full-gate run 1: `./scripts/check-local.sh` ran `interactive_demo` 304/304, including one pass of the named test. The gate later failed strict Clippy on four `acro-layout` lints in the locale-context scanner.
- Full-gate run 2: after those lint-only corrections, `./scripts/check-local.sh` ran `interactive_demo` 304/304, including one pass of the named test; the full gate exited 0.
- Two earlier full-gate attempts in the same locale batch also ran the named test: run 1 passed within `interactive_demo` 304/304 before Clippy failed on an `acro-text` collapsible-if; run 2 passed within `interactive_demo` 303/304, where the unrelated `external_get_forms_submit_through_implicit_enter_once` test failed.
- These are all four actual executions of the pointer-focus test in this batch. It passed in each. The failed implicit-Enter run is separately covered by the exact-result wait fix in `85bffbd76857a56e8c12c721cffa2194f6487960`; the zero-test command and locale benchmark did not execute the pointer-focus test.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). The superseded pre-locale handover is [archived separately](NEXT_AGENT_PLAN.archive-2026-11-06-before-turkic-lowercase.md).

## Focus test rerun continuation: 2026-11-06 deferred-input queue extraction

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- One initial full `interactive_demo` invocation yielded after 30 seconds. Its tool wrapper did not retain the nested command session ID or final exit status, and the captured test list ended before the pointer-focus test. This invocation is not counted as a pass; whether the test later ran is unknown.
- The direct focused command `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture` passed 1/1.
- A captured standalone `interactive_demo` run passed 304/304. The pointer-focus test was one of those tests.
- Full-gate attempt 1 stopped while compiling the example tests because four setup calls ignored the new queue's `must_use` enqueue result. It did not run the `interactive_demo` suite, so it did not run the pointer-focus test.
- After asserting those enqueue results, a second captured standalone `interactive_demo` run passed 304/304, including the pointer-focus test.
- Full-gate attempt 2 ran `interactive_demo` 304/304 and `native_render` 2/2, including the pointer-focus test, then failed strict Clippy on `manual_is_multiple_of` in the new test helper.
- Full-gate attempt 3 passed: workspace all-target check, unit and doc tests, `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy. The pointer-focus test ran and passed once in that suite.

Thus, four completed example-suite runs and one direct focused run in this batch observed the pointer-focus test pass. The initial yielded invocation remains uncounted with its test outcome unknown. Earlier runs are recorded in the preceding ledger sections.

## Focus test rerun continuation — 2026-11-06 placeholder transform batch

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- The full local gate `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` ran `interactive_demo` 304/304, including one pass of the named test; strict workspace Clippy also passed.
- The explicit focused command `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture` passed 1/1.
- These are the two pointer-focus executions in this batch. No failure occurred. Placeholder/layout focused tests and the separate transform rerun did not execute this focus test.

The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Focus test rerun continuation 2026-11-06 Turkic placeholder follow-up

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- The full local gate `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed and ran `interactive_demo` 304/304, including one pass of the named test.
- The focused placeholder/style regression commands did not execute this test. No separate direct focus-test rerun was performed in this follow-up.

This is one actual pointer-focus execution in this batch. The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Archived active handover before live-input transform — 2026-11-06

The complete active handover from the `f631af3a38ac2f6f451fc062c1e905f68ee48782` base is preserved in [the pre-live-input snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-live-input-transform.md). It is superseded by the current [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). Relative links in the snapshot resolve from this directory.

## Focus test rerun continuation — 2026-11-06 live-input transform

Test: `pointer_focus_waits_for_transition_result_before_replaying_input`.

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` completed with exit code 0. Its `interactive_demo` example suite passed 304/304, including one pass of this focus test.
- No separate focused rerun of this test was performed in this batch.

This is one actual execution in this batch. The current source handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Focus test rerun continuation — 2026-11-06 live-textarea transform

Test: `demo::tests::pointer_focus_waits_for_transition_result_before_replaying_input`.

- A standalone focused run performed earlier in this batch passed 1/1; the condensed execution record did not retain its exact shell flags.
- The runner-enabled `./scripts/check-local.sh` completed with exit code 0. Its `interactive_demo` suite passed 304/304, including one pass of this test.
- `cargo +1.95.0 test --locked -p acro-engine --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --exact` failed before test discovery because `acro-engine` has no `interactive_demo` example.
- The corrected package command with the unqualified name and `--exact` exited 0 but ran zero tests (304 filtered out); it is not counted as a test execution.
- The fully qualified focused command `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-platform-macos --example interactive_demo demo::tests::pointer_focus_waits_for_transition_result_before_replaying_input -- --exact` passed 1/1.
- The first no-runner full-gate attempt was interrupted after the workspace check and before tests; it did not run this test. No pointer-focus failure occurred in this batch.

These are three actual executions in this batch: the earlier standalone focused pass, the 304/304 suite pass, and the fully qualified 1/1 run. The two unsuccessful filter attempts and the interrupted gate are retained above for audit but did not execute the test. The current handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

## Review correction — 2026-11-06 textarea expansion rows

Exact-SHA GPT-6 Luna High review of `c518027adea965d4c23247362e95f27db9c97a5c` rejected the commit because textarea visual-row planning shaped rendered text without consulting the source/rendered crosswalk. At 8px width, uppercase `ßx` rendered as three ranges `(0,1)`, `(1,1)`, `(2,1)`, splitting the `SS` expansion.

- The first focused test selection used `--exact` without the `tests::` module prefix and ran zero tests. The corrected command `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-engine tests::transformed_textarea_expansion_stays_atomic_across_rows_and_maps_pointer_caret -- --exact` failed before the fix with three rows, reproducing the review finding.
- The same corrected focused command passed 1/1 after `plan_textarea_visual_rows` merged rendered clusters through the source crosswalk. The initial `ßx` case asserted two rows `(0,2)` and `(2,1)`, caret placement on row two, and pointer placement on a source grapheme boundary.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.95.0 test --locked -p acro-layout -p acro-interaction -p acro-engine` exited 0; the layout suite passed 338/338 and all tests/doc-tests in the three selected packages passed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 clippy --locked -p acro-layout -p acro-engine --all-targets -- -D warnings` exited 0. Formatting passed.
- The regression was then strengthened to `a\nßx` to verify the nonzero rendered-line base. It passed again with ranges `(0,1)`, `(2,2)`, `(4,1)`, caret placement on row three, and a pointer hit at source offset 2 or 4. The exact focused test and strict Clippy both passed after this test-only strengthening.
- The full local gate was not rerun after this correction and remains due at the end of the current substantive finding batch. No `pointer_focus_waits_for_transition_result_before_replaying_input` execution occurred in this correction.

The pre-correction handover is preserved in [the exact snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-expansion-row-fix.md). The correction awaits exact-SHA GPT-6 Luna High review before another commit.

## Exact-SHA review continuation — 2026-11-06 textarea expansion correction

GPT-6 Luna High reviewed `9746b27b8517ea4db1864faac59c7d5302b90e92`. It found no source-code issue in the crosswalk rebasing, shaped-range fallback, bounded row planning, or expansion-row caret/pointer regression. The only requested change was to identify `9746b27` as the current implementation commit in `NEXT_AGENT_PLAN.md` and distinguish it from the rejected `c518027` parent. This documentation-only follow-up records that state; it does not rerun tests or change implementation code.

The handover immediately before that update is preserved byte-for-byte in [the pre-review snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-reviewed-head-record.md). Continue only after exact-SHA review of the documentation follow-up; then begin the bounded focus-transition submission-loss fix.

## Handover-link review continuation — 2026-11-06

GPT-6 Luna High reviewed documentation-only commit `f04d105cc4ae16933f4fe1d532b1b495933c7271` and rejected two active-plan anchors: the archive section heading contains an em dash, which produces a double hyphen in its GitHub heading slug. The corrected anchors are `#review-correction--2026-11-06-textarea-expansion-rows` and `#focus-test-rerun-continuation--2026-11-06-live-textarea-transform`. The pre-fix handover is preserved byte-for-byte in [the pre-anchor-fix snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-anchor-fix.md). This documentation-only correction does not change implementation code or rerun tests.

## Third-party static-review reconciliation — 2026-11-06

At the start of this batch, HEAD was `5e9476fe` and the active handover still marked findings 1, 2, and 5 open. The user-owned `.gitignore` edit and untracked `latest_code_20261030a.zip` and `reference/` were present. They were not changed or staged. `.github/workflows/` remained absent.

Four local commits addressed the remaining review findings. Each exact full SHA was reviewed by GPT-6 Luna High and accepted before the next commit:

- `3874df1ef26a2b3b17ac68d1d5309539a5e037b8` — `platform: retain failed owner-focus transitions`. `OwnerFocusQueue::mark_submission_failed` retains the unsubmitted head and blocks retries, new transitions, and deferred input after an unexpected terminal admission failure. The adapter records a bounded error rather than discarding the transition. Queue storage and tests remain in `owner_focus.rs`; `interactive_demo.rs` keeps worker/result orchestration.
- `fb9d7b377b82e083b1a1203c108a959f787cea1a` — `layout: fall back for missing transformed clusters`. Empty shaped metrics now request the existing original-text fallback when rendered text is nonempty. Empty metrics remain valid when the transformed source is genuinely empty, as with Turkic dot removal. The test-first assertion failed before the fix; an initial overbroad rejection then failed three Turkic tests and was corrected to distinguish zero rendered output. Final checks passed.
- `a5603168b57afe56b3384a0b79071255a6702abf` — `docs: clarify final sigma context boundaries`. The CSS Text Level 3 rule is distinguished from Acrolium's narrow reset at supported replaced atomic inline elements. Current W3C CSS Text and CSS Display text was checked; regression tests cover both sides of the supported replaced elements.
- `8e4af93b6bbf61eff48472285e3aa06533e15154` — `docs: record current native preview attach limit`. At this branch head, CUA listed the preview as running, but `cua.getApp("dev.acrolium.preview")` timed out after 120 seconds and reset the session. No package was rebuilt for that exact head; no current-source window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. This commit records the limit without attributing older-source successes to current code.

The other findings were checked against the committed tree before edits. `TextTransformComponents` already composes case, full-width, and full-size-kana while preserving the legacy public enum projection; lowercase/full-size-kana uses the shared path. The 16 MiB identity fallback is deterministic and has a bounded saturating fallback counter. Final-sigma scanning crosses adjacent DOM text resources with bounded context and tests hidden/out-of-flow, block/flex, break, and replaced-inline cases. Collapsed-gap adjacency uses numeric float equality, with signed-zero equality and one-ULP distinction tests. Focus and deferred-input queues are already extracted to testable production modules. The remaining `InteractiveDemo` code sequences worker submissions and results, so no further extraction was justified.

### Verification performed

- On `3874df1`, formatting passed; `owner_focus::tests` passed 6/6; the exact `demo::tests::pointer_focus_waits_for_transition_result_before_replaying_input` command passed 1/1; strict `acro-platform-macos` Clippy passed. This is one direct execution of the intermittent focus replay test in this batch.
- On `fb9d7b3`, the final transformed filter passed 3/3, the exact ligature test passed 1/1, the Turkic filter passed 6/6, the complete `acro-layout --lib` suite passed 339/339, and strict package Clippy passed. The intermediate three Turkic failures occurred only during the corrected overbroad draft and are retained here as actual results.
- The docs-only commits passed `git diff --check`; no tests were rerun for those docs-only changes.
- Final local gate command: `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh`. It exited 0. The no-hosted-CI guard, `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo test --workspace`, `cargo test --workspace --examples`, and `cargo clippy --workspace --all-targets -- -D warnings` passed. The example run included `interactive_demo` 304/304 (the second focus replay execution in this batch) and `native_render` 2/2. The gate also passed `acro-layout` 339/339 and workspace doc-tests.
- No benchmark was run; no performance claim is made. No current-source native GUI acceptance was obtained. Physical pointer/keyboard, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and full CSS/ES2026 conformance remain unverified.

### Handover and next target

Immediately before replacing the active plan, it was copied byte-for-byte to [the pre-reconciliation snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-static-review-reconciliation.md); `cmp` passed and both SHA-256 digests were `8a1bb917d4992b5fd5bafd2e227db2f1809a4838c9f1e905c173787ab72330a9`. The current concise plan is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md). Its changed files and links must receive exact-SHA review before any further commit.

The readiness goal remains active. The next bounded code target is general cross-text-node opportunities for inherited `word-break`, which the roadmap still marks open. First inspect `docs/roadmap/00-roadmap.md`, `docs/evidence/word-break-keep-all.md`, and `crates/acro-layout/src/lib.rs`, then establish a deterministic regression and run the `acro-layout word_break` baseline. Preserve crosswalk/source semantics, shaping-cluster atomicity, bounded queues/resources, and public API compatibility. Keep `.github/workflows/` absent; do not push or open a PR without authorization. At the pre-handover check, the branch had no upstream and a read-only repository-scoped GitHub search found no PR for this branch. The most recent CUA attach attempt remains the exact 120-second timeout above; retry native acceptance only when a current-source preview can be bound.

## Handover review correction — 2026-11-06

GPT-6 Luna High reviewed exact commit `4e4e8ebfa4f73bbcb0d002856f5836e1e64fa29d` and rejected two metadata statements in `NEXT_AGENT_PLAN.md`: it called the docs-only `8e4af93` the latest implementation commit, and described the CUA-listed process as “the current preview,” which could imply its source revision matched the branch. The source-change record now identifies `fb9d7b3` as the latest code-changing commit in this batch and labels later commits as documentation-only. The native-acceptance status now says that CUA listed a running process but did not establish its source revision. The review found the ten dispositions otherwise consistent with the target tree, confirmed the prior-plan snapshot byte-for-byte, verified active links, and confirmed that protected user files remained untouched. This follow-up is limited to the two wording corrections and this audit record.

## Detached radio normalization review continuation — 2026-11-06

The ten third-party static-review items were reconciled against the committed tree before this follow-up. Items 1–9 already had code, tests, or a documented disposition: `OwnerFocusQueue` and deferred-input queues cover mixed focus producers, saturation and stale results; transformed shaped-range failures use the original-source fallback with malformed and ligature-shaped tests; `TextTransformComponents` composes case and width/kana flags while keeping the public compatibility enum; the deterministic 16 MiB identity fallback exposes a bounded saturating counter; final-sigma context crosses adjacent inline text resources with a documented replaced-atomic boundary; collapsed-gap merging uses numeric equality with signed-zero and one-ULP tests; the focus-replay regression has a committed synchronization fix; handover snapshots and the archive ledger preserve history; and queue storage/tests are extracted to `owner_focus.rs` and `deferred_input.rs`. The current-source native GUI item remains environment-limited as recorded below. These checks make no performance claim; no benchmark was run.

The intervening same-document `Node.appendChild()` reparenting work received two exact-SHA review corrections before acceptance:

- `78c399303fbaaae46a1fa377f1fdfe0b52cf6441` — `dom: move attached nodes on appendChild`. GPT-6 Luna High rejected the commit with one P2: checked radios with distinct explicit connected form owners can become one disconnected nearest-form group when their subtree moves to a detached tree, but the connected-only index rebuild omits that normalization.
- `3813fb322a8487f30e3d7e364026cc2381d0d6ed` — `dom: normalize detached radio groups after moves`. GPT-6 Luna High rejected the correction with one P2: resolving each checked radio through `radio_group_key()` repeated parent/form-owner scans and allocated a name per candidate, producing O(R×D) work on deep trees.
- `6bada51c0b8b9f18e3455faeb058d57f275c774c` — `dom: bound detached radio normalization`. GPT-6 Luna High accepted this exact commit with no findings. It carries nearest-form context through iterative preorder walks, inventories checked destination groups before moved-subtree radios, and stores an owned group name only for a previously unseen scope/name. Regression coverage proves distinct connected form-owner groups merge after detachment and an already-checked destination radio retains precedence. See [appendChild reparenting evidence](../evidence/dom-append-child-reparenting.md).

### Verification and native evidence

- The focused `acro-dom` append filter passed 6/6 after the iterative correction. Final gate: `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0. Workspace all-target checking, workspace tests and doc-tests, example tests, formatting, no-hosted-CI guard, and strict workspace Clippy passed; `interactive_demo` passed 304/304 and `native_render` 2/2. No benchmark or allocator profile was run.
- The actual `pointer_focus_waits_for_transition_result_before_replaying_input` executions in this appendChild review batch were the `interactive_demo` runs in the full gates for `78c3993`, `3813fb3`, and `6bada51`. Each suite passed 304/304, so the focus test passed three times. There was no standalone focus-test rerun in this batch; earlier stress, intermittent failures, and their synchronization fix remain recorded in the preceding archive sections.
- `./scripts/package-preview-macos.sh` exited 0 from `6bada51c0b8b9f18e3455faeb058d57f275c774c`; the validated bundle executable SHA-256 was `4aa8490ecf9c02864091da0c43e24cca4797ee78dd5588cad8eed23942f8f477`. CUA listed `Acrolium Preview` as running, but `cua.getApp("dev.acrolium.preview")` timed out after 120 seconds and reset the session. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, and Windows/Linux remain unverified. Full native evidence is in [native accessibility evidence](../evidence/native-accessibility.md).
- No commit was pushed, no PR was opened, and `.github/workflows/` remains absent. The user-owned `.gitignore` modification, untracked `latest_code_20261030a.zip`, and untracked `reference/` were left untouched.

### Handover and continuation

Immediately before replacing the active plan, it was copied byte-for-byte to [the pre-radio-normalization snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-radio-normalization-follow-up.md); `cmp` passed and both SHA-256 values were `0cde3f28542134c5529b3671ce6f522fbc0d3830ca0e8aa819128eb754fdefc3`. The current concise handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

The broader CSS 3.0, ES2026 JavaScript, and interactive-browser readiness goal remains active. Continue with the bounded general cross-text-node `word-break` opportunity target already identified in the roadmap. First re-read [the roadmap](../roadmap/00-roadmap.md), [keep-all evidence](../evidence/word-break-keep-all.md), and `crates/acro-layout/src/lib.rs`; establish a failing deterministic regression and run `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-layout word_break` before implementation. Check the relevant current CSS Text specification language, preserve source ranges and shaping-cluster atomicity, and benchmark before making any performance claim. Keep `.github/workflows/` absent and do not push or open a PR without authorization.

## Normal split-token preflight and current-source CUA retry — 2026-11-06

Commit `c0a28a574575b0227ca87080efd82f000f36bbf9` (`layout: preflight split normal-wrap tokens`) corrected the P2 from exact-SHA review of `a718abbe8f95b97d92ed56a47867f614548e38bf`. The review demonstrated that a prefixed joined word moved to the next line while the first split inline fragment stayed behind. The new width-24 joined/split regression reproduced the difference before the fix and now passes. GPT-6 Luna High reviewed c0a28a57 exactly and found no actionable findings.

### Verification and rerun record

- Before the feature, `cargo +1.95.0 test --locked -p acro-layout word_break` passed 7/7. The regression then failed before implementation with joined `a` at y=0 and `cdef` at y=16, while split `cdef` stayed at y=0.
- The first corrected test command included `--exact` without the module prefix and ran 0 tests. The corrected filter passed 1/1. Focused word-break tests passed 10/10, overflow-wrap 2/2, grapheme 11/11, and the CSS line-break iterator test 1/1.
- In the preceding `a718abbe` batch, two early CJK attempts failed because the split fixture omitted its initial `本`; the fixture was corrected and the focused CJK regression passed. This was a test-fixture error, not a product failure.
- The first captured full local-gate run passed workspace tests/doc-tests, `interactive_demo` 304/304 and `native_render` 2/2, then failed strict Clippy on the 16-argument lookahead helper. Grouping related inputs into `NormalWordLookahead` fixed the lint; focused strict layout Clippy passed.
- One initial gate invocation yielded without retaining its final exit status; a later command observed its Cargo build lock. Its result is unknown and is not counted as a pass. The subsequent captured full gate exited 0: formatting, workspace all-target check, workspace tests/doc-tests, example tests and strict workspace Clippy passed; `acro-layout` passed 344/344, `interactive_demo` 304/304 and `native_render` 2/2.
- The `a718abbe` full local gate before this correction also passed `interactive_demo` 304/304. During the c0a28a57 correction batch, the named focus-replay test passed in both full `interactive_demo` suites (304/304 each) and in one explicit filtered run (1/1). The earlier three appendChild suite runs are recorded above. This record distinguishes actual executions from expected failures and zero-test filters.
- Seven-sample/24-layout `inline_formatting` benchmark invocations measured `cross-node-word-break-normal` at 408.449 and 411.901 µs/layout before the ASCII fast path, then 350.826 after it. The prior narrowed-tracking measurement was 332.982; the current mixed-inline, keep-all and break-all measurements were 932.710, 396.095 and 216.152 µs/layout. These synthetic readings have no allocation/RSS profile and support no performance claim.

### Native acceptance and handover

`./scripts/package-preview-macos.sh` exited 0 at c0a28a57. The validated `dev.acrolium.preview` executable SHA-256 was `6d2c9ab2aa0ae9b9dbf46c32dddef1b332ed5cb34af955e1c406d99d14a5aa68`. `cua.getState()` listed the app as running, but `cua.getApp("dev.acrolium.preview")` timed out after 60 seconds and reset the session. No source-bound window, screenshot, accessibility tree, pointer action or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux and native accessibility latency remain unverified.

The active handover immediately before replacement is preserved byte-for-byte in [the pre-token-preflight snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-normal-token-preflight.md), SHA-256 `c041b3371402b12bf27e5cc9e76982a50dd3a1f441cecc10dd8726cf352db923`. The new concise handover identifies c0a28a57 as the accepted source head and keeps the broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal active. The current `word-break:normal` lookahead deliberately abstains outside matching styles and its 64-node/512-byte bounds; over-cap split-token behavior remains a possible next bounded target.

## Normal-wrap preflight extension and third-party review reconciliation — 2026-11-07

Current code head: `f6cfd988bd2c163e439152ad3765ed9ab3e19ddc` (`layout: align normal wrap boundary context cap`), exact-SHA reviewed by GPT-6 Luna High against `e5b009018ecfb833ad733fc6e2f908738d4276b5` with no findings.

The normal-wrap preflight work proceeded in reviewable commits:

- `3d9dec0465a4d0dd6521eb1ebcaf9be3bb37065a` was rejected with two P2 findings: a future-text scan could run past the byte cap, and partial shaped-prefix width was not a sound lower bound.
- `93ad9b2cde0e494b3d73ade84efefbdd12117a6f` fixed those issues. Exact review found undercounted source bytes after normalization and an inaccurate aggregate ancestor-walk bound.
- `c7d6c46f2b2835fae27a7d6adc2c4bba6d4d3862` counted raw source bytes and shared the 64-step ancestor budget. Exact review found no source issue. Its first full gate passed tests and examples, then strict Clippy failed on `op_ref`; the corrected full gate passed.
- `e5b009018ecfb833ad733fc6e2f908738d4276b5` raised the normal-only source lookahead bound to 1,024 bytes and added a 520-byte split-token case. Exact review found that the regression compared only one character's y position, while the evidence claimed complete geometry equality.
- `f6cfd988bd2c163e439152ad3765ed9ab3e19ddc` expanded the regression to compare all visible characters' normalized x/y positions. That comparison exposed the separate 512-byte boundary-query cap, which placed the remaining split fragment one line too far. The normal boundary query now uses the same 1,024-byte bound as preflight. The geometry regression and boundary-cap test pass.

At the start of this batch, the active handover was copied byte-for-byte to [the pre-follow-up snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-normal-wrap-boundary-follow-up.md). `cmp` passed; both SHA-256 digests are `aa7cd28a435babfbd88808ecc2bb96fdce9f58b860f5c18da656dc9776328584`.

### Third-party static-review findings checked against current HEAD

Findings 1–9 already have committed code, deterministic coverage, or a documented scope disposition; no new code change for them was justified by this inspection:

1. `OwnerFocusQueue` uses bounded FIFO transition storage and deferred input queues. Mixed producer ordering, saturation, stale results, failed submission retention, and window deactivation while a pointer transition is active are covered in `crates/acro-platform-macos/src/owner_focus.rs`. The former single `pending_tab_focus_transition` slot is absent.
2. `merge_case_expansion_clusters` returns an original-source fallback signal for empty nonempty-source metrics, mid-character and out-of-range mappings. Malformed and ligature-shaped ranges are covered in `crates/acro-layout/src/lib.rs`; caller fallback is separate from whole-layout failure.
3. `TextTransformComponents` composes case, full-width, and full-size-kana flags while preserving the legacy `TextTransform` projection. The shared transform path and lowercase/full-size-kana coverage are present in `crates/acro-style/src/lib.rs`, `crates/acro-text/src/lib.rs`, and layout/engine tests.
4. The 16 MiB rendered-byte cap uses deterministic identity fallback and a bounded saturating `transform_budget_fallback_count`; the policy and tests are in `docs/evidence/css-text-transform.md` and `crates/acro-text/src/lib.rs`.
5. Final_Sigma context crosses adjacent visible inline DOM text resources with bounded traversal/context storage. Regressions cover case-ignorable and non-lowercase neighbors, hidden/out-of-flow descendants, block/flex/break boundaries, and both sides of `<img>`/`<input>`. The replaced atomic-inline reset is explicitly documented as Acrolium's narrow boundary, not a CSS Text requirement.
6. Collapsed-gap adjacency uses numeric `f32` equality (`left == right`), which equates signed zero and distinguishes adjacent representable positions. `collapsed_gap_merge_preserves_a_one_ulp_inline_edge` covers the one-ULP boundary.
7. The pointer-focus replay test waits for the worker transition result before deferred input resumes. Every actual run in this normal-preflight batch was:
   - after `3d9dec0`: one `interactive_demo` full-suite pass (304/304);
   - during exact review of `93ad9b2`: one focused pass (1/1);
   - after `93ad9b`: one `interactive_demo` full-suite pass (304/304);
   - first full gate after `c7d6c`: one suite pass before strict Clippy failed on `op_ref`;
   - corrected full gate after `c7d6c`: one suite pass (304/304);
   - one explicit focused pass (1/1);
   - after `e5b0090`: one suite pass (304/304);
   - after `f6cfd98`: one suite pass (304/304).
   All eight executions passed. The failed c7d6 Clippy stage is recorded separately; the test itself passed. Earlier intermittent failures and prior-batch runs remain in the preceding archive entries.
8. Superseded handovers have byte-for-byte snapshots and the archive ledger; stale active links were replaced in the new concise handover.
9. Focus transition and deferred-input FIFO storage plus unit tests are in production modules `owner_focus.rs` and `deferred_input.rs`. `interactive_demo.rs` retains application-level event/result orchestration, not another copy of the queue implementation.
10. The f6 preview package built and validated, but CUA could not attach; exact package and attach evidence is in [native accessibility evidence](../evidence/native-accessibility.md). No current-source native pointer, keyboard, screenshot, or accessibility acceptance is claimed. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux, and accessibility performance remain unverified.

### Verification and benchmark record

- Focused tests passed for `word_break_normal_520_byte_split_token_matches_joined_geometry`, `inline_text_boundary_query_abstains_when_context_is_truncated_or_over_cap`, the six `word_break_normal_` cases, and the shared inline-ancestor budget case.
- `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 at f6. Workspace all-target checking, workspace tests and doc-tests, examples, formatting, no-hosted-CI guard, and strict workspace Clippy passed. `interactive_demo` passed 304/304 and `native_render` 2/2.
- A seven-sample/24-layout `inline_formatting` benchmark after the shared 1,024-byte boundary cap measured `cross-node-word-break-normal-520-byte-token` at 651.638 µs/layout; normal, mixed-inline, keep-all, and break-all were 370.239, 948.324, 396.559, and 217.519 µs/layout. The preceding pre-boundary-cap 520-byte reading was 756.145 µs/layout. These are synthetic after-state readings without a matched baseline or allocation/RSS profile and support no performance claim.
- The e5 package executable SHA-256 was `90fa6735b5d91a97fa668031e14afcd4db07caa93c323da36185ed68b60e75d2`. CUA listed the app as running; bundle-ID attachment timed out after 60 seconds, and display-name lookup returned `Invalid app`.
- The f6 package executable SHA-256 was `45efbdbe6d424af8b80bf4b6fb7ec7b9986c07e3f8cf53232f8b983eb01ec784`. CUA listed the app as running; bundle-ID attachment timed out after 65 seconds and reset the kernel. `cua.computer.launch_app` was unavailable. No f6 screenshot, accessibility tree, or interaction was obtained.
- `.gitignore`, `latest_code_20261030a.zip`, and `reference/` were left untouched. `.github/workflows/` remains absent. Nothing was pushed and no PR was opened.

The broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness goal remains active. Next bounded target: characterize joined-versus-split `word-break:normal` geometry at and beyond the shared 1,024-byte abstention limit. Establish deterministic cases before behavior changes, consult the current CSS Text boundary rules, preserve resource/source ranges and shaped-cluster atomicity, and keep lookahead CPU/memory explicitly bounded. No readiness completion claim is supported.

## 2 KiB normal-wrap context and exact-SHA review correction — 2026-11-07

Source commit `e1d8d731e746b80b813a485cf5f10c169164faaf` (`layout: extend bounded normal-wrap context`) raised the compatible `word-break:normal` preflight and boundary-query limits together from 1,024 to 2,048 UTF-8 source bytes. The bounds remain 64 candidate nodes and 64 cumulative inline-ancestor steps, and lookahead abstains before measuring a partial future token beyond the source-byte budget. The joined/split geometry regression now compares every visible character at 520 and 1,948 bytes.

GPT-6 Luna High reviewed the exact e1 SHA. It reported no source-code issue and one P3 evidence wording error: the exact-cap case accepts 2,048 bytes, so it must not be grouped with over-cap abstention. This documentation follow-up separates the inclusive cap result from ASCII and multibyte over-cap abstention. The reviewer independently ran `CARGO_NET_OFFLINE=true cargo +1.95.0 test --locked -p acro-layout word_break`; all 13 matching tests passed. That command did not execute the pointer-focus replay test.

Test-first evidence for this source change: the new 1,124-byte split-token geometry case failed before the implementation change, with joined text placing the token's first character at `(0, 16)` and split text at `(16, 0)`. After the fix, joined/split geometry passes for both 520- and 1,948-byte tokens. The exact 2,048-byte ASCII boundary query returns `Some(false)`; over-cap ASCII and CJK contexts return `None`. Focused normal-word-break tests passed 6/6 and the exact source-byte-boundary test passed 1/1.

The full local gate `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 at e1. Workspace checks, tests and doc-tests, examples, formatting, no-hosted-CI guard and strict Clippy passed; `interactive_demo` passed 304/304 and `native_render` 2/2. The named `pointer_focus_waits_for_transition_result_before_replaying_input` test ran once in that `interactive_demo` suite and passed. This is the only actual pointer-focus execution in the e1 batch; the reviewer-run `word_break` selection did not include it.

The 1,948-byte workload benchmark measured 2,537.611 µs/layout under the 1,024-byte cap and 2,304.291 µs/layout after the 2,048-byte change. The same seven-sample/24-layout runs measured normal at 368.215/360.480, mixed-inline at 941.939/946.654, 520-byte tokens at 652.397/649.309, keep-all at 407.279/399.774, and break-all at 215.206/212.607 µs/layout. These synthetic timings have no allocation/RSS profile and support no performance claim. Full table and scope are in [word-break evidence](../evidence/word-break-keep-all.md).

The e1 preview package built successfully and validated with executable SHA-256 `a68108be0e3685bb94bb910f1f064f853e3e7f54ce6a788ce06a227f2d8ce2a9`. CUA listed the preview as running, but attachment timed out after 65 seconds and reset the kernel. No source-bound window, screenshot, accessibility tree, pointer action or keyboard action was obtained. This attempt is recorded in [native accessibility evidence](../evidence/native-accessibility.md).

The complete handover immediately before this follow-up is preserved byte-for-byte in [the pre-2-KiB documentation-correction snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-2k-normal-wrap-follow-up.md), SHA-256 `d04da8e57f248004aa52404490902635c676c756baf01d175f4be190411dfadd`. `.gitignore`, `latest_code_20261030a.zip` and `reference/` remain user-owned and untouched; `.github/workflows/` remains absent. Nothing was pushed and no PR was opened.

This work closes the 2,048-byte normal-wrap target but does not complete the broader CSS 3.0, ES2026 JavaScript or user-interactivity readiness goal. Future work must establish a separate bounded target and evidence before changing behavior; the 2,048-byte compatible-context cap is not a general cross-node conformance claim.

## Long ASCII normal-wrap continuation and exact-SHA review — 2026-11-07

The source baseline was `4a529e4fadc3be5318d376d3b0dc07698088fd68`, the documentation correction after e1. Exact-SHA GPT-6 Luna High review of 4a529e4 found no issues. At this baseline, a new 2,049-byte joined/split `word-break:normal` geometry regression failed: joined text placed the first `c` at `(0, 16)`, while the split form placed it at `(16, 0)`. The existing general-context cap correctly abstained from partial lookahead, but that left the split first fragment on the previous line.

Source commit `f3e9fb8194f0c540b92488b310e783ad5a02dad3` (`layout: preserve long ASCII normal-wrap words`) adds a separate same-style ASCII alphanumeric path. It sums measured continuation widths per text resource with bounds of 16 MiB, 64 candidate nodes and 64 cumulative inline-ancestor steps, and keeps only the previous ASCII byte in the reusable line-break probe. The general and non-ASCII lookahead and boundary query remain at 2,048 bytes. Adjacent ASCII alphanumeric boundaries use a direct no-break result. The test checks all 1,296 ASCII letter/digit pairs against the pinned line-break engine.

GPT-6 Luna High reviewed the exact f3e9 SHA and found no actionable issues. The reviewer noted that fixed additive measurement does not establish cross-resource shaping behavior; the source evidence continues to make no system-shaping-quality claim. The reviewer did not run tests.

Verification on f3e9: the 2,049-byte joined/split geometry regression passed after its baseline failure; the `word_break` selection passed 13/13, the over-cap/boundary query test passed 1/1, the ASCII pair test passed 1/1, and the full `acro-layout` suite passed 349/349. Formatting and `git diff --check` passed. The full `check-local.sh` run completed workspace checks, workspace unit tests/doc-tests, examples and its final strict-Clippy stage without reported failures; the tool session did not surface the script's exit status. An explicit `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings` rerun exited 0. Example suites passed `interactive_demo` 304/304 and `native_render` 2/2. The test `pointer_focus_waits_for_transition_result_before_replaying_input` ran once in this f3e9 `interactive_demo` suite and passed. The exact-SHA reviewer did not run it.

The seven-sample/24-layout `inline_formatting` benchmark measured twelve 2,049-byte split ASCII tokens (24,985 source bytes, 36 fragments) at 2,700.328 µs/layout before and 2,228.711 after the ASCII path. Same-run controls for before/after were: 1,948-byte tokens 2,326.552/2,119.944; normal 364.289/350.314; mixed-inline 937.180/936.855; 520-byte tokens 649.446/600.637; keep-all 397.555/404.088; break-all 216.112/213.286 µs/layout. The synthetic timings have no allocator/RSS profile and support no performance claim. Full detail is in [word-break evidence](../evidence/word-break-keep-all.md).

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` succeeded on f3e9 and validated bundle ID `dev.acrolium.preview`; executable SHA-256 was `0a2f58e8acda2b158197f26da2757ffae52c5c7247523d78f27be6188b15e8b5`. CUA inventory listed the app as running. Both `cua.getApp("dev.acrolium.preview")` and direct package-path attachment timed out after 70 seconds and reset the CUA kernel. No source-bound window, screenshot, accessibility tree, pointer action or keyboard action was obtained. Native acceptance remains unavailable through this bridge; exact details are in [native accessibility evidence](../evidence/native-accessibility.md).

The handover immediately before this follow-up is preserved byte-for-byte in [the pre-ASCII-word handover snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-ascii-word-preflight-handover.md), SHA-256 `808a438082ad069ce41de4162483d501b6dc2e392f6e8be75206ff2aabc3d1d1`. `.gitignore`, `latest_code_20261030a.zip` and `reference/` remain user-owned and untouched; `.github/workflows/` remains absent. Nothing was pushed and no PR was opened.

The 2,049-byte same-style ASCII case is fixed, but arbitrary cross-resource shaping remains unverified. Next bounded target: add a deterministic shaped-measurer joined/split case around an ASCII ligature or cluster boundary, then preserve cluster atomicity or explicitly retain the narrower no-shaping claim. Do not broaden the lookahead to mixed/non-ASCII context without a source-range and shaping proof. The broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal remains active.

## Cross-resource ligature scope probe and exact-SHA reviews — 2026-11-07

The exact-SHA GPT-6 Luna High review of `066364b185e32f4a33562582ff57ec2eddc0b009` (`docs: record bounded ASCII wrap follow-up`) found no actionable issues. It preserved the f3e9 handover and the 70-second CUA attachment results; the full review is source-only.

Commit `7fe202cde5980553a5e034b8e986f2b7d7a5853e` (`layout: pin cross-resource ligature limit`) adds `word_break_normal_does_not_claim_cross_resource_ligature_geometry` plus test/evidence documentation. A synthetic shaper gives joined `fix` a 16-pixel advance with an `fi` cluster. At 32-pixel content width, joined `a fix` stays on the first line. Split `f` and `ix` resources are independently measured at 8 and 16 pixels and begin on the next line; they have no shaped-text handles. This confirms the current per-DOM-text-resource shaping boundary and does not claim CSS Text conformance or system-shaping quality. No production behavior changed.

The first focused test attempt selected the text node's first fragment rather than the `fix` fragment and failed its fixture lookup. The second used absolute page Y values and exposed the following block's offset instead of block-relative geometry. After selecting the exact source ranges and normalizing coordinates per block, the focused test passed. The assertions were then strengthened to check widths and cluster ranges; the final focused run passed. The final exact-commit `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-layout` exited 0 with 350 passed, 0 failed and successful doc-tests (0 tests). `cargo +1.95.0 fmt --all -- --check` and `git diff --check` passed. An earlier full-suite invocation did not surface its process exit; the explicit final invocation returned success.

GPT-6 Luna High reviewed exact commit `7fe202cde5980553a5e034b8e986f2b7d7a5853e` and found no actionable issues. The reviewer verified that the synthetic test establishes the stated limitation and did not run tests or modify files. No benchmark was run and no performance claim is made. `pointer_focus_waits_for_transition_result_before_replaying_input` ran once and passed in the f3e9 `interactive_demo` suite; it was not rerun during this continuation, and the 7fe layout-only test suite does not include it.

The handover immediately before this follow-up is preserved byte-for-byte in [the pre-shaping-scope snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-cross-resource-ligature-scope.md), SHA-256 `93fa3063032e8f90acbd91257a560b58d8d4630d34e27e5b3635da714ba06749`. `.gitignore`, `latest_code_20261030a.zip` and `reference/` remain user-owned; `.github/workflows/` remains absent. Nothing was pushed and no PR was opened.

Cross-resource ligature shaping remains unsupported. The next bounded target is to design and prototype shaping across adjacent style-compatible resources while preserving per-node UTF-8 ranges, caret/selection mapping, paint ownership and cluster atomicity. Inspect `TextMeasurer::shape_styled`, `ShapedText`/`TextResources` and existing source-range interaction tests first. Establish a failing joined/split ligature case before proposing an API, and keep traversal/source bounds explicit. The broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal remains active.

## Handover stop-reason correction — 2026-11-07

The exact-SHA GPT-6 Luna High review of `b1062fc697d09c1788b643fe21f7e3cbe1ccab99` found one actionable handover gap: the next target was stated, but the reason this bounded work stopped was not. The reviewer found the shaping test, evidence, snapshot hash and links accurate; no source or evidence correction was required. This documentation follow-up adds an explicit stop reason and clarifies that the broader readiness goal remains active.

The handover before this correction is preserved byte-for-byte in [the pre-stop-reason snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-stop-reason-correction.md), SHA-256 `b4aa03e1b95bfb6d2bf46e3641ef756a7941cf5a380b0ed158066e123ebd9ae5`. No source code or tests changed in this correction; no test or benchmark was run. `.github/workflows/` remains absent and no push or PR occurred.
