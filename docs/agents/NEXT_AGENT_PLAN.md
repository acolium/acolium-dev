# Next Agent Plan — PR #13 Review and Interaction-First Follow-through

Date: 2026-10-18

## Exact repository / PR state

- Repository: `acolium/acolium-dev`.
- Existing, user-authorized PR: [#13 — Add persistent fixture navigation and indexed caret input](https://github.com/acolium/acolium-dev/pull/13), branch `codex/next-agent-2026-10-18`.
- PR base: `main` at `1617a9c74510fa5ec738fe82e3f968b416c975e7` (merged PR #12).
- Review-start head: `616e956242b0639449cca81b14ededfeb6e87559`, nine author commits. Author implementation/evidence includes the persistent fixture demo, lazy caret-line index, input benchmark, endpoint focus semantics and native smoke assertion correction.
- Reviewer commits: `181c316c78a6d516ba1e5d141459dc53d725e549` — image-drag redraw correctness and regression; `1904eab9c61efb7d0db78d43f2516edcebd08b76` — project-wide documentation/evidence drift; `6764ac9bd3fa6f604717128880824cb73bd9116f` — remove the overwritten initializer from the image-drag redraw branch to preserve strict-warning compatibility. This final handover remains on the **same existing PR**.
- Do not merge the PR; the human will perform final verification/merge. Never create a new PR without explicit user authorization. No hosted CI or `.github/workflows/`; use local scripts and `scripts/assert-no-ci.sh`.
- Treat all feasible batches/phases as **one continuous task**, not approval checkpoints. Make normal engineering decisions from repository contracts and evidence without asking the reviewer. Stop only if blocked by unavailable essential credentials/runtime affecting all remaining work, a security/product-policy decision, destructive operation, missing PR/merge authorization, or target completion.

## Code review and verified boundary

PR #13 introduces a persistent **opt-in fixture-only** macOS window separate from the canonical smoke harness; typed/allowlisted two-page navigation, bounded 16-entry Back history and fragment scroll; hovered/focused link outlines; text caret/selection/copy; atomic image/alt-text selection; physical macOS Command+[ Back; and deterministic demo event replay. No general URL loader, filesystem access, JavaScript, external navigation or production browser shell is claimed.

The lazy caret index stores one `usize` per text-hit region, sorted by line Y and invalidated on scene-generation replacement. For the author’s synthetic 10k single-character-region case it retained 80,000 bytes on the tested 64-bit target and reduced the warmed midpoint 16-ArrowDown batch p50 from 26,751.125 µs to 9.375 µs; first-key p50 fell from 1,665.541 µs to 16.375 µs. Preserve the existing shaped-cluster/grapheme and bidi source-position invariants, scene-generation cancellation, and page-coordinate transforms. These numbers are **not** input end-to-end latency, allocator/RSS, general long-line shaping cost or macOS UI verification.

**Reviewer correction:** in `crates/acro-platform-macos/examples/interactive_demo.rs`, the pointer-move image-gesture path updated image selection but set `selection_changed` from `text.cancel()` instead of the image controller's actual `changed` result. When no text was selected and link hover did not change, the renderer did not receive a redraw request for the image outline, even after button release. Commit `181c316` propagates image selection changes, still cancels text selection, and adds `dragging_an_image_requests_a_redraw_even_without_text_selection` asserting draw request, four outline rectangles, and no parse/layout rebuild. This is a **source-reviewed** fix; the reviewer has not compiled it.

No other source-established correctness blocker was identified in the remaining bounded PR #13 subset. The fixture navigator rejects unexpected schemes, query strings, traversal, percent escapes, backslashes, control/whitespace and oversized fragments; only the two compiled-in routes are allowed. The index is scoped to scene lifetime rather than permanently retained cross-page state; its size is separately observable.

## Evidence provenance and pre-merge gate

Author-executed on macOS arm64/Rust 1.95.0 before the reviewer commits:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`: passed workspace all-target checks, 299 unit tests, formatting and strict Clippy.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo`: 7 passed on the original implementation.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`: matched checked-in CPU trace.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`: matched all nine canonical RGB pixel baselines. The image-fixture total draw-call assertion was corrected from 4 to 6 after observing 6 on **both** merged `main` and the PR; image-specific draw-call count stayed 2. Canonical pixel evidence was not rewritten.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload`: before/after synthetic data recorded in `docs/evidence/interactive-demo.md`; active-formatting and image-snapshot-history benchmarks also passed at the author head.
- The persistent demo process launched and logged the first fixture build. Available UI accessibility/screenshot automation timed out binding to its custom window: **real** mouse hover/click, text/image drag, Command+C, Back and clipboard remain unverified. Renderer-smoke pixels do **not** prove these user interactions.

The review environment has no Cargo/rustc and no macOS/Metal runtime. Reviewer changes require **exact final-head** execution before the human merges. Run:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos
CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

On the normal macOS host, also manually exercise the persistent `interactive_demo` if an accessible native session becomes available; if the automation bridge fails again, explicitly record that missing gate without stalling safe CPU, resource or rendering work. Any unexpected pixel/trace mismatch must be investigated rather than erased by baseline regeneration. No Windows/Linux runtime claim.

## Next target and invariants

**Clear target:** Make the interactive fixture demo reliable for real gestures, selection and Back, then extend it toward a usable simple-page browsing surface with correct hit/selection geometry and bounded input latency. Do not let parser-only or table-only work displace demonstrable user interaction functionality.

Permanent invariants:

- DOM/style/layout/paint and retained scene remain backend-neutral; `acro-interaction` owns selection/event state above scene and native adapters. Never put untrusted URL resolution inside scene/GPU or let stale scene/node IDs survive navigation.
- Keep fixture routing explicitly allowlisted until a separate transport and navigation-policy layer exists. Do not silently launch system browsers, execute script URLs or turn this demo into a security-sensitive URL loader without explicit bounded policy.
- Text caret/selection respects UTF-8, grapheme/shaped-cluster, ligature and mixed RTL/LTR mapping, logical copy order, and live scene-generation invalidation. Image selection remains atomic; copying alt text is not bitmap copy.
- Pointer motion/drag/scroll should update overlays and the retained transform without reparsing, reshaping, restyling or rebuilding scene vertices unnecessarily; redraw and overlay changes must be correctly propagated. Keep demand-driven frames.
- Bound temporary and retained structures; separate index buffer capacities, CPU caches/encoded/decoded resources, GPU/driver allocation and real RSS; use before/after on representative adversarial inputs, not a synthetic-only speedup claim.
- One coherent concern per commit, before/after verification, document all evidence/provenance, and update this handover at every stopping point. No hosted CI/new PR/merge unless the human explicitly authorizes it.

## Continuous implementation phases, in priority order

### 1. End-to-end interaction semantics and native harness

Start with the newly added image-drag redraw regression at exact PR head. Then extend the deterministic `DemoModel` replay matrix: image drag while a link is hovered, overlay invalidation after scroll and Back, mouse-down/up across re-render, pointer leaving/focus loss, double-click/Shift text selection, 2× scale and resize, inactive tab/window, long image alt copy, stale navigation intent. Assert exact `DemoEffects.redraw`, scene/overlay revision, clipboard intent, pipeline rebuild count and gesture cancellation. Add a *separate* explicit macOS interaction verification path with visible event counters/selection feedback and known manual click targets. Fix reproducible platform event-delivery problems; do not confuse a timed-out accessibility bridge with an engine failure.

### 2. Input correctness and accessibility foundations

Extend keyboard and pointer focus to support browsing: Tab/Shift+Tab boundaries, Enter on image links, Escape, caret arrows/Home/End and Shift selection, selection across inline wrappers/list markers and broken images, clipboard failure reporting and clearly visible focus/caret. Provide basic accessibility role/label/selection metadata from the page controller without claiming VoiceOver until bridged and verified. Ensure overlays follow scroll and container clipping. Keep keyboard and pointer activation policies identical, with no click-through behind topmost blockers.

### 3. Bounded hit-testing and caret costs

Measure native/event-loop latency where possible and CPU-only 1k/10k/100k synthetic or representative pages for pointer misses, dense overlaps, link traversal, single very long shaped line, mixed bidi text, selection/copy and worst-case scroll. The current index accelerates short lines but scans current-line caret stops; do not extend its claims to long lines or many overlapping fragments. Consider a compact spatial/per-line hit index only when measurements justify its retained memory and invalidation cost. Retain no unbounded per-character heap nodes; keep pointer motion allocation-free in the common path and record p50/p95/p99 and buffer capacities.

### 4. Clip-aware paint, hit and selection

Implement the smallest standards-meaningful `overflow: hidden` clipping slice on block containers that is consistent across layout output, scene hit testing, selection overlays and GPU drawing. Keep the first slice deliberately non-nested if necessary, but provide deterministic clipped-link/image/text regression fixtures. Then extend nested scroll roots and CSS stacking/z-index in separate proof-backed slices, preserving the macOS renderer's transform-only redraw fast path.

### 5. Navigation/page lifecycle beyond compiled-in fixtures

Build a small typed navigation/controller seam above the existing fixture resolver, then add explicit URI resolution and safe allowed-scheme handling with tests for fragments, relative URLs, rejection, history, redirection policy and stale generations. Only add bounded asynchronous fetch/worker integration with independent payload/concurrency/cancellation budgets and appropriate security constraints; never assume general HTTP(S) access is already supported. Avoid coupling the `acro-image` decoder to networking.

### 6. Remaining Pareto and rendering work

After interaction reliability is demonstrated, optimize adversarial active-formatting marker-aware signature lookup using deterministic before/after workloads, bounded table `rowspan` and intrinsic sizing, fuller HTML/CSS text/inline fidelity, immutable image snapshot overhead, actual tab lifecycle memory release and incremental invalidation. Maintain representative HTML page screenshot/CPU traces alongside focused unit tests. Cross-platform support stays unverified until run.

## Stop reason and precise first next action

This review ends because PR #13 is ready for human final-head checks/merge and the reviewer environment cannot compile the follow-up code or exercise a macOS window. The review commits, measured author evidence and current limitations are recorded above. **First next action:** run the exact final-head local commands and check the new image-drag redraw regression. After merge and any new work authorization, begin Phase 1 with the CPU replay matrix and macOS interaction verification harness, and proceed continuously through every feasible stage without routine reviewer check-ins. Always hand over an updated `docs/agents/NEXT_AGENT_PLAN.md` explaining actual completion, what failed, why work stopped and the next exact action.
