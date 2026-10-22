# Next Agent Plan — CSS, ES2026 JavaScript, and User Interactivity

Date: 2026-10-23

## Current repository state

- Repository: `acolium/acolium-dev`.
- Branch: `codex/product-readiness-css-js-2026-10-23`, based on merged `main` at `774aab3`.
- Current implementation head before this handover refresh: `fba7f75` (`style: support border-box sizing`), atop `a953d2e` (`docs: correct product readiness handover`). The worktree was clean before this plan update.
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

`CARGO_NET_OFFLINE=true cargo run --locked -p acro-platform-macos --example interactive_demo -- --verify-interactions` built and launched. Startup printed the fixture route, logical pointer target map and initial scene generation. CUA inventory showed the demo process running, but two attempts to attach to its app window timed out at 30 seconds. No pointer, keyboard, drag-selection, clipboard or scroll input was observed. Treat native interaction acceptance as unverified, not failed or passed. CPU replay remains the available deterministic evidence.

## Planned next bounded target — CSS cursor and native affordance

Implement inherited CSS cursor selection for `auto`, `default`, `pointer` and `text` end to end:

- Parse and cascade the four named values as an inherited style property. Apply the existing user-agent link affordance as `cursor:pointer`; allow author and inline declarations to override it.
- Carry the computed cursor through box, text and image fragments into the same reverse paint-order hit-test sequence used for links and selection. The topmost hit item must determine the cursor, including box blockers and scroll transforms.
- Expose the current hit cursor from `LinkInteractionController` and map it through the macOS adapter to default, pointer or text cursors. `auto` uses a text cursor over selectable text and the default cursor over boxes/images.
- Preserve link activation, drag selection, image selection, keyboard focus and scene-generation invalidation.

**Before state:** CSS does not parse `cursor`; style/fragment/hit-region data carries no cursor value; the native adapter exposes only default and link-pointer cursors, and the demo chooses between them from hovered-link state.

**Invariants:** CSS `cursor` is inherited and the initial value is `auto`; the cursor follows the topmost target that would receive a pointer event; scroll and overlay updates do not rebuild layout; preserve all existing link and selection precedence and geometry; no unsafe code or heap work is added to pointer motion.

**Evidence:** baseline at `fba7f75` passed `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style` (40 tests) and `CARGO_NET_OFFLINE=true cargo test --locked -p acro-layout` (80 tests). Add parser/cascade inheritance and override tests, layout-to-paint cursor propagation, topmost scene cursor tests for text/images/box blockers and scroll, controller reset/hover tests, and native cursor mapping tests. Then run `cargo fmt --all`, relevant package tests, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, and `git diff --check`. Run the interactive demo if the macOS window can be observed; the current CUA attach timeout means native cursor delivery may remain unverified.

**Non-goals:** cursor images/URLs, other predefined cursor values, CSS `pointer-events`, changes to click/selection arbitration, Flexbox, JavaScript engine integration, networking, app-shell changes, or a performance claim. First compare current ECMA-262 and maintained engine options before planning a JavaScript runtime commit; never execute untrusted site scripts in the native UI process. Keep the standards-aligned Flexbox foundation as the subsequent layout target after this interaction slice.

**Stop condition for this slice:** computed cursor values survive style, layout, paint and hit testing; topmost auto/pointer/text cursor behavior passes deterministic tests without changing click or selection outcomes; otherwise identify and document the concrete broken ownership boundary before stopping.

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
