# Next Agent Plan — CSS, ES2026 JavaScript, and User Interactivity

Date: 2026-10-23

## Current repository state

- Repository: `acolium/acolium-dev`.
- Branch: `codex/product-readiness-css-js-2026-10-23`, based on merged `main` at `774aab3`.
- Current implementation head before this handover commit: `82ae83e2c8f3a5646e4a0e010f27c4194cde211e` (`layout: support fixed gaps in flex rows`), atop `ada2cfa` (`docs: clarify bounded flex gap values`), `a670ed5` (`docs: hand over flex gap follow-up`), `9b23b63` (`layout: support bounded auto-height flex rows`), `d4d451f` (`docs: hand over flex row follow-up`), `8b97441`, `74c4958`, `f82bd85`, `66c24fa`, `b524eb9`, `a192244` and `fba7f75`. The fresh GPT-6 Luna High reviewer compared `82ae83e` with `ada2cfa` and reported no actionable findings before this handover commit; the reviewer performed a source/documentation review, not test execution.
- PR #17 is merged at the base. This branch has no upstream or known PR association. Do not create a PR without explicit human instruction.
- No hosted CI configuration is present. Keep `.github/workflows/` absent.

## Long-term target

Move Acrolium toward a usable browser with growing CSS capability, an ES2026-aligned JavaScript runtime, and reliable mouse, trackpad, keyboard, text/image selection, navigation, and accessible interaction. The project remains far from full standards coverage; each increment must name its supported subset and carry deterministic evidence.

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

## Planned next bounded target — observe and repair one native input-path defect

Prioritize Stage 0 of the [continuous product work program](#continuous-work-program--prioritize-visible-user-experience): reproduce the reported click/text-selection gap in the running macOS demo, trace the complete path, and fix the first demonstrable defect. Do not broaden CSS or add browser chrome while basic native input behavior is still unverified. The existing app has deterministic event replay, but that cannot substitute for an actual Winit/window interaction.

**Before state and files:** `crates/acro-platform-macos/src/lib.rs` maps Winit focus, cursor, mouse-button, scale and window events into platform events and requests redraws. `crates/acro-platform-macos/examples/interactive_demo.rs` owns the fixture app model, opt-in input diagnostics, scene updates and deterministic gesture replays. `crates/acro-interaction/src/lib.rs` owns controller event handling, and `crates/acro-scene/src/lib.rs` supplies ordered hit targets. Tests cover click, drag, scale, focus loss, selection overlays and copy at the platform-neutral level; prior CUA attachment timed out, so native input acceptance is still unobserved. Re-read these exact handlers and confirm the running app/fixture before changing behavior.

**Ordered work:** (1) build and launch the existing interactive fixture with the user's authorization to run apps; (2) inspect its existing `--verify-interactions` output, then add any missing diagnostics before using it to diagnose behavior. At `crates/acro-platform-macos/src/lib.rs`, retain only the latest raw Winit physical cursor position in a scalar/`Option`, pair it with the converted logical position and scale on pointer moves, and include that same cached sample plus scale on each down/up trace because `MouseInput` carries no coordinates. Mark the sample unavailable until a cursor event has been observed. In verification mode, record the content viewport/inset, topmost scene hit, link/image/text controller outcome, selection-overlay revision, redraw request and scene rebuild count. Stream per-input records to stderr without retaining event history, or impose and test a fixed cap; keep this new trace off in normal mode; (3) exercise primary click, pointer movement, drag-selection, scroll and focus loss/refocus, compare the observations with deterministic replay, and identify one reproducible mismatch; (4) add the smallest platform-neutral regression for the root contract, then repair the macOS adapter or shared controller at the owning boundary; (5) rerun the actual app interaction and all relevant local checks, recording any unavailable observation precisely. If no mismatch can be reproduced, commit only useful opt-in instrumentation/evidence, then move to the next roadmap target without claiming native acceptance.

**Invariants:** no speculative change to gesture thresholds or click-vs-drag classification; preserve logical pointer coordinates across scale/content-inset changes; primary click and drag remain distinct; a visible topmost hit controls activation/selection; focus loss cancels stale gesture/modifier state; overlays and hit geometry match the current scene generation; unchanged pointer movement does not rebuild layout/scene; diagnostics remain opt-in and bounded. Keep unsafe code out of engine crates.

**Evidence:** pointer-move and down/up verification records must expose the raw physical sample, converted logical coordinates and scale; down/up must report the same latest sample used by the adapter. Also expose content viewport/inset, topmost hit, controller outcome, selection-overlay revision, redraw and scene counters. Confirm the new per-input trace is absent in normal mode; existing scalar rebuild summaries may remain. Verify verification mode streams records without retained event history or enforces a measured fixed cap, and ensure counters saturate rather than overflow. Run `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo`, targeted interaction/scene tests, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `cargo fmt --all -- --check` and `git diff --check`. Run `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` if rendering code or fixtures change. For native acceptance, exercise a real primary press/release and touchpad click separately from drag selection, scroll, focus loss/refocus and scale changes; save diagnostics and confirm the app responds. A launch, CPU replay, pixel smoke or automation timeout alone does not prove live interaction.

**Non-goals:** browser shell, URL networking, multiple tabs, external resources, JavaScript runtime selection/execution, broad gesture redesign, or claims of Windows/Linux support. Do not create a PR, publish, merge or add hosted CI.

**Stop condition:** either one observed defect is fixed with a deterministic regression and a successful native reproduction, or the complete event path is instrumented and exercised with no mismatch found. Record which of those outcomes occurred, native platform/hardware/build, checks actually run, remaining unverified gestures and the next bounded roadmap target. Continue the overall goal.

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

The broader browser baseline remains a fixture-only two-route macOS demo plus `acro-browser::NavigationController` with bounded per-tab history, owner-scoped navigation tokens and Back/Forward/Reload/Stop state (no Stop UI). CSS support is limited to embedded and inline rules with partial selectors, cascade and layout; no external linked stylesheets or network loader. **There is no JavaScript execution, DOM scripting, complete CSS layout, or general web-site compatibility.** The history bound is an entry-count cap, not a cap on `Location` byte length. `acro-profile` ledger estimates category capacities but does not own tabs or reclaim memory.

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

## Operating discipline and precise next action

Use safe Rust engine APIs, compact arena identities, explicit generation/invalidation, bounded parser/network/decoder/script work and cancellation, demand-driven frames, platform-neutral layout/paint and narrow native/GPU/FFI interfaces. One coherent concern per commit; check Rust format/Clippy/unit tests/CPU trace and native pixels when actually available. Report precisely what passed at which head, don't call synthetic controller timings process RSS or native input proof. Do not add hosted CI or merge/create PRs without authorization. Sweep README/architecture/roadmap/platform/testing/performance/evidence drift whenever functionality changes.

**Why this PR review stops:** PR #17 is open for the human's final check and merge; no reviewer-side Rust/macOS execution is available. **Immediate next action:** run the exact final PR-head gate, including the strengthened modifier-to-Copy regression; on a functioning macOS GUI session inspect actual pointer/text selection and pixel smoke; then the human merges. For the next *authorized* implementation assignment start from the merged `main`, complete Stage 0, and continue autonomously into the user-facing app, external CSS and safe controlled JavaScript/DOM vertical slice without routine approval exchanges.
