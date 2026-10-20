# Next Agent Plan — Native Interaction and Browser Preview

Date: 2026-10-20

## Current branch and review state

- Repository: `acolium/acolium-dev`.
- Fresh branch: `codex/overflow-clipping-followthrough-2026-10-20`, created from latest merged `origin/main` at `9b4c5b4633174eed83fc5c12f2950da046792c14` (PR #15 is merged).
- Local commits on this branch: `419fee5` (format stale interaction regression), `40d0183` (bounded navigation controller and fixture controls), `599bb3a` (LaunchServices recovery evidence) and `dab2bbf` (navigation-controller evidence). This handover update is the final local commit planned before PR publication.
- The user explicitly authorized submitting a PR for review and requires implementation to stop after submission until the reviewer merges it. Do not merge. This branch has not yet been submitted as a PR; submission is the next external action after the final local commit.
- Hosted CI is prohibited; `.github/workflows/` must remain absent. Do not use `ai-dev-loop`. No subagents were used. Preserve one concern per commit and do not rewrite shared history.

## Current work and evidence

The first priority was the native renderer smoke failing before app launch with LaunchServices `-10822`. Under the default command sandbox it failed before opening the generated `.app`; rerunning the same command with normal host GUI access at code commit `40d0183` launched the app, matched all nine RGB baselines and left tracked evidence unchanged. No script or bundle change was needed. See [launch-recovery evidence](../evidence/native-render-launch.md).

Commit `40d0183` also adds `acro-browser::NavigationController<Location>` with a 16-entry cap, load states, monotonic generations, redirect replacement, Back/Forward/Reload and Stop invalidation. The fixture demo uses the controller and maps Command+] and Command+R to Forward and Reload. It still has no address-bar UI, typed-URL resolver or network loader. See [navigation-controller evidence](../evidence/browser-navigation-controller.md).

Verified on the current code before the documentation-only commits:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-browser` — 7 passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib` — 4 passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo` — 17 passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — trace matched.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — passed outside the command sandbox; all nine baselines matched and tracked evidence was unchanged.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` — passed.

The user's report that touchpad click and text selection do not work remains unverified as fixed. A temporary interactive `.app` passed `plutil -lint` and `/usr/bin/open -n` returned success, but the CUA bridge timed out after 120 seconds attaching to the app and after 30 seconds listing apps. No physical click or drag-selection was observed. CPU replays and renderer captures do not prove native input. Windows/Linux remain unverified.

## Stop point and exact next action

Commit this handover, submit the explicitly authorized PR, verify its head and review state, and then wait for merge. Do not add implementation commits or start another branch while this PR is unmerged. After merge, start from a new branch at latest `main`; continue Stage 1 with a persistent one-tab shell, visible fixture address input, navigation controls and load/error status. Add deterministic replay for typed fixture URL submission, Stop cancellation, Back/Forward across redirects and fragments, scene replacement and focus loss. Keep actual macOS mouse/touchpad, text drag-selection, keyboard, clipboard and scroll acceptance pending until a functioning native UI session can verify it.

The sections below preserve the prior PR #15 handover and product roadmap. PR #15 has since merged; its branch/test snapshots are historical and are superseded by the current branch evidence above.

## Historical PR #15 scope and authority

- Repository: `acolium/acolium-dev`; existing authorized [PR #15 — Advance interaction verification and input evidence](https://github.com/acolium/acolium-dev/pull/15).
- Branch: `codex/interaction-followthrough-2026-10-20`. Base: `main` at `3df3b096fd6281359ffe88dbdc12224e98f75949` (merged PR #14).
- Review-start head: `b0c66a719bf6e89993eb72d7ae87808e5e68dc94`; author commits include `7e9a5cd` linked-image/mixed-text replay, `c35133c` semantic snapshot, `2b6db3e` input workload extension and the author handover.
- Reviewer commits: `6399b85f9c91b771580139576b87643e470708d0` fixes stale semantic focus/selection across scene replacement and adds a regression; `dfba588a5a5927199fb2583389702f87e4c3d431` sweeps project docs and evidence. This is the PR-specific final handover commit.
- The human performs the final check and merge. No merge, force push, new PR or hosted CI without explicit authorization. `.github/workflows/` stays absent. Keep coherent concern-per-commit history and preserve source/evidence provenance.
- **Treat all feasible stages below as one continuous engineering task.** Do not stop at routine approval gates or ask for normal architecture decisions. A nonworking macOS capture host blocks native pixel/UI acceptance only; continue CPU/platform-neutral work. Stop only for a genuine external credential/security/product-policy blocker, a destructive step, missing PR/merge authorization, or completion. Future implementation starts from latest `main` after this PR is merged and a new work assignment is authorized.

## Historical PR #15 changes and review findings

PR #15 strengthens fixture-level linked image click vs drag, fragment navigation/Back, post-focus-loss and 2× clicks, nested inline/mixed RTL-LTR selection, and an on-demand **fragment-level** `InteractionSemantics` view of text/image labels, link-node association and focus/selection. It extends a synthetic input bench to 1k/10k/100k fragment regions, scroll-transformed pointer hits, p50/p95/p99 and a 10k-grapheme deterministic mixed-bidi shaped line.

**Correctness correction:** `interaction_semantics` originally read `LinkInteractionController` focus and `TextSelectionController` caret/selection without validating their scene generations. Because compact node IDs can be reused on a new page before a controller handles its next event, an on-demand semantic snapshot could annotate a new document with old focus or selection. Commit `6399b85` validates controller scene generations and text positions before labeling and adds a regression that replaces the scene with the **same node IDs**. The image selection getter already checked generations. This is source reviewed and **not run by the reviewer**. No permanent per-node fields or event-hot-path work were added.

The semantic API is not a hierarchical accessibility tree, does not compute complete accessible names, and has no VoiceOver adapter. It builds a temporary output vector, and a temporary node-order map for noncollapsed text selection. That is proportional to queried fragments, not allocator/RSS memory accounting or an assertion of zero allocation.

The benchmark exposes important costs but introduces **no runtime optimization**. Two macOS arm64/Rust 1.95.0 100k synthetic runs reported pointer miss p50 225.083/226.625 µs and pointer-after-scroll p50 95.834/96.333 µs; a lazy line index consumed 800,000 bytes and selection rectangles retained 2,097,152 bytes. The synthetic 10k-cluster shaped-line ArrowRight 16-key batch p50 was 3,056.375/3,065.666 µs, despite just one text region. These results are *not* OS event-loop latency, representative site input costs, real shaping, allocator/RSS or a browser speedup. They identify long shaped lines and dense hit-order scans as measurable follow-ups.

The persistent macOS app today is still a **two-route fixture demo**. It cannot load arbitrary web pages, has no address bar, HTTP/TLS, cookies, reliable native user input evidence, browser isolation, JavaScript or normal installable user application. Do not call it a production browser or imply ordinary sites work.

## Historical PR #15 evidence boundary

The author executed `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `render-smoke.sh`, targeted tests (17 interactive-demo, 28 interaction, 18 engine, 7 paint, 8 scene), `cargo fmt --all -- --check`, `git diff --check`, `scripts/assert-no-ci.sh`, and the benchmark twice on the **implementation head**. The attempted `native-render-smoke.sh` failed before capture with LaunchServices `NSOSStatusErrorDomain -10822`. No PR #15 native pixels were produced. Prior PR #13/#14 canonical pixels are historical, not verification of this branch's changes. Live mouse/key/copy/Back gestures were not accepted on this head.

The reviewer execution host has no `cargo`, `rustc` or functioning macOS/Metal runtime. The new stale-semantic regression and other reviewer edits **have not run**. First run the exact final-head gate in a normal local environment:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

On a working macOS host also run `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` and attempt the opt-in `cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions`. Investigate unexpected pixel/trace differences; do not regenerate canonical baselines to erase them. If LaunchServices still fails, record exact failure and continue CPU-safe development without claiming native success. Windows/Linux remain unverified.

## The new product objective: a usable, installable browser preview

**The next agent must stop optimizing only fixture tests and prioritize a *human-usable Acrolium browser preview* on macOS.** Deliver a separately named `acrolium-preview` application that a user can launch from Finder (or a documented signed/unsigned development build), enter a URL in a visible address bar, load a supported ordinary static HTML/CSS page over HTTPS safely and with explicit compatibility limitations, click links, navigate Back/Forward/Reload, scroll, select/copy text and images' alt text, and understand failures. If a feature is not implemented, show a useful error/unsupported-page state rather than a blank window, silent failure or false claim. A read-only static-web preview can be a meaningful product milestone; it is **not** a secure full web browser for arbitrary untrusted scripts/authenticated accounts.

**Minimum nonnegotiable preview acceptance**:
1. A persistent app window and responsive native input with a visible address bar, Back/Forward/Reload, current page URL and loading/error indicator. Keyboard shortcuts and focus order must have predictable behavior. Human-run evidence must verify basic actual mouse/key/copy/scroll on macOS; CPU replay alone is insufficient.
2. Explicit typed URL resolution: enter a well-formed HTTPS URL, load a configured set of verified public static pages, follow an allowed relative HTTPS link, navigate history and fragment anchors, and block `javascript:`, `data:`, `file:`, custom/unknown schemes, cross-policy redirects and unsafe local paths. If HTTP is allowed, document it and use clear user-visible insecure context treatment. Never pass raw href directly to an OS shell/open handler.
3. Bounded asynchronous fetch, MIME/body validation, decoding, navigation-generation cancellation and resource publication. All network I/O, TLS and decompression must happen outside the render/event hot path. Limits include body bytes, decompressed bytes, redirects, concurrent requests, timeouts and decoded image pixels. No network behavior in `acro-image`. No arbitrary remote JavaScript execution or browser credential reuse.
4. At least a small curated, explicitly documented static-site acceptance matrix (including headings, links, paragraphs, CJK/RTL, images and scrolling), with exact page versions and screenshots on the verified macOS machine. Also test offline, invalid certificate, malicious redirect, malformed HTML, oversize/decompression bomb, navigation cancellation and unsupported content.
5. Account for total per-page and app renderer CPU/GPU capacity separately from process RSS. Preserve bounded tab/history/cache state, demand-driven redraw, fast scroll, and no unconditional network/reparse on pointer motion. Avoid claiming process-memory improvements without allocator/RSS evidence.
6. Provide a documented user build/launch path, a small in-app About / limitations view and crash/error log location that avoids leaking URLs/clipboard or other sensitive user data by default. Signing/notarization and distribution credentials require actual owner access and should be marked unavailable if not supplied, not falsely claimed.

## Continuous implementation program — prioritize the user experience

### Stage 0 — prove current branch and macOS runtime readiness
- Run the above final-head local gates before merge. On a normal developer macOS session diagnose LaunchServices, application bundle metadata, entitlements and window-event delivery; distinguish application-launch failure from GPU/backend failure. Capture a manual screen/recording where possible. Do not make the entire program conditional on a broken cloud UI automation bridge.
- Keep canonical renderer smoke and its historical frames unchanged; create separate preview interaction tests and screenshots. If native runtime inaccessible, still implement/test preview controller logic and platform-independent service contracts, then defer only native acceptance.

### Stage 1 — standalone app shell and real navigation controls
- Extract the fixture demo's verified engine/scene/controller integration into a reusable `PageViewController` and app-owned `NavigationController`. Separate chrome from page DOM and GPU resource identities. Build a stable macOS window with address bar, current title/location, Back/Forward, Reload/Stop, keyboard focus, visible load/error status and a one-tab page state; no requirement to build a full tab manager first.
- Retain allowlisted fixture URLs for deterministic tests and offline fallback. In each feature commit add controller/event replay for typed URL submission, address focus, link click, Back/Forward after redirects/fragments, reload, Stop cancellation, scene replacement and window focus loss.
- Define an explicit opt-in development preview profile/config; never silently interpret local paths as trusted URLs. Avoid site permissions, storage, cookies or authenticated browsing until isolation/policy is designed and tested.

### Stage 2 — minimal secure typed URL/network pipeline
- Implement URL parsing/resolution and explicit scheme/host/port/redirect policy above the engine, with negative security tests (schemes, credentials in URLs, IDN, path traversal, mixed case, fragments, redirects, excessive length, local/private IP targets if an allowlist is used). Do not build a bespoke insecure TLS client; prefer a maintained, audited library available under project dependency policy.
- Implement an asynchronous bounded HTTP(S) loader with TLS validation, timeouts, redirect budget, content-length and streamed/decompressed-body limits, MIME/sniff policy and generation-based cancellation. Initially support explicit static HTML plus bounded CSS and PNG/JPEG with stable relative-resource URL ownership. Deny/visibly report unsupported content/scripts/media. Do not allow cross-origin credentials, cookies, privileged OS open or file access by default.
- Start with a strict allowlist of known test hosts or a local controlled test server until policy and sandboxing are explicit; then expand only with documented safety gates. Guard SSRF/private-network and loopback where remote URLs can target privileged resources. Never silently claim support for arbitrary Internet sites.

### Stage 3 — actual page usability, fidelity and accessibility
- Wire real HTML/CSS/images through parse → style → layout → scene → retained GPU and back to input, with secure navigation and consistent origin/generation. Preserve text caret/grapheme/bidi and atomic image selection; test click-vs-drag, hover, clipboard, keyboard focus and Back/Forward in the preview, not only the fixture example.
- Implement clipping coherently across paint, link/text/image hit testing and selection overlays. A clipped region must not paint or activate, and selection highlights must not escape its clip. Add viewport, nested positions and scroll cases; require new current-head native pixel evidence for visual acceptance. Keep native blockers from stalling CPU geometry work.
- Expand only the HTML/CSS layout features needed for the acceptance matrix and explicit failure diagnostics: document/body sizing, basic fonts, readable scrolling, visible overflow, link styling and useful image fallback. Do not present absent JS/forms/complex flex/grid as supported. Add the next accessibility seam from semantic fragments to page-level roles/names/focus, but do not claim VoiceOver without real platform bridge testing.

### Stage 4 — resource lifecycle, responsiveness and threat boundaries
- Add actual owning Page/Tab structs that can cancel fetch/decode work, discard navigation state, release DOM/style/layout/scene/text/image/GPU resources and restore an active page from its URL without retaining stale node IDs. The `acro-profile` ledger is only accounting and cannot release memory by itself.
- Profile 1/10/50 page scenarios with actual sampled CPU allocations/capacity, process RSS and renderer GPU accounting on macOS, avoiding double-counted shared `Arc` data; test repeated navigate/reload/Back and shrink/trim. Set measurable budgets and handle pressure without crash loops. Make loading/errors visible rather than blocking the UI or launching an unlimited retry.
- Profile real static pages and adversarial inputs for click/hit latency, long shaped-line caret stepping, text selection, pointer misses, layout, decode and navigation/stop. PR #15's 100k fragments/10k shaped-line benchmark is diagnostic evidence, not production acceptance. Optimize high-impact O(N) scans only after representative measurements.

### Stage 5 — packaging, acceptance matrix and first usable preview release
- Create a reproducible local macOS `.app` build script with bundle identifier, executable, resources, version, minimum OS/runtime requirements, debug log path and launch instructions. Check architecture/universal requirements deliberately; only arm64/macOS is verified so far. Avoid a falsely signed/notarized or sandboxed claim. Document local unsigned developer installation steps and any Gatekeeper limitations accurately; use owner credentials only with explicit permission.
- Provide a simple start page, address input, help/known limitations, error states and a concise manual test checklist. Test cold launch, Back/Forward/Reload/Stop, scroll, link/image/text selection, Command+C, resize, memory trim and offline mode on a real macOS session. Compare screenshots and navigation events to the acceptance matrix.
- Ship only as a **limited static-web preview** until security policy and actual native interaction are proven. No arbitrary JS/Web APIs, secure authenticated browsing, extensions, downloads or sites requiring isolation should be advertised. A production-quality general-purpose browser remains a longer-term goal after sandbox/process isolation, standards coverage, safety review and release engineering.

### Stage 6 — advance to general browsing without fragile redesign
- From real site defects, tackle better CSS/table/overflow/bidi conformance, incremental invalidation, robust parser adoption-agency behavior, image/source-set formats, forms/IME, navigation history/storage and eventually isolated scripting. Maintain the same modular boundaries, bounded resources, evidence-gated performance Pareto and no GPUI/egui runtime dependency or copied code.
- Update this handover after each coherent commit with observed behavior, exact evidence/limits, and the next feasible stage. Keep executing platform-neutral work despite any unavailable native UI tool; do not repeatedly ask the reviewer for routine implementation decisions.

## Operating constraints and handover rule

Every stage is one continuous task, not an invitation for round-trip approval between phases. Use safe Rust, compact IDs, iterative untrusted-input traversal, explicit invalidation, bounded caches, no full-scene rebuild from mere pointer movement, no unnecessary allocations on hot paths, and strict ownership/generation policy. Run targeted unit/replay, offline workspace/Clippy/format, benchmarks and native smoke where supported; state exactly what ran and which head. No hosted CI, new PR or merge without owner authorization. One coherent concern per commit, no surprise dependency/legal policy changes, no silent network/security boundary change. Correct all README/architecture/platform/roadmap/testing/evidence drift at every stopping point.

## Stop condition

The current session ends after the explicitly authorized PR is submitted. Keep its branch unchanged while it awaits human review and merge. Do not continue development, rebase, force-push or merge it. After merge, start from a new branch at the latest `main`, reread this plan and continue the Stage 1 app-shell target stated above.
