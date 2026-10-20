# Next Agent Plan — Native Input Acceptance and a Usable CSS + JavaScript Browser Preview

Date: 2026-10-21

## Authoritative repository and PR state

- Repository: `acolium/acolium-dev`. **PR #17:** https://github.com/acolium/acolium-dev/pull/17 — `macos: clear stale modifiers after focus loss`; merged at `774aab31940836cc9bd12b57bf39881d5a57a4c4` on 2026-10-20. Its current follow-through branch starts from that exact latest `origin/main` commit.
- Current work branch: `codex/preview-shell-next-2026-10-21`, created from `origin/main` at `774aab31940836cc9bd12b57bf39881d5a57a4c4`. **PR #18:** https://github.com/acolium/acolium-dev/pull/18 — `docs: record merged-head native verification`, base `main`, open, non-draft, no reviews and no checks reported at the last status query. The branch head was `cb143921c7d8ab9131a92aead18bbe41e0b39d63` before this handover update; the final PR head is the pushed tip containing this update and must be rechecked on GitHub.
- Review-start head: `0f0a46ffb52d6c336c9382ec8b397aad0e95c4a8`. Author's executable changes: `2cfff99` applies canonical Rust 1.95 formatting to merged navigation-owner counter; `08e4e80` clears pressed Shift/Command-Control on window focus loss with a deterministic adapter test. Remaining author changes are documentation/evidence.
- Reviewer commits: `131f836c197063712ac1348a298a78d1d7bf1283` extends the focus-loss regression to prove ordinary `C` is not misread as Copy after refocus and a fresh modifier update restores Copy; `60b09efb3f961d3114e7e3077449d2b621b3f116` corrects README/architecture/roadmap/platform/testing/evidence drift. This final handover is another commit on the same PR.
- The **human** performs final PR verification and merge. The user explicitly authorized submitting this task's evidence for review; after submission, do not continue to another task or branch until that PR is merged. Do not merge or force-push. Keep `.github/workflows/` absent and do not add hosted CI. Never expand this narrow follow-through into an unapproved security-sensitive network/scripting deployment.
- Treat all **feasible work phases as one continuous autonomous task** without routine reviewer approval or back-and-forth. Decide normal APIs, tests and small architecture tradeoffs from project invariants; ask only for genuinely missing credentials, security/product policy authority, destructive changes, PR/merge authorization, or a blocker stopping all remaining safe work.

## Current session handoff — 2026-10-21

### Target pursued

Start from a fresh branch at the merged latest `main`, reread the current plan, rerun PR #17's final-head checks, and first determine whether the reported LaunchServices `-10822` needs a code change. Then attempt the Stage 0 native-input reproduction.

### Completed

- Created `codex/preview-shell-next-2026-10-21` from `origin/main` at `774aab31940836cc9bd12b57bf39881d5a57a4c4`, the PR #17 merge.
- The native renderer smoke passed when run outside the command sandbox; all nine baselines matched. No app or renderer code change was justified for `-10822`.
- Updated evidence in `ebcd1c1` (`docs: record merged-head verification evidence`). No behavior code, canonical pixels or CI files changed.
- Submitted the evidence and handover as PR #18. GitHub reported it open and mergeable (`CLEAN`) against `774aab31940836cc9bd12b57bf39881d5a57a4c4`, with no reviews or status checks at the query time. The final PR head is the branch tip containing this handover update; verify the PR head after pushing.
- Local commits before the handover correction: `ebcd1c1059b05c5c57b76f98c4cfda826b2ae742` (`docs: record merged-head verification evidence`) and `cb143921c7d8ab9131a92aead18bbe41e0b39d63` (`docs: hand over native input verification blocker`). The handover correction is committed separately on the same branch.

### Verification actually performed

See [verification provenance at merged main](#verification-provenance-at-merged-main) and [merged-head demo evidence](../evidence/interactive-demo.md#merged-head-verification-2026-10-21). The current-head workspace gate, focused tests, deterministic render smoke, native nine-frame smoke, diff check and no-CI assertion passed.

### Verification not performed

No actual native touchpad/mouse click, text drag, keyboard input, clipboard result, Back navigation or screenshot of the interactive demo was observed. CUA's app binding and screenshot/state requests timed out after the bundle launched and the process appeared in app inventory. CPU replay does not substitute for these observations.

### Before/after observations

- Before: prior sandboxed LaunchServices attempts returned `-10822` before capture. After: the same native smoke on merged `main`, run outside the sandbox with host GUI access, exited successfully and matched nine RGB baselines. The failure is environment-specific on this host; do not add a renderer workaround based on it.
- Before/after for actual touchpad click and text selection is **unknown**. The demo process launched, but the UI bridge did not expose its window or input results.

### Known limitations and risks

Stage 0 native input acceptance is still open. There is no reliable native UI observation in this session, so a behavioral click/selection change would be speculative. General network loading, external CSS and JavaScript remain absent; preserve the explicit fixture/security boundary.

### Why work stopped

The remaining Stage 0 acceptance requires a functioning native UI observation path or a human's physical input result. All safe deterministic checks and evidence updates are complete; source inspection found no concrete native event-mapping defect to fix without a reproducer. This task's documentation PR is now open for reviewer verification. Per the user's instruction, do not continue development or start another branch until PR #18 is merged.

### Next bounded target

Complete Stage 0 native interaction verification and fix only a reproduced defect. Then continue continuously into the reusable page-view controller and one-tab shell, followed by bounded external CSS and trusted-only JavaScript/DOM slices.

### Invariants and first actions

Preserve logical-window coordinate conversion, painted-order hit resolution, generation-scoped selection, modifier reset on blur, demand-driven redraw and the bounded fixture route policy. Start by checking the current PR state, then run `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions` in a working macOS GUI session. Record event counts, target coordinates, hit/selection state, overlay/redraw and scene rebuild counters. If the UI bridge remains unavailable, do not claim native input acceptance or change behavior speculatively.

### Do not assume

The successful renderer smoke proves only the nine capture pixels and renderer-resource checks. The interactive demo's successful app launch, platform-neutral event replay and passing adapter tests do not prove touchpad click, text selection, clipboard or keyboard input.

### PR and CI constraints

PR #18 is the submitted review artifact: https://github.com/acolium/acolium-dev/pull/18. Its base is `main` at `774aab31940836cc9bd12b57bf39881d5a57a4c4`; its head is the final pushed tip of `codex/preview-shell-next-2026-10-21` containing this handover update. Re-query GitHub for the exact head and review/merge state. The user requires waiting for reviewer checks and merge before doing any more work. Do not merge or force-push. `.github/workflows/` remains absent; do not add hosted CI or update shared history.

## PR #17 code review: correctness, robustness, performance and memory

The native `PressedModifiers` struct contains only two booleans, replacing separate modifier flags on the Winit application. `WindowEvent::ModifiersChanged` updates them. `WindowEvent::Focused(false)` clears the state **before** notifying the higher-level controller; `Focused(true)` does not restore stale flags. Key and pointer-down mapping consume the same flags. This fixes the narrow case where modifier key release was delivered to another focused application, and a later event in Acrolium inherited Shift or Command/Control.

The author's deterministic macOS adapter regression resets the struct across blur/refocus. The reviewer adds a downstream key-mapping check that a stale Command+C cannot be dispatched as Copy and that a newly observed Command state can be dispatched again. The test is tiny and allocates no unbounded objects. Native per-event cost stays fixed; `PressedModifiers` remains stack/struct-owned and uses no heap or cache.

Source audit found no further established blocker in the narrow focus reset/formatting diff. This **does not** prove the native event loop actually receives touchpad taps/clicks, pointer-up, drag selection, scroll, copy, accessibility focus or browser navigation events reliably. The user's report of touchpad click and text-selection failure is **still unresolved**. Do not claim PR #17 repaired either behavior or turn a successful app-bundle open into a passing live-input test.

The broader browser baseline remains a fixture-only two-route macOS demo plus `acro-browser::NavigationController` with bounded per-tab history, owner-scoped navigation tokens and Back/Forward/Reload/Stop state (no Stop UI). CSS support is limited to embedded and inline rules with partial selectors, cascade and layout; no external linked stylesheets or network loader. **There is no JavaScript execution, DOM scripting, complete CSS layout, or general web-site compatibility.** The history bound is an entry-count cap, not a cap on `Location` byte length. `acro-profile` ledger estimates category capacities but does not own tabs or reclaim memory.

## Verification provenance at merged main

The exact merged PR #17 head, `774aab31940836cc9bd12b57bf39881d5a57a4c4`, was checked on macOS 14.7.1 arm64 with Rust 1.95.0:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace checks/tests, formatting, strict Clippy and the no-CI assertion.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib`: **5 passed**, including the reviewer-added modifier-to-Copy regression.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo`: **17 passed**.
- `CARGO_NET_OFFLINE=true cargo test -p acro-browser`: **8 passed**; `CARGO_NET_OFFLINE=true cargo test -p acro-interaction`: **28 passed**.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`: deterministic trace matched its fixture.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`, run outside the command sandbox with normal host GUI access: LaunchServices opened the app; all **nine RGB baselines passed** and tracked evidence remained unchanged. The reported `-10822` did not recur under this invocation. This proves renderer capture only, not interactive input.
- `git diff --check` and `./scripts/assert-no-ci.sh` passed before documentation updates. No hosted CI was introduced.

The rebuilt interactive demo bundle passed `plutil -lint`; `/usr/bin/open -n ... --args --verify-interactions` returned success and the process remained alive. CUA's app binding timed out (one attempt after 120 seconds) and screenshot/state observation also timed out. The app inventory later identified the process as running, but no native window state, real touchpad click, mouse click, drag-selection, keyboard, clipboard or navigation result was observed. The process started for this attempt was closed. This is an unavailable native-input observation, not proof that input works or fails. Do not regenerate canonical pixel baselines to conceal unexplained drift. Windows/Linux runtime remains unverified.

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

**Why this session stops:** PR #17 is merged, and its exact merged head passed the local gate and native renderer smoke. LaunchServices `-10822` did not reproduce when the smoke ran outside the command sandbox, so no code workaround was justified. PR #18 now contains the evidence update and is awaiting reviewer verification/merge; stop here until it is merged. The user's reported touchpad click/text-selection issue remains unresolved: the interactive demo process launched, but CUA timed out binding to the app and observing its window. CPU event replay and adapter tests pass, but they cannot prove Winit received a physical gesture. With no observed event path or reliable native window automation, changing click/selection behavior would be speculative.

**Next bounded target:** on a functioning native UI session, run `interactive_demo -- --verify-interactions`; exercise trackpad tap-to-click, physical click, text drag/copy, linked image click-versus-drag, scroll, Back, focus loss/refocus and 2× scale. Record raw/translated event counts, hit outcome, logical/physical coordinates, overlay revision, clipboard intent and scene redraw/rebuild. Reproduce the user's failure and make only the smallest regression-backed fix. Once Stage 0 native input is verified, continue without approval pauses into the reusable page-view controller and one-tab shell, then bounded external CSS and trusted-only JavaScript/DOM slices. Preserve the compatibility/security boundary and do not claim arbitrary-site scripting.

**Invariants:** keep platform APIs below engine crates; preserve logical-window coordinates, painted-order hit selection, scene-generation cancellation, bounded two-route fixture policy and demand-driven redraw; never claim physical input from CPU replay; do not add hosted CI, regenerate unexplained pixel baselines, merge, force-push or start a later task while the current authorized PR is awaiting review.

**Recommended first actions after PR #18 merges:** verify its merge commit is on `origin/main`, fetch the latest `main`, create a fresh branch from that exact head, reread this plan, and retry native UI attachment. If UI automation remains unavailable, record that limit and continue only with safe platform-neutral contracts that do not presume Stage 0 acceptance.
