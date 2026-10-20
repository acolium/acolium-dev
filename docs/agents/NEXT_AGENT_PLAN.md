# Next Agent Plan — Native Interaction Follow-through and Browser Preview

Date: 2026-10-21

## Repository state

- Repository: `acolium/acolium-dev`.
- PR #16, `Add bounded browser navigation controller`, is merged at `dc5cdff73358f8281a0dc27b26b8ae257b0c3007`.
- Branch: `codex/preview-shell-2026-10-21`, created from the fetched `origin/main` at that merge commit.
- Code commits: `2cfff99` (`browser: format navigation owner counter`) and `08e4e80` (`macos: clear modifiers after focus loss`).
- Evidence/handover commit submitted to **PR #17**: `ad38037075417912baa766da2234a44df1137435`.
- PR #17: https://github.com/acolium/acolium-dev/pull/17 — open, not draft, base `main`, merge state `CLEAN`, no review decision or status checks at submission. This PR-status refresh is the current HEAD.
- The user explicitly authorized a PR for review and requested that work stop after submission until that PR is merged. Do not merge, force-push, or add hosted CI. Keep `.github/workflows/` absent.
- Treat feasible phases as one continuous task. Continue without milestone approval, but do not claim native input acceptance without observing it.

## Target pursued

Reconfirm the merged native-render launch recovery, run the exact local gate, inspect the unresolved touchpad/text-selection path, fix any source-confirmed native input defect, and document the current continuation point.

## Completed

- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed outside the command sandbox at the unchanged renderer base `dc5cdff`; all nine canonical RGB baselines matched and tracked evidence stayed unchanged.
- Corrected the Rust 1.95 rustfmt mismatch in the merged navigation-owner closure so the local gate can run.
- Reset Shift and Command/Control state on macOS focus loss; added a deterministic adapter regression.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed at code head `08e4e80`.
- Built the interactive demo and launched it through a temporary `.app` bundle, but the CUA bridge timed out attaching to both known bundle paths. No actual mouse/touchpad click, text drag, clipboard or keyboard result was observed.

## Stop condition and current blocker

The renderer-launch issue is resolved for this host when the smoke runs with normal host GUI access. The remaining native input report is not resolved. The required interactive window cannot currently be inspected or driven: `cua.getApp(...)` timed out after 120 seconds on two attempts, and app inventory timed out once after 30 seconds. The repository master plan permits stopping native-behavior changes when required platform verification cannot be substituted; do not make speculative pointer/hit-test changes. Continue CPU-safe preparation only after the reviewer merges the current PR.

## Code audit: correctness, robustness, performance, memory

The new `acro-browser::NavigationController<Location>` owns one tab's at-most-16-entry history, typed load state and navigation generation. `navigate`, Back, Forward and Reload start new loads; `complete` replaces the current pending entry on a redirect, `fail` reports failure, and Stop rejects late completions. The macOS fixture demo uses it for the existing two compiled-in routes and maps Command+[ / Command+] / Command+R to Back/Forward/Reload. It does **not** expose a Stop UI, address bar, URL parser, HTTPS transport or scripting.

**Review correctness defect and fix:** originally each controller started sequence 1 and advanced identically. Two different tabs could therefore have equal `NavigationGeneration` values; if an async completion were routed to the wrong tab, its equality check alone could accept it. Commit `300a22d` adds a process-unique controller-owner token assigned once through a relaxed atomic and retains a checked per-controller sequence. The token is two 64-bit words on a 64-bit target (previously one), and the two-controller regression rejects another tab's completion/failure. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` now passes on the merge and branch, including all eight `acro-browser` tests. No per-load heap allocation, unbounded map or pointer-hot-path lookup was introduced.

The controller's history-count cap is **not** a cap on each generic `Location` object's bytes, URL lengths, decoded page state, downloaded bodies or request count. Oldest history eviction removes at most 16 values, so its O(16) move/shift is deliberately bounded. Stop invalidates a token but does not own or cancel transport: future async loaders must actually terminate, drain and release work. There is no browser-wide URL/origin/redirect/security contract yet. The existing page image owner is a separate bounded already-obtained-byte handoff; it is **not** a network loader.

The author reported native renderer recovery at implementation commit `40d0183`: sandboxed LaunchServices returned `-10822`, but the **same app-bundle renderer smoke with normal host GUI access matched all nine canonical RGB frames** and left tracked evidence unchanged. This is strong renderer-specific evidence for that commit, not native UI acceptance. The user's report that real touchpad clicking and text selection do not work remains **unresolved**; the accessibility/UI automation bridge timed out even after the interactive demo app was registered as running. No current-head macOS pixels have been generated after the reviewer executable commit, although it does not alter rendering geometry.

## Verification at the current main-based branch

At code head `08e4e80`, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed, including workspace build/lint/tests, the eight navigation tests, five macOS adapter tests, the interactive demo replay suite, `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh`. The direct adapter command also passed five tests. The renderer smoke passed at `dc5cdff` outside the sandbox, with no tracked evidence changes. The demo built, but no real native gesture was observed. Windows/Linux remain unverified.

Re-run this gate on the exact branch head before submission and on any review correction:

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
- PR #16 is merged. Reproduce touchpad click and text-selection behavior on a real macOS desktop when the UI bridge is available; otherwise retain the direct local manual checklist and do not infer success from CPU replay. Instrument native Winit input delivery → logical window coordinates → content rectangle/scale/scroll → controller hit result → overlay → Metal redraw with observable counters.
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

**Why this handover stops:** deterministic and renderer gates pass, and the source-confirmed modifier-state defect is fixed. The remaining mouse/touchpad click and text-selection result requires a functioning native UI bridge or direct manual observation; the bridge timed out on both bundle attachment attempts. This native-input blocker does not establish a product failure or success. PR #17 is open at the recorded submission head; wait for the reviewer to merge it before starting another branch/task. **First action after merge:** fetch `origin/main`, create a fresh branch, reread this plan, then begin the one-tab visible preview shell by extracting page-view state from `interactive_demo`; preserve the fixture route allowlist, bounded navigation tokens/history and renderer/DOM boundaries. Continue into the HTTPS/CSS/JavaScript stages only as their safety and verification prerequisites are met. No hosted CI or routine approval pauses.
