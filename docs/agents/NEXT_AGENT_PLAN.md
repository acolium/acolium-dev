# Next Agent Plan — PR #12 Review and Interactive Browser Follow-through

Date: 2026-10-18

## Repository state, scope and fixed invariants

- Repository: `acolium/acolium-dev`. Existing authorized [PR #12 — Add interaction foundation and runtime cost evidence](https://github.com/acolium/acolium-dev/pull/12), branch `codex/interaction-next-2026-10-18`, based on `main` at `9cb248dd5052b98aa88599b7a7289d14f5862868` (merged PR #11).
- Initial review head: `0440592e34d7d46a4fb5063a590040ec99052e83`. Reviewer corrections: `77f334b8efb41268c21f97e9c8797518794f2d23` fixes misleading successful-alt-copy diagnostics; `686a22a93405586c222ea484ffa20c425aae6e0a` removes project-level documentation and evidence drift. This document is the final review handover commit.
- **Do not merge PR #12.** Human performs the final check and merge. No new PR without explicit human authorization. No hosted CI or `.github/workflows` changes.
- Work through feasible phases as **one continuous task**; do not pause for routine decisions or approval. Use the repo's existing contracts, smallest durable solution and deterministic evidence. Human input is reserved for true external/credential, security-policy, destructive, product/legal or PR/merge authorization blockers.
- Preserve platform-neutral DOM/style/layout/paint/scene/controller separation; safe Rust except tightly scoped native/GPU boundaries; compact identity and bounded resources; full UTF-8/grapheme/shaped-cluster preservation; scene generation and navigation cancellation; demand-driven frames; macOS as the *only* runtime-verified platform and only at historical evidence heads.
- Only claim Pareto CPU/memory changes with before/after representative evidence and unchanged functional behavior. Distinguish unique owned payload, shared `Arc`, hash/allocator overhead, RSS, GPU/driver reservation and cold-path sampled buffers; do not conflate them.

## Review finding and code change

The PR adds a backend-neutral `acro-interaction` crate (pointer link activation, keyboard link focus, text caret/selection, copy, atomic image selection and alt-text fallback); macOS winit pointer/key conversion and `pbcopy` adapter; DOM-order paint/hit regions; and cheaper nested-whitespace lookahead. `ImageResources` snapshots now share `Arc<str>` source-name allocations between maps, while each snapshot still owns a separate hash table. Deterministic benchmarks expose adversarial active-formatting scans rather than hiding their cost.

This review confirmed that the clipboard branch in `crates/acro-platform-macos/examples/native_render.rs` could print **“selected image has no alt text”** after `pbcopy` successfully copied its alt text. The `77f334b` commit separates the success/error case from the missing-fallback case. No renderer, page/scene identity, URL policy, buffer bound or event protocol was changed. Source-level reasoning supports the correction; it has **not been compiled or executed in the reviewer environment**.

No other defect was established with sufficient proof to justify an untested broad interaction rewrite in this review environment. Remaining explicit limitations include:

- The native example is a nine-frame capture/smoke harness that exits after its captures; wired input handling is **not** a persistent interactive browser demonstration.
- Link activation currently returns/logs a raw typed `NavigationRequest` with scene generation; it does **not** resolve, authorize, fetch or navigate to a destination. A logged request must not be described as clicking through to a loaded page.
- Selection relies on shaped clusters/grapheme and DOM text/source identities, with tree-order paint/hit references; incomplete CSS stacking, overflow clipping and nested scroll roots limit real-site hit accuracy. Clipboard bitmap export and VoiceOver are not implemented.
- `LinkInteractionController::focus_next_link` and scene hit traversal are linear over retained hit regions; caret navigation currently visits scene text stops for keyboard moves, potentially proportional to all glyph clusters. No allocator/RSS or worst-case input-latency proof accompanies this behavior.
- `pbcopy` is a synchronous child process in the macOS adapter; avoid claiming bounded UI latency on very large selections until measured or the adapter's execution model is improved.
- Active-formatting distinct-entry benchmark exhibits material synthetic scaling; its three-equivalent-entry cap is *not* a global time/length bound.
- Snapshot shared source-name payload measurement does not remove per-snapshot hash-map/container overhead or prove full-process RSS savings.

## Verification provenance and exact final-head gate

The author executed `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` and `./scripts/render-smoke.sh` at executable implementation commit `47cd62f`. Recorded focused tests at that head: HTML 52, engine 17, interaction 23, image 9, paint 7, scene 8. Historical synthetic measurements: inline mixed workload median 674.159 µs/layout (not evidence of a gain); 64-image snapshot history reduces unique source payload from 8,519,680 to 262,144 bytes via shared strings, excluding map/allocator overhead; distinct formatting entries show increasing cost over 64–2,048 entries. Do not extend those measurements to reviewer edits.

The author attempted `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh`, but LaunchServices returned `NSOSStatusErrorDomain -10822` before capture. **No current-head native pixel, live-window gesture, clipboard or navigation result exists.** Windows/Linux remain unverified.

The reviewer environment has no `cargo`/`rustc` or macOS/Metal execution. Therefore first run this on the **exact final PR head** before the human merges:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-interaction
CARGO_NET_OFFLINE=true cargo test -p acro-engine
CARGO_NET_OFFLINE=true cargo test -p acro-paint
CARGO_NET_OFFLINE=true cargo test -p acro-scene
CARGO_NET_OFFLINE=true cargo test -p acro-image
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos
CARGO_NET_OFFLINE=true cargo bench -p acro-image --bench snapshot_history
CARGO_NET_OFFLINE=true cargo bench -p acro-html --bench active_formatting
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

On an actual macOS host also try `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` and a separately designed manual interactive harness. No automatic baseline regeneration to conceal changes. If the host cannot launch, finish all safe CPU/platform-neutral work and explicitly identify the unavailable native acceptance, not an invented passing result.

## Clear next goal: turn the interaction substrate into **usable** navigation and selection

**Target:** a user can open a simple local HTML page in a persistent macOS window, click a link to an explicitly authorized in-memory/fixture page, select/copy text, select an image, use keyboard focus and maintain correct hit behavior across scroll, without parsing/layout on every pointer move. Prove CPU behavior first; require actual macOS verification for native UI claims. Avoid a full networking/JS/URL implementation as a prerequisite.

### Stage 0 — resolve exact final-head verification
Run all commands above and investigate any failing tests, Clippy, native artifacts or diffs before merge. A Rust check error is an actionable blocker; a LaunchServices problem blocks only live macOS evidence.

### Stage 1 — persistent, locally interactive macOS demo
Keep native renderer smoke/canonical capture logic immutable; create a **separate** opt-in interactive example or launch mode that does not exit after nine frames, while reusing existing `acro-interaction`, frame descriptors and `acro-platform` event contracts. Support real link hover/press/release, link outline, text selection highlight, atomic image selection and user-triggered copy. Add CPU-level event replay for identical actions and instrument redraw/render work: unchanged hover/caret updates must not trigger full DOM/style/layout rebuild or unbounded allocation. The demo is not a production browser shell. Never infer native pass from CPU-only tests.

### Stage 2 — safe, deterministic hyperlink activation and navigation
Build an explicit navigation service above scene/interaction: resolve `href` only against a trusted page URL/base, handle fragments and relative paths, reject `javascript:`, `data:`, file access and other unexpected schemes until policy is authorized, and permit only a documented HTTP(S) or fixture scheme subset. For an offline demo, route explicit fixture URLs to a bounded in-memory second page and record history/Back (in-memory only). Keep press/release gestures, drag suppression and scene-generation cancellation. Do not blindly launch system browsers or execute scripts. Test same-node links, overlapping images, scroll/resize/2× scale, stale navigation, malicious URL variants and keyboard Enter. Then prepare typed boundaries for eventual async real networking.

### Stage 3 — selection fidelity and clipboard UX
Harden source/glyph-grapheme mapping across ligatures, mixed RTL/LTR runs, combining marks/emoji ZWJ, copy across nodes and line breaks, collapsed spaces, double/triple-click word/paragraph selection if supported, and copy semantics for linked images. Keep selection anchor/focus directional, normalized DOM copy order, and generation safety. Add text/image hit regression cases at overlap/clip edges, fallback/broken images and page changes. A copied image should use a bounded native bitmap clipboard format only when actually supported; do not claim alt-text fallback is image copying.

### Stage 4 — keyboard focus, accessibility semantics and input performance
Define link focus traversal and its behavior at ends (including chrome/viewport focus policy), Enter/Tab/Shift+Tab, Escape, home/end and shift-extend across text, pointer cancel on blur/tab discard, gesture scroll/zoom changes and IME boundaries. Expose minimal semantic roles, link labels, selection state and focus events for a future macOS accessibility bridge without claiming VoiceOver support early. Benchmark pointer-hit, drag, key navigation and copy on 1k/10k+ text fragments and overlapping boxes; instrument input latency distribution and retained interaction buffers. Optimize hot paths only with before/after measurements; avoid permanent per-glyph nodes or unbounded indices. Investigate synchronous `pbcopy` UI blocking for large copies.

### Stage 5 — interaction-aware paint/scroll correctness
Add visible clipping and scroll containers as needed for correct hit/selection coordinates; then extend DOM-order painting toward CSS stacking order, layers and z-index with deterministic overlap tests. Preserve scene/GPU separation, compact hit records, and scroll transform-only fast path. Test offscreen/non-hit content, positioned elements, image links, selection overlay order and display scale.

### Stage 6 — robustness/performance debts after visible interaction works
Address active-formatting signature lookup scaling with marker-aware semantics, deterministic repeated-equivalent/distinct/marker-churn fixtures, before/after CPU/capacity measurements, and no global list cap. Continue measured snapshot table overhead reduction only if sharing improvements do not complicate immutable identity. Advance bounded image/URL work, sparse table rowspans, parser conformance, and actual tab resource-release/pressure policy. Keep actual user-visible interaction functioning after every commit.

## Permanent agent operating contract and stop reason

All phases are one continuous autonomous engineering program, not separate approval gates. Fix the smallest high-confidence issue, add exact regression, run before/after checks, inspect docs/evidence drift, commit a single concern, then continue. Never request routine reviewer architectural choices, change baseline pixels to hide a defect, add hosted CI, copy GPUI/egui code/dependencies, create a new PR or merge without authorization.

**Why this handover stops:** PR #12 review has completed source-level inspection, a focused native diagnostics correction and doc-drift cleanup, but the reviewer cannot run Rust or the macOS app. The first next action is the exact-head offline gate above; the next implementation assignment begins with the persistent interactive demo, safe offline navigation and clipboard/selection behavior. The human retains merge authority. Always commit a newer `NEXT_AGENT_PLAN.md` before the next stopping point, including status, remaining evidence and the exact first action.
