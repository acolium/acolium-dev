# Next Agent Plan — PR #14 Review and Interaction Verification

Date: 2026-10-18

## Authority, current branch and review boundary

- Repository: `acolium/acolium-dev`; existing authorized PR: [#14 — Add fixture interaction verification coverage](https://github.com/acolium/acolium-dev/pull/14). Work **on that existing PR only** until the human reviews and merges it.
- Branch: `codex/interactive-followthrough-2026-10-18`. Base: merged PR #13 on `main` at `1584d309f5c8cf74260fd5593bde19810e8529be`.
- Original review head: `9cf6ec2388c8d57ab9aace5dbda9a7eb8575efd5` (3 author commits). Reviewer commits: `6cbbade06d033d6e6c5c5e76c3ad032af72308ed` (refresh diagnostic targets after navigation/scroll), `96259d4c1b40dcb9e1b768cd1dec005f4c2afdc7` (normalize import formatting), `ab8e80a58cc50aed682088a78b44bc71b22d2d92` (pin image alt payload at 18,432 bytes), and `9f4ace0a5f0d43d1968ee5d29c93071f7fe9aa08` (documentation/evidence correction). This document is the final handover commit on the same PR.
- The human performs the final check and merge. **Do not merge, rebase without a reason, introduce hosted CI, or create another PR** without explicit user authorization. Never silently change the current PR's base to a different branch. The next implementation assignment begins after merged-main verification and only on an authorized branch/PR workflow.
- Execute all feasible phases in this plan **continuously**, one coherent concern/commit at a time, without ordinary approval checkpoints. Ask only if truly blocked by missing essential credentials/tooling for all remaining work, significant unapproved security/product policy, destructive action, or authorization to create/merge a PR.

## Implemented PR #14 slice and correctness review

The author expanded deterministic `interactive_demo` CPU event replay for image drag while a link is hovered, scroll and Back overlay invalidation, scene replacement during a pending gesture, pointer leave/focus loss, physical 2x scale conversions, and Shift-click selection/copy. The author also added an opt-in `--verify-interactions` diagnostic mode that logs input event counters, hover/focus/selection and overlay revision, redraw/rebuild decisions, page generation, scroll offset, plus known logical window click targets. Diagnostic state uses fixed saturating counters and no unbounded persistent log vector; normal demo mode does not emit the per-event diagnostic stream. It is not a native end-to-end acceptance test.

The reviewer found the printed **target coordinate map went stale after page/fixture navigation and scrolling**, because `print_verification_targets` ran only on window resize. Review commit `6cbbade` saves pre-event scene generation/scroll and refreshes the map whenever the page scene or scroll changes, as well as on resize. Ordinary pointer movement does not reprint the target list. A CPU unit regression pins those trigger decisions. `96259d4` normalizes import formatting. The review also corrected a wrong benchmark/test description: the new long-alt string `"image description ".repeat(1_024)` is **18,432 bytes (18 KiB)**, not 16 KiB. `ab8e80a` pins that exact payload in the test; `9f4ace0` updates README, architecture, roadmap, macOS, testing and interactive-demo evidence. This review did not establish another blocking defect in the bounded code subset.

The fixture demo still supports only two compiled-in pages and 16-entry history, with a deliberately restrictive allowlist for links and fragments. No untrusted general URL transport, JavaScript, file/network I/O, browser tabs, bitmap clipboard or full CSS stacking/clipping is implied. Scene/node references are generation-scoped and gestures cancel across page rebuilds. HTML/style/layout work must not run on pointer moves or transform-only scroll. Image selection remains atomic; alt-text copy is not image bitmap copy.

## Historical evidence, exact final-head gate and provenance

The **author**, on the pre-review implementation head, recorded:
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed (workspace tests, format, strict Clippy, no hosted CI).
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo`: **15 passed**.
- `CARGO_NET_OFFLINE=true cargo test -p acro-interaction`: **27 passed**.
- `CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene`: **32 passed**.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed the checked-in trace.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine RGB pixel baselines, with no tracked capture regeneration.
- `cargo bench -p acro-interaction --bench input_workload` recorded synthetic 10k-region pointer-miss median 20.584 µs, full drag 13.334 µs, first ArrowDown 16.292 µs, 16-key warmed ArrowDown 9.375 µs, and 80,000 bytes of caret-index capacity. These are workload-specific; no allocator/RSS/native input latency speedup is claimed.

The author tried direct diagnostic-mode and a temporary macOS app-bundle launch. The direct process hit LaunchServices/HIServices failures; the app was registered as running, but the CUA accessibility/screenshot bridge timed out. **No native hover/click/drag, actual Command+C, Back, or user-gesture acceptance result exists.** The renderer's nine passing pixel captures verify *different* behavior.

The reviewer environment has no Rust/Cargo toolchain and cannot access a working macOS window. Reviewer source commits were not compiled/executed. Thus the expected additional target-refresh demo test and alt-payload assertion must be checked at the **exact final PR head** before the human merges:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

On an accessible macOS user session, separately launch `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions` and use the *current* printed logical targets after link navigation, fragment scrolling, window resize and Back. Verify events, overlays, copy, generation, scroll and rebuild counters. Capture exact outcome, platform/hardware and any UI automation limitation. Do not regenerate pixel baselines to suppress unexpected differences. Native launch trouble blocks **native UI evidence only**; keep completing safe platform-neutral tasks without waiting for reviewer answers.

## Clear next goal

**Goal:** make Acrolium's interaction foundation demonstrably usable for basic HTML text/image selection, hyperlink clicking, keyboard focus and fixture navigation, with correct clipping/overlay behavior and bounded memory/latency. Do not divert into parser-only/table-only work before these user-visible interactions are reliable.

**Invariant set:** preserve modular Rust engine/scene/GPU boundaries, scene-generation safety, URL policy outside scene, compact hit IDs, Unicode grapheme/shaping cluster boundaries, logical copy order, no unbounded per-move heap allocations, demand-driven redraw and transform-only scrolling. Keep CPU memory, GPU/accounted/driver bytes, process RSS and synthetic metrics distinct. No new permanent per-character objects or uncapped history/cache. Every performance improvement needs a measured before/after workload plus unchanged function and stable retained capacities.

### Stage 1 — exact-head acceptance and interaction gesture replay

First execute the final-head test commands above. Then extend the `DemoModel` event replay to cover real click coordinates after a fragment jump, after navigation/Back, after scale/scroll and after focus loss; prove diagnostic target-map predicates match generation/scroll transitions. Assert redraw intent, four-rectangle outlines, overlay revision, controller selection, clipboard text, hit precedence and unchanged pipeline rebuild count for pointer-only events. Test long alt content with explicit 18 KiB size (and bounded peak allocation when measuring), text selection across inline wrappers and mixed RTL/LTR, and offscreen target rejection. Check linked images: short click navigates only through an allowed fixture; drag selects without unintended navigation. Record executed regression counts and exact commit SHA.

### Stage 2 — robust keyboard selection and accessibility semantics

Check Tab/Shift+Tab, Enter, Escape, Home/End, arrow/Shift movements at both line ends, image-linked activation, caret source-boundary stability, cancellation on blur/scene rebuild, and clipboard success/failure. Avoid double-click word selection until the platform provides an explicit click-count/timing contract. Expose testable semantic role/label/focus/selection information in a platform-neutral object that can later back an accessibility bridge; do not claim VoiceOver until its actual adapter is implemented and tested.

### Stage 3 — interaction-visible clipping and scrolling

Add a minimal standards-grounded `overflow: hidden` block-clipping slice, with clipping consistently applied to background/text/image draw commands, link/image/text hit areas and selection overlays. First pin a non-nested bounded subset using CPU trace/hit regressions; then handle nested clips/scroll roots, positioning and z-index in measured separate slices. A visually clipped target must not remain clickable, and a selection highlight must never paint outside the same clip. Preserve existing macOS exact-pixel evidence except for intentional reviewed fixture additions.

### Stage 4 — input latency, memory and event loop costs

Benchmark pointer misses, dense overlaps, long single-line shaped and mixed bidi text, keyboard carets, large selections/copy, scroll and 1k/10k/100k text-hit regions. The existing lazy sorted caret index retains one `usize` per region and accelerates short lines; a single long line still incurs region/cluster scans. Measure index-build cost at first keypress, memory high-water and scene replacement/shrink, selection rect capacities, optional logging overhead, allocator/RSS and p50/p95/p99 when available. Only add a compact spatial/per-line index if actual representative data justifies CPU and retained bytes, with no input correctness compromise.

### Stage 5 — bounded navigation and page lifecycle

Separate the existing allowlisted offline fixture resolver from a production navigation service. Before network access, define a typed policy for relative href, fragments, allowed schemes, origin, redirects/history and stale navigation generations with negative security regressions. When authorized to add network capability, impose streaming body/encoded/decoded/concurrency limits, cancellation on navigation/discard, and a bounded cache. Do not mix HTTP handling into `acro-image` or trigger OS handlers for raw hrefs.

### Stage 6 — further Pareto rendering/parser and memory work

Continue active-formatting marker-aware signature lookup cost with benchmarked distinct/equivalent/marker-churn cases, sparse table rowspans and sizing, CSS text/inline conformance, image snapshot hash-table overhead and tab memory-pressure release. Preserve representative page rendering tests and interaction smoke through every stage. Do not claim general web compatibility or Windows/Linux runtime until actually verified.

## Stop reason and next exact action

The current reviewer pass stops at an open PR #14 because the user retains final verification/merge control and this reviewer runtime cannot execute Rust/macOS tests. The focused target-map refresh and exact long-alt test-size pin, plus repository-wide drift corrections, are committed on the PR; the author’s earlier checks are historical. **First next action:** run the exact final-head local acceptance gate, investigate any failing check, and only then have the human merge. After merge/authorization, begin Stage 1 CPU and native interaction acceptance and continue all feasible stages without routine approval questions. At each eventual stop, commit a replacement `docs/agents/NEXT_AGENT_PLAN.md` with exact head, evidence, blockers, why stopped and the next action.
