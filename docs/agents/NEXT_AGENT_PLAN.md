# Next Agent Plan — PR #16 Review and Real CSS + JavaScript Browser Preview

Date: 2026-10-21

## Exact repo, PR and review state

- Repository: `acolium/acolium-dev`. **Existing authorized PR #16:** https://github.com/acolium/acolium-dev/pull/16 — `Add bounded browser navigation controller`.
- Branch: `codex/overflow-clipping-followthrough-2026-10-20`; base `main` at `9b4c5b4633174eed83fc5c12f2950da046792c14` (PR #15 merged).
- Author review-start head: `d9f8caa22a8b4725949adc4a5837daf4d7a183e5`. Original controller implementation `40d0183` has historical executed evidence; subsequent author documentation commits do not change its executable paths.
- Reviewer source commit: `300a22dc7ea0ff9e8322ed4dcbb2ab9c67fa3a0c` — cross-tab-unique load tokens plus a deterministic two-controller regression; `f62e41ac639f14a733b43dbb8fcbe74da069cbdc` — normalize the atomic-counter closure formatting. Documentation sweep: `9721989f70b25f94e081fe6c5004684ff8b06684`; the initial CSS/JavaScript browser-preview handover was `6445397fdb3bbf1231b5995cab9e465b5d42091f`. This is the final refreshed handover on the same PR.
- Human does the final check and merge. **Do not merge, force-push, add hosted CI or create another PR** without explicit authorization. No `.github/workflows/`.
- **All feasible phases are a single continuous autonomous engineering task, not requests for milestone approval.** Choose narrow, proof-backed implementations from project invariants without routine questions. Ask the human only when genuinely blocked by authorization, missing necessary owner credentials or high-impact security/product policy, a destructive change or completion.

## Code audit: correctness, robustness, performance, memory

The new `acro-browser::NavigationController<Location>` owns one tab's at-most-16-entry history, typed load state and navigation generation. `navigate`, Back, Forward and Reload start new loads; `complete` replaces the current pending entry on a redirect, `fail` reports failure, and Stop rejects late completions. The macOS fixture demo uses it for the existing two compiled-in routes and maps Command+[ / Command+] / Command+R to Back/Forward/Reload. It does **not** expose a Stop UI, address bar, URL parser, HTTPS transport or scripting.

**Review correctness defect and fix:** originally each controller started sequence 1 and advanced identically. Two different tabs could therefore have equal `NavigationGeneration` values; if an async completion were routed to the wrong tab, its equality check alone could accept it. Commit `300a22d` adds a process-unique controller-owner token assigned once through a relaxed atomic and retains a checked per-controller sequence. The token is two 64-bit words on a 64-bit target (previously one), and the regression proves simultaneous controllers at equal sequence numbers reject one another's completions and failures. No heap allocation per load, unbounded map or pointer-hot-path dependency was introduced. This reviewer code/test is **source-reviewed only and has not run here**.

The controller's history-count cap is **not** a cap on each generic `Location` object's bytes, URL lengths, decoded page state, downloaded bodies or request count. Oldest history eviction removes at most 16 values, so its O(16) move/shift is deliberately bounded. Stop invalidates a token but does not own or cancel transport: future async loaders must actually terminate, drain and release work. There is no browser-wide URL/origin/redirect/security contract yet. The existing page image owner is a separate bounded already-obtained-byte handoff; it is **not** a network loader.

The author reported native renderer recovery at implementation commit `40d0183`: sandboxed LaunchServices returned `-10822`, but the **same app-bundle renderer smoke with normal host GUI access matched all nine canonical RGB frames** and left tracked evidence unchanged. This is strong renderer-specific evidence for that commit, not native UI acceptance. The user's report that real touchpad clicking and text selection do not work remains **unresolved**; the accessibility/UI automation bridge timed out even after the interactive demo app was registered as running. No current-head macOS pixels have been generated after the reviewer executable commit, although it does not alter rendering geometry.

## Final-head local acceptance gate before merge

The author's executed `check-local.sh`, 7 `acro-browser` tests, 4 macOS adapter tests, 17 demo replay tests, trace smoke, formatting, no-CI assertion and nine native pixel captures apply to `40d0183` and the author's documentation-only head. **The reviewer environment has no Rust/Cargo/macOS runtime; the additional controller test has not been compiled.**

On the exact final PR head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true cargo test -p acro-browser
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

On a real macOS desktop with GUI privileges also run `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` and `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions`. Verify actual mouse/touchpad left click, link activation, text drag/highlight, Command+C, Back/Forward/Reload, keyboard focus, resize and scrolling **manually** if automated UI attachment remains unavailable. Distinguish ordinary sandboxed LaunchServices failures from an app/render/input defect. Never regenerate pixel evidence to hide unexplained differences; record exact host/build and UI observations. Windows/Linux are unverified.

## Real product goal: users must experience CSS and JavaScript pages

**The next implementation assignment must deliver a limited, user-installable macOS browser preview that loads real supported HTTPS pages with external CSS and **a safe, explicit JavaScript subset**, not another fixture-only benchmark.** Keep the supported-site scope honest. It is not production-ready for arbitrary untrusted web content, secure accounts or full browser standards until isolation and security gates are met.

Define an acceptance matrix with these escalating concrete pages:
1. Offline fixture: paragraphs, links, CJK/RTL, decoded PNG/JPEG, scrolling, text and image selection/copy, Back/Forward/Reload.
2. HTTPS static page: trusted test host serving HTML plus a separately fetched external stylesheet and image; demonstrate actual cascade, relative href and resource URL resolution.
3. CSS interaction page: selectors, inheritance, background/border, predictable box sizing/overflow and a small measured responsive/flex-like layout subset where implemented. Unsupported constructs visibly degrade, not hide all content.
4. Controlled JavaScript page: trusted script changes text and class via `document.getElementById`, `textContent`, `classList`/attributes, a click listener, a one-shot timer and DOM/style invalidation. Compare before/after rendered pixels and clicked behavior without full page reparse for every event.
5. Supported public pages: a tiny curated list with pinned date/HTML/CSS/script features, trace/pixel snapshots, visible loading/errors and written limitations. Do not quietly execute unknown third-party script to increase site compatibility.
6. Resilience pages: invalid TLS, offline/timeout, unexpected content type, oversized compressed response, hostile redirect, malformed HTML, script infinite loop, runaway allocation, stale navigation completion and long text/DOM. They must fail safely within explicit budgets rather than freeze the native UI.

**One-tab minimum preview UX:** persistent Finder-launchable `.app`, address field with URL display, Back/Forward/Reload/Stop, link/caret/image interactions, scroll, selection + explicit clipboard copy, focus/keyboard, loading spinner/status, usable error/unsupported view, no credential/cookie storage by default. Package/install docs must distinguish local unsigned development build from signed/notarized distribution. Do not claim sandboxing, App Store or notarization without verified credentials, entitlements and tests.

## Continuous engineering stages (do not pause between feasible stages)

### Stage 0 — repair real native interaction and preserve current evidence
- Run exact final-head Rust checks before the human merges PR #16. On subsequent authorized work, reproduce touchpad click and text-selection failure on a real macOS desktop (or use a direct local manual checklist if the CUA bridge still times out). Instrument native Winit input delivery → logical window coordinates → content rectangle/scale/scroll → controller hit result → overlay → Metal redraw, with observable counters.
- Fix proven mouse/touchpad behavior before claiming users can click; include CPU event replays and native evidence. Validate different touchpads, click vs tap, pointer down/up across a scroll, modifier reset after focus loss, high-DPI and overlapping element paint/hit order. No speculative baseline updates.
- Keep the canonical nine-frame smoke separate from real interactive acceptance; a failed UI automation bridge does not block other CPU-safe phases.

### Stage 1 — visible native browser shell
- Extract `PageViewController`/page state from `interactive_demo` without importing UI or browser policy into DOM/style/layout/GPU. Build `acrolium-preview` with a visible address bar, one tab, Back/Forward/Reload/Stop, title/URL, loading/error states, keyboard focus and a known local start page.
- Use the new bounded navigation controller as the single owner of history/load generations. Route async completions by both page/tab identity and owner-scoped load token; ensure cancellation of pending network/decode/script callbacks on navigation or Stop. Keep tiny history and URL length limits and require no unrestricted shell/file URL handlers. Test redirects, failed/Stopped Back/Forward and rapid repeated navigation on CPU.
- Build an explicit manual UI checklist + deterministic controller/event replay before widening app complexity. No general multi-tab state required yet.

### Stage 2 — bounded real HTTPS loader + external CSS
- Implement strict typed URL parsing/base resolution and an explicit initially allowlisted HTTPS policy. Reject unexpected schemes (`javascript:`, `data:`, `file:`, custom), credentials, unsafe redirects, privileged loopback/private IP targets, mixed content and unbounded URL length; use validated TLS from a maintained library under project dependency policy. Keep browser transport above `acro-engine`, not in image decoder/GPU.
- Add async/cancellable HTML, stylesheet and image retrieval with streamed size limits, decompressed-body limits, redirect count, concurrency, timeouts, MIME handling, encoded/decoded budgets and no render-thread blocking. Test malicious redirects, header/body mismatches, decompression bombs, stale generations and cancellation releases.
- Parse linked `<link rel=stylesheet>` in the appropriate HTML/head slice. Preserve correct author stylesheet order with embedded/inline styles, cascade/specificity/inheritance, basic `@media` viewport conditions and supported font/box properties. CSS loading must deterministically invalidate style/layout/scene rather than cause hidden stale paint. Report unsupported CSS explicitly in debug/evidence.
- Deliver one trusted external static page with linked stylesheet and image, real click navigation, and a local/remote acceptance screenshot. Keep offline fixture fallback.

### Stage 3 — CSS fidelity for recognizable interactive pages
- Measure/implement the smallest extensible properties needed by accepted sites: `display:flex` foundation where proven, document/body sizing, `overflow:hidden` clipping consistent across paint, text/image/link hits and selection overlays, basic positioning/stacking/z-index where testable, CSS units/selectors and responsive layout. Do not special-case one screenshot or add a full flex/grid implementation without its invariants.
- CSSOM style changes must cause explicit, targeted recompute rather than rebuilding all states for pointer motion. Add deterministic CPU paint/hit/selection regressions and native decoded-RGB captures for visual acceptance when macOS is available; no invisible clickable clipped target.
- Include layout counter/memory impact and compare before/after on representative documents. Correct user-visible regressions before broad compatibility claims.

### Stage 4 — JavaScript engine and secure script lifecycle
- Evaluate a maintained embeddable JavaScript engine (including Rust-native candidates and audited FFI engines) for supported language features, integration cost, licensing, memory caps, interrupt/timeouts and security posture; do not write a toy unsafe VM to shortcut website support. Record the choice and tradeoffs. Bind scripts to page/document/realm identity, never directly to GPU/OS objects.
- Begin with **trusted/allowlisted fixtures only**. Support ordered inline/deferred external script loading according to the documented subset, event-loop tasks/microtasks, `DOMContentLoaded`, DOM element lookup, `textContent`, selected attribute/`classList` updates, basic `addEventListener('click', ...)`, `setTimeout` and error reporting. Implement DOM mutation/versioning and style/layout/scene invalidation; do not permit arbitrary host APIs, shell execution, uncontrolled fetch/storage or privileged file/network access from script.
- Set enforceable instruction/wall-time/heap/stack/DOM-mutation/event-queue limits; prevent runaway scripts from freezing the UI (interruptible worker or isolated scripting process as the threat model demands). On navigation and tab discard, cancel callbacks and drop JS/DOM wrappers without dangling scene IDs; avoid unsafe lifetime cycles and unbounded GC retention.
- Test deterministic dynamic text/class/style changes and click handler → DOM update → relayout → rendered scene → hit/copy behavior, with exact event ordering and paint evidence. Benchmark repeated mutations, timers, idle CPU and memory after navigation/GC. No arbitrary untrusted third-party JS in the unsandboxed macOS process.

### Stage 5 — realistic user preview release and security gates
- Package a reproducible macOS `.app` with metadata, icons/resources only as authorized, minimum macOS/arm64 requirements, user launch instructions, limitations/About, transparent privacy/logging and meaningful errors. Signing/notarization and entitlements are owner-controlled; do not falsely claim them.
- Verify the static and controlled JS sites through real native mouse/touchpad, scrolling, text/image selection, keyboard, copy and navigation. Compare screenshots and memory/latency traces. Build a small reproducible site matrix and a `known limitations` page: no cookies/authenticated sites, JS/Web APIs only on trusted fixtures until isolation, incomplete flex/grid/CSS/HTML standards, no extension/downloads/permissions.
- Profile actual repeated 1/10/50 pages/tabs only when those objects exist: process RSS, unique `Arc` decoded pixels, CSS/JS heap, network buffers, renderer CPU and GPU accounted bytes, retained scene buffers, cold load and p50/p95/p99 input responsiveness. Release resources on Stop/navigation/discard; a `acro-profile` ledger entry alone does not reclaim memory.
- Before broadening untrusted JS/web navigation, provide an explicit threat model, process isolation/sandboxing or equivalent reviewed containment, origin/cross-origin policy, CSP/CORS/cookie/storage decisions, certificate/mixed-content UI and adversarial fuzzing. Do not advertise "general-purpose production browser" before these verified gates.

### Stage 6 — broader standards after real users can try it
- From the acceptance matrix and user-visible failures, prioritize CSS selectors/layout/paint, parser insertion modes/adoption-agency, JS language/DOM Web API coverage, forms/IME, accessibility/VoiceOver and actual incremental invalidation. Optimize high-impact hot paths (e.g. 100k hit items, long shaped-line caret), allocation/RSS and renderer churn only after representative before/after evidence.
- Keep source, tests, documentation, site fixtures and evidence synchronized at each coherent commit. Never stop at an arbitrary phase boundary unless genuinely blocked; keep `NEXT_AGENT_PLAN.md` current so a different agent can continue without routine reviewer decisions.

## Execution discipline and next exact action

Safe Rust engine and compact arena identities; backend-neutral DOM/style/layout/paint/scene; only narrow FFI/native/GPU unsafe; iterative work on untrusted inputs; explicit invalidation; bounded bytes/concurrency/heap/timers/cache; demand-driven frames; no unconditional repaint/reload on pointer motion. GPUI/egui only architectural references, not code/runtime dependencies.

One concern per commit; run targeted CPU tests, `check-local.sh`/Clippy, render trace, native pixels and site/demo input when available; record exact head/hardware/OS. Don't confuse synthetic latency or renderer accounting with RSS or native interaction. Fix all README/architecture/platform/roadmap/testing/evidence drift; no hosted CI/new PR/merge without authorization.

**Why this review stops:** PR #16 awaits the user's final verification/merge and this reviewer environment cannot execute Rust or macOS UI. **First next action:** run the final-head local gate including the new cross-controller navigation test, verify GUI smoke + actual click/selection, then the human merges. After a newly authorized implementation task, begin Stage 0/1 and continue immediately into the tested HTTPS + external CSS + trusted JavaScript slice. No routine approval back-and-forth.
