# Next Agent Plan — CSS, ES2026 JavaScript, and User Interactivity

Date: 2026-10-23

## Current repository state

- Repository: `acolium/acolium-dev`.
- Branch: `codex/product-readiness-css-js-2026-10-23`, based on merged `main` at `774aab3`.
- The aggregate document-budget commit `86b9abaa3ce4791924aa264b3f0c376893ad5e52` was reviewed by GPT-6 Luna High with no actionable findings. The trusted-fixture binding commit `cc422b298f7bc9e0608f98a7a69fe7f51d29e946` received a P2 review finding because same-node wrappers lacked object identity. Commit `b02f0e2` corrected this with generation-scoped weak wrapper caching and identity tests; a fresh GPT-6 Luna High review found no actionable findings before this queue work began. `e62eba27b227ca83bc7dafd0fd5d4472afe42583` added the bounded generation-scoped task queue and was reviewed by a fresh GPT-6 Luna High agent with no actionable findings. `9fbc3a81d98373467c49764c69884fc87d484b30` added bounded task checkpoints; its fresh GPT-6 Luna High review found no actionable findings and confirmed the checkpoint/job bounds, retirement and handover claims. The initial snapshot implementation `a536dd864a100f24c80be474a8e9604fa54e8925` received a P2 review finding because concurrent captures could clone full documents in parallel. `978d6282bc0ac99b216215020a2180ccd945f4bc` added a per-mailbox in-flight reservation; a fresh GPT-6 Luna High review found no actionable findings. Documentation commit `030bd40` records that finding and correction; a fresh GPT-6 Luna High review against `978d628` found no actionable findings, and `git diff --check 978d628 030bd40` passed. Reviewers performed source reviews and diff checks only, not tests.
- The plan commit `5c2fe8c` received a fresh GPT-6 Luna High review that found a P2 wording issue: the worker acceptance could imply that a consumer observes every revision, despite latest-only coalescing. This correction states that intermediate revisions may be coalesced and the latest stable revision is the observable guarantee. `git diff --check 030bd40 5c2fe8c` passed; no tests were run.
- Correction commit `8de9dbf` was reviewed by a fresh GPT-6 Luna High agent with no actionable findings. It confirmed the worker plan matches the mailbox's latest-only behavior; `git diff --check 5c2fe8c 8de9dbf` passed, and no tests were run.
- The current stylesheet-media work is committed as `9b13367` (`style: apply embedded media attributes`), following `8bad520` (`style: reject empty media groups`) and `61d3594` (`style: support viewport media groups`). `8bad520` received a fresh GPT-6 Luna High review with no actionable findings. The fresh review of `9b13367` found no behavior defects and one stale API-doc sentence. Commit `1099abc` corrected that sentence; its fresh review found that the API docs still claimed positive `print` queries match, although the viewport models a screen environment. `d447e96` corrects the API contract and synchronized architecture, evidence, roadmap and handover claims; it received a fresh GPT-6 Luna High review with no actionable findings. Earlier commits `5368bf7`, `fd78817`, `9b5d8e8`, `edc3763`, `7ef8ec8` and `67e469c` are recorded below. The first review of `9b5d8e8` found that an unmatched parenthesis at the end of a comma-separated list erased an earlier valid match; `fd78817` fixed this and passed a fresh review. Reviewers performed source reviews only and did not execute tests.
- PR #17 is merged at the base. This branch has no upstream or known PR association. Do not create a PR without explicit human instruction.
- No hosted CI configuration is present. Keep `.github/workflows/` absent.

## Long-term target

Move Acrolium toward a usable browser with growing CSS capability, an ES2026-aligned JavaScript runtime, and reliable mouse, trackpad, keyboard, text/image selection, navigation, and accessible interaction. The project remains far from full standards coverage; each increment must name its supported subset and carry deterministic evidence.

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

**Before/after:** the task queue, checkpoint runner and latest-only snapshot mailbox were independent scheduler primitives. `PageWorker` now composes them on a 2 MiB owner thread with a 64-record fixed queue ingress, non-blocking admission, adjacent pointer-move coalescing, a one-slot wake notification and a latest-only versioned mailbox. The initial document revision seeds the mailbox so a no-op first input does not publish a redundant full clone. Checkpoint-limited runtime retirement preserves and publishes the last document snapshot when it fits. No native event, page listener, renderer or scene integration was added.

**Invariants:** `ScriptRuntime` and handles stay on the worker thread; the trusted host dispatch callback must return promptly and cannot perform network/UI round trips; each task completes or retires before another dispatch; microtasks remain bounded to 256 jobs per slice and 4,096 per task; ingress holds at most 64 queued tasks; snapshots publish only after checkpoints and may coalesce intermediate revisions; caller submission does not wait on worker execution; shutdown rejects later submissions and discards queued/unpublished work after the current synchronous host callback or pump slice returns; explicit `shutdown` joins, while dropping a worker requests stop and detaches to avoid blocking page teardown; the worker stack is explicitly 2 MiB. A worker thread and runtime limits are not security isolation.

**Verification performed:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed 38 unit tests, 10 navigation URL tests and 12 stylesheet-reference tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the complete workspace suite, strict Clippy, formatting and no-hosted-CI policy check. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` also passed. A fresh commit review will be recorded before stopping. No renderer, native-input or live app evidence is claimed.

**Next bounded target:** add a UI/render-owner snapshot consumer that rejects stale generations/revisions, runs full style/layout/paint with the existing UI-owned text measurer, replaces the retained scene, and synchronizes link/text/image interaction controllers so old selections and pointer targets cannot survive the replacement. Add a deterministic fixture regression that mutates the DOM on the worker, consumes its snapshot, and proves changed display/hit data plus stale-selection cancellation. Preserve UI ownership of the measurer, renderer and scene; do not claim incremental rendering, native input integration, external-page script safety, full CSS, or ES2026 conformance.

**UI consumer invariants and acceptance:** render on the native/UI owner with its current measurer; only apply an update if its generation/revision still matches the active page; after replacement synchronize all interaction controllers before processing another input; discard old selection, hover and focus geometry. Tests must prove changed render/hit data after a worker DOM mutation and that old selection cannot survive a scene replacement. Keep the whole style/layout/paint rebuild explicit and do not claim incremental rendering. Verify the platform-neutral integration and existing macOS demo tests; native input remains separately unverified until a functioning GUI automation session is available.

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

**Invariants:** scroll stays within the current document extent, leaves the layout/scene generation unchanged, refreshes scroll-dependent hover and selection overlays, and does not change pointer or caret semantics. Native key delivery remains unverified until a real window interaction is observed.

**Not verified:** the app inventory reports two Acrolium applications with the same bundle ID. The path-qualified CUA lookup for `AcroliumInteractiveDemo.app` timed out after 30 seconds, and display-name lookup was rejected; no native keyboard or pointer event was observed. Do not infer input success or failure from those bridge errors. Windows/Linux remain unverified.

## Deferred Stage 0 acceptance — observe native input when a usable UI path is available

The source trace now exposes the relevant native-to-scene/controller state, but the core user report of click and text-selection failure is unresolved because no physical input was observed. Keep Stage 0 open; do not describe the diagnostic commits as a native fix or acceptance pass.

**Deferred acceptance action:** after completing the `@media` target in the current handover, launch the current demo with `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions` from a functioning macOS GUI session. Exercise primary press/release, touchpad tap, click-versus-drag, text and image selection/copy, wheel and PageUp/PageDown scrolling, blur/refocus, and display-scale change. Compare the printed raw/logical point, topmost hit, controller outcome, overlay revision and rebuild counters with deterministic replay. If a reproducible mismatch appears, change only its owning adapter/controller contract and add a CPU regression before retesting the same native gesture. If no GUI automation path is available, leave native acceptance unresolved and continue with the next target recorded in the handover; do not substitute overflow clipping for this acceptance work. Keep native input acceptance open and do not infer gesture behavior from CPU replay.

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

The broader browser baseline remains a fixture-only two-route macOS demo plus `acro-browser::NavigationController` with bounded per-tab history, owner-scoped navigation tokens and Back/Forward/Reload/Stop state (no Stop UI). CSS support is limited to embedded, inline and caller-supplied linked text with partial selectors, cascade and layout. `acro-browser` discovers bounded direct-head linked stylesheet candidates and resolves them under its HTTPS/base policy; `acro-style`/`acro-engine` apply caller-supplied linked source text at its DOM tree position and evaluate a bounded screen-environment media subset (`all`/`screen`, `not`/`only`, width/height pixel boundaries and orientation); positive `print` queries do not match. Embedded `<style media>` is part of the current bounded slice; its validation and verification are recorded below. There is no fetch or response decoder; MIME is checked only for already-completed response records, and alternate sheet selection is not represented. A trusted-fixture, synchronous, primitive-only `acro-script` runtime now exists, but there is no page JavaScript execution, DOM scripting, complete CSS layout, or general website compatibility. No Test262 report or public page-job pump exists. The history bound is an entry-count cap, not a cap on `Location` byte length. `acro-profile` ledger estimates category capacities but does not own tabs or reclaim memory.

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

## Next bounded target — resumable owner-thread JavaScript job pump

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

## Current bounded work — run one browser task and its microtask checkpoint

**Target and scope:** `acro-browser::PageTaskRunner` consumes the generation-scoped task queue, invokes one caller-supplied synchronous handler, and pumps that task's pending JavaScript jobs in slices capped at 256. Later tasks cannot overtake a pending checkpoint. A checkpoint retires its runtime when QuickJS reports an actual thrown job or interruption, or when 4,096 attempted jobs leave pending work. Retiring extracts the `Document` so it stays available for static rendering. `ScriptRuntime::take_document` invalidates prior handles. The queue now has explicit retirement that clears and rejects later work. No worker, native events, page listeners, timers, parser-discovered scripts, UI snapshots or renderer invalidation are included.

**Invariants and evidence:** the queue and checkpoint bookkeeping use fixed-capacity storage; the engine retains its existing allocator/stack/interrupt limits. Stale navigation generations discard queued and in-flight work and preserve the document. Deterministic tests cover task/checkpoint order, 256-job resumption, 4,096-job retirement, interrupt retirement, document extraction, stale task rejection, and promise rejection recovery. Promise callback throws become rejections and are not surfaced as `JobException` by QuickJS's pending-job pump; the standalone `acro-script` tests cover a true thrown engine job.

**Verification:** targeted Rust 1.87 locked tests passed: 25 `acro-script` tests, 25 `acro-browser` unit tests, 10 navigation URL integration tests and 12 stylesheet integration tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` passed on the final diff. The implementation's fresh GPT-6 Luna High review is pending; record its commit hash and result here before beginning the next commit.

**Known risks and limits:** `PageTaskRunner` is an owner-thread scheduler primitive, not an actual dedicated worker or page event system. The caller still owns thread creation, native event translation and handler semantics. No rendering, native input, latency, allocator/RSS, CSS 3.0 or broad ES2026 claim follows from this slice. Keep external-page scripts disabled.

## Next bounded target — versioned document snapshot and render replacement

**Target:** after the runner commit is reviewed, connect a changed document revision to a bounded, generation-tagged snapshot that can replace the UI-owned rendered page without stale updates or interactions.

**Scope:** inspect existing `RenderOutput`, `Document::memory_stats`, snapshot cloning/ownership, demo scene replacement and hit/selection invalidation. Implement one platform-neutral snapshot value with explicit node/attribute/string limits, generation and mutation revision. Retain at most one pending latest snapshot, reject older generations/revisions, and prove unchanged revisions do not enqueue a snapshot. Keep the actual page worker, native input connection, incremental style/layout/paint, parser-discovered scripts and external-page JavaScript out of this slice unless a reviewed contract requires them.

**Invariants:** the `Document` remains authoritative; the UI owns fonts, renderer and `Scene`; no UI-thread JavaScript; stale snapshots cannot replace newer scenes or preserve stale pointer/selection targets; snapshot copying must respect existing document budgets and avoid an unbounded queue. No unsafe engine Rust, hosted CI or PR creation.

**Acceptance:** deterministic tests cover snapshot limits, revision suppression, latest-only coalescing, stale generation/revision rejection and document immutability. Where current renderer contracts permit, verify one changed snapshot rebuilds complete style/layout/paint output and replaces the retained scene; do not claim incremental rendering. Record what cannot be exercised without a platform worker/native input path.

Hosted CI remains prohibited. Do not create or publish a PR without explicit human instruction. Continue recording exact local evidence; do not claim native interaction or broad CSS/ECMAScript coverage without it.
