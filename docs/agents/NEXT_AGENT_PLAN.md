# Next Agent Plan — Actual HTML Page Rendering

## Current execution state (2026-10-16)

- Repository: `acolium/acolium-dev`.
- GitHub PR #2 is closed and merged at `3fbc93e4bfe5215b53abf155633eb19a1548b775`; the live GitHub query and local `main`/`origin/main` resolve to the same commit.
- Working branch: `codex/html-rendering-vertical-slice`, created from latest `main` at `3fbc93e4bfe5215b53abf155633eb19a1548b775`. The implementation and performance handover are committed; this refresh is a docs-only commit.
- Current-run commits: `7a254c4 style: apply initial author CSS rules`; `b07d0b0 perf: record native rendering phase metrics`; `fae8db5 docs: record rendering performance handover`.
- The user explicitly authorized submitting this completed branch as a PR. After submission, wait for reviewer review and merge to `main`; do not begin the next implementation target while the PR is unmerged.
- The completed vertical slice now covers image sizing, link styling/hit metadata, the initial embedded author-CSS subset, and native performance/resource accounting. Stage 12 is instrumented for the renderer behavior that exists; actual Unicode shaping is still absent.

The original PR #2 review record below is retained as historical context. The rendering stages that follow remain the active engineering roadmap.

## Original PR #2 review state (historical)

- Repository: `acolium/acolium-dev`.
- Current review branch: `codex/next-agent-plan-phase1`.
- Existing pull request: PR #2 — `Phase 1 baseline and deterministic CPU rendering checks`.
- PR base: `main` at `849c0928ae92cf2bfe092a9457e876a5978ebece` when this review began.
- Head immediately before this handover commit: `6dcbc5840b2842efcbb54ba3f92f8c85c37b1808`.
- PR #1 is already merged.
- Do **not** create another pull request unless a human explicitly instructs you to do so.
- Hosted CI remains forbidden unless a human explicitly authorizes it.

If PR #2 has been merged when you start, re-read current `main` and create/use an appropriate local work branch for implementation, but do not publish a new PR without explicit human instruction. If PR #2 is still open and the human explicitly assigns you work on it, continue on its existing branch rather than opening another PR.

## Original PR #2 review target (historical)

Review PR #2 for correctness, robustness, runtime-performance implications, and memory effectiveness; repair issues that can be justified without emulator/device verification; then leave the next agent a rendering-first execution plan that minimizes reviewer back-and-forth.

## Review findings and completed corrections

The original PR had strong local evidence before review: workspace formatting/check/test/clippy had passed, the 20,000-level traversal test passed, and the checked-in CPU trace matched repeatedly.

This review then found and corrected the following issues:

1. **DOM ancestor-cycle hole.** The PR rejected self-parenting and text parents, but an unparented ancestor could still be appended beneath one of its descendants, creating a cycle. Such a cycle could make style/layout traversals non-terminating.
   - Added allocation-free cycle rejection before mutation.
   - Preserved an O(1) fast path for newly created leaf nodes, which is the normal HTML-parser case.
   - Added a regression test that verifies links remain unchanged after rejection.

2. **Duplicate inter-word text measurement.** The layout hot path measured the same space twice when a word remained on the current line.
   - Reused the already-computed width.
   - Added a counting measurer test binding the expected call count.
   - Intended output geometry is unchanged.

3. **Entity decoding copied the whole string repeatedly.** Any text/attribute containing `&` passed through five chained `replace` calls.
   - Replaced this with a single forward decoding pass for the exact same currently supported named references.
   - Added coverage proving generated entity-looking text is not decoded a second time and unknown references are preserved.
   - Kept the behavior intentionally narrow; full WHATWG character-reference behavior is still future work.

4. **Start-tag name double allocation.** The parser lowercased into a `String` and then passed `name.as_str()` into the DOM, forcing a second owned copy.
   - Compute the void-element flag first and move the existing `String` into DOM ownership.

5. **End-tag transient allocation.** Every closing tag allocated a lowercased `String` only for comparison.
   - Tokenization now exposes the source byte span and compares with normalized open-element names using ASCII-insensitive comparison.
   - Added mixed-case closing-tag coverage.

6. **Consecutive `<br>` elements collapsed.** Generic `break_line()` intentionally did nothing for an empty line, so `a<br><br>b` produced only one line break.
   - `<br>` now establishes an empty line box from injected text metrics when needed and then flushes it.
   - Added deterministic coverage expecting `b` two line-heights below `a` with the fixed measurer.

7. **Native text rendering boundary was incomplete and undocumented.** `DisplayCommand::DrawText` contains only a DOM `NodeId` + byte range, but `GpuRenderer` receives only `Scene`. A GPU backend therefore cannot recover characters without violating the architecture by depending on the DOM.
   - Documented this explicitly in `docs/architecture/03-render-pipeline.md`.
   - The next vertical slice must introduce a self-contained text shaping/resource boundary above the GPU layer rather than passing DOM ownership into GPU/platform code.

## Review commits added to PR #2

- `556deacf97a2dc6f9e378d195d60b36210d5f9a4` — `dom: reject ancestor cycles`
- `c5a2f8975b1e1941b0321f7235894eb74dc57c0f` — `layout: avoid duplicate space measurement`
- `fe4f760497542b1e0bdea2c4e31c9536abfcd3c3` — `html: decode named entities in one pass`
- `866907dff502d4f4a70f79af502d8020b7dceae6` — `html: simplify named entity matching`
- `b43f6a025424b4b623b70183ada06529ca83d308` — `html: reuse start tag name allocation`
- `b66ec0f83b9f27d7f87cafa09ebe3d7cea688bd3` — `layout: preserve consecutive br line breaks`
- `bffaebfc5ed3d760733663ba2ce34dca75aced67` — `html: avoid end tag name allocation`
- `6dcbc5840b2842efcbb54ba3f92f8c85c37b1808` — `docs: record text rendering resource boundary`
- This handover is committed separately after those review commits.

## Verification actually performed in this review session

- Read PR #2 metadata, full changed-file list, PR patch, current branch files, existing handover, architecture notes, performance rules, and local verification scripts.
- Confirmed there were no existing PR conversation comments or submitted reviews requiring resolution.
- Compared `main...codex/next-agent-plan-phase1`; branch remained ahead of and not behind `main` during review.
- Re-read each high-risk modified area after changes: DOM links, HTML tokenizer/decoder, layout line-flow logic, trace script, scene/GPU contracts, and rendering architecture.
- Confirmed no hosted workflow/CI file appeared in the PR changed-file set.
- Confirmed the review changes do not intentionally alter `tests/fixtures/basic.trace`: the fixture has no `<br>` and the parser optimizations preserve existing semantics. This is a source-level expectation, not a runtime claim.
- Confirmed all newly added runtime changes are platform-neutral and require no emulator/device to exercise.

## Verification that could not be performed in this review session

The current reviewer execution environment has no `rustc` or `cargo`. A direct toolchain download attempt also failed, and package-index refresh was unavailable. Therefore the review commits above were **not** compiled or executed in this session.

Do not infer that the final PR head is green solely from static review. Before merge, run at minimum on a Rust-capable checkout:

```sh
./scripts/check-local.sh
./scripts/render-smoke.sh
cargo test -p acro-dom
cargo test -p acro-html
cargo test -p acro-layout
```

The earlier PR implementation had passed those classes of checks before these review commits were added; that earlier evidence must not be misrepresented as verification of the later head.

No native macOS window, Metal surface, screenshot, GPU resource lifetime, allocation benchmark, or cross-platform runtime verification was possible here.

## Before/after review observations

Before review:

- invalid self/text DOM parents were rejected, but ancestor cycles remained possible;
- every normal inter-word layout gap could call the text measurer twice;
- named-reference decoding used five whole-string replace passes;
- start tags copied their normalized name into DOM again;
- end tags allocated normalized names only for matching;
- consecutive `<br>` elements did not preserve an empty line;
- CPU text commands could not independently reach the GPU because scene text resources were not defined.

After review:

- safe DOM mutation cannot create the identified ancestor cycle through `append_child`;
- the parser fast path for newly created child nodes remains constant-time with respect to ancestor depth;
- inter-word space measurement is reused;
- the existing named-reference subset decodes in one forward pass;
- start-tag normalized names transfer ownership instead of being copied;
- end-tag matching no longer needs an owned normalized name;
- consecutive `<br>` line breaks have explicit deterministic coverage;
- the architecture now states the exact text-resource boundary that must be solved for real native rendering.

## Known limitations that remain after PR #2

- HTML parsing is still a deliberately small subset, not a WHATWG tree builder.
- Character references are not complete: numeric references, the full named table, context-sensitive semicolon handling and replacement/error rules remain.
- CSS author styles do not exist yet.
- Block/inline layout is intentionally primitive: no real inline formatting context, box model, line-height property, margin collapsing, positioning, flex/grid/tables, overflow or scrolling.
- Text uses an abstract measurement callback only; there is no shaping, bidi, font fallback, glyph resource, selection or caret model.
- `DrawText` is still diagnostic, not self-contained for GPU consumption.
- No native AppKit window or Metal renderer exists yet.
- The current CPU trace uses Rust `Debug` representations; useful for development regression checking, but not a permanent stable interchange format.
- The browser canvas/background propagation rules are not implemented; do not fake this by stretching the body layout box to viewport height.
- There is no actual screenshot/frame-capture path yet.

---

# Next bounded target: render a real HTML page

## Clear end condition

The next agent's primary target is **not another parser-only increment**. The target is a continuous vertical rendering slice in which `tests/fixtures/basic.html` is visibly rendered in a real macOS native window through Acrolium's own pipeline, including readable text, background painting, presentation through Metal, deterministic frame capture, resize handling and backing-scale handling.

Do not stop after merely opening a blank window, clearing a drawable, drawing rectangles, or producing a CPU trace. Those are intermediate checkpoints, not approval points.

After the first basic fixture renders correctly, continue autonomously into additional HTML/CSS visual capability as described below until a genuine environmental/specification blocker prevents safe progress.

## Rendering invariants

Preserve all of these throughout the work:

1. **GPU code never depends on DOM/HTML/CSS ownership.** Scene resources must be sufficient for rendering.
2. **No per-word source-string clone merely to make text drawable.** Shape/reference data once and share compact resources.
3. **Unsafe Rust remains isolated to the smallest macOS/Objective-C/CoreFoundation/Metal/CoreText FFI modules.** Every unsafe block documents lifetime/thread/ownership assumptions.
4. **The CPU pipeline remains deterministic and inspectable.** Existing trace changes require explanation.
5. **Every rendering change has before/after evidence.** Prefer pixel/frame capture once available.
6. **Caches are bounded.** Glyph/image/GPU resource caches must have observable capacity/eviction or explicit trim behavior.
7. **Static unchanged scenes should not perform avoidable repeated shaping, allocation or full resource upload each frame.** Measure once instrumentation exists.
8. **Logical CSS pixels stay separate from physical pixels/backing scale.** Never bake Retina scale into DOM/layout values.
9. **Resize and scale changes must not leak surfaces/textures/atlases or retain obsolete large resources indefinitely.**
10. **No hosted CI and no new PR without explicit human permission.**

## Continuous execution protocol

Treat every section below as one continuous task. Commit each coherent concern separately, run the strongest available checks, inspect the diff, then proceed immediately to the next reachable concern. Do not ask the user whether to continue from one numbered stage to the next.

If macOS/native execution is unavailable, complete every platform-neutral stage, mock/invariant test, data model and resource-lifetime proof that can be validated without it. Stop only when the remaining work genuinely requires unavailable native runtime evidence, and leave a new handover stating the exact first native command/test to run.

---

## Stage 0 — establish trustworthy baseline

Before editing:

1. Read `AGENTS.md`, `MASTER_AGENT_PLAN.md`, this file, render architecture, macOS contract and testing/performance docs.
2. Confirm whether PR #2 is merged and whether the current branch matches the assignment.
3. Run `./scripts/check-local.sh` and `./scripts/render-smoke.sh` when Cargo is available.
4. Run the new DOM/HTML/layout tests added during review explicitly.
5. Record the exact baseline trace and current memory/performance instrumentation availability.
6. If any review commit fails compile/test/lint, fix each failure in its own commit before starting native rendering.

Do not update a golden trace merely because output differs. Explain the semantic cause first.

---

## Stage 1 — make text scene resources self-contained

This is the first architectural prerequisite for actual rendering.

Introduce a dedicated text shaping/resource layer above `acro-gpu`. A likely long-lived split is:

- platform-neutral text/run IDs and glyph-position data in an `acro-text`-like crate;
- platform implementation of font discovery/shaping/rasterization behind a narrow trait;
- layout consumes shaping/measurement results without learning CoreText APIs;
- paint references shaped-run/resource IDs, not DOM nodes as the only source of drawable text;
- retained `Scene` owns/references everything the GPU needs after the DOM is no longer in scope;
- GPU consumes glyph/resource IDs, positions, colors and transforms only.

Design for future bidi, fallback, Unicode line breaking and incremental invalidation now, without attempting to implement all of them in the first commit.

### Required proof before moving on

Add platform-neutral tests that establish at least:

- a text run produced from a DOM text slice remains render-resolvable from scene resources without giving the GPU the `Document`;
- multiple fragments can reference one underlying shaped/source resource rather than cloning their source strings;
- scene replacement/resource ownership does not leave dangling IDs;
- dropping the parsed `Document` does not invalidate the data required by a retained render scene;
- resource counts/capacities are observable for later memory tests.

Do not solve the current problem by adding `&Document` to `GpuRenderer::render`.

---

## Stage 2 — define the real frame/canvas contract

Before Metal implementation, settle the platform-neutral frame semantics that can be tested without hardware:

- viewport logical size;
- physical drawable size;
- scale factor;
- clear/canvas background;
- scene generation;
- clipping/scissor bounds;
- frame statistics;
- capture/readback result representation.

Implement browser canvas/background painting explicitly. Do **not** distort body/html layout box geometry just to make the viewport white. Keep layout geometry and canvas/background propagation as separate concerns.

Add tests for zero/negative/clamped surface sizes, scale conversion, viewport background commands and scene-generation behavior where relevant.

---

## Stage 3 — native macOS application/window lifecycle

Create/complete a macOS-specific backend in separate crates/modules rather than placing Objective-C/Metal calls in engine crates.

Implement continuously:

1. process/application initialization;
2. AppKit event loop;
3. native window creation and destruction;
4. content view/layer ownership;
5. close/redraw events;
6. backing-scale notification;
7. resize notification;
8. redraw scheduling without a busy loop;
9. safe shutdown and resource release.

Use GPUI/egui only as architecture/source-study references as permitted by project policy; do not copy their code, comments, private symbols or shaders.

### Native lifecycle verification

On macOS, verify repeatedly:

- open → redraw → close exits cleanly;
- repeated resize does not crash;
- move between scale factors/displays updates physical size correctly when available;
- no runaway CPU usage while idle;
- no redraw storm without invalidation;
- repeated open/close does not monotonically retain window/surface resources.

Do not pause after achieving window creation.

---

## Stage 4 — Metal rectangle pipeline

Implement the smallest retained Metal path capable of consuming Acrolium scene geometry:

- device and command queue ownership;
- `CAMetalLayer`/drawable ownership;
- render-pass creation;
- resize-safe drawable dimensions;
- vertex/index or instanced quad strategy chosen with measured future scalability in mind;
- solid-color rectangle rendering;
- clipping/scissor foundation;
- presentation;
- frame statistics wired to actual uploads/submissions.

First render the page/canvas background and block backgrounds from `basic.html`.

Do not stop here; rectangle rendering is only the checkpoint before text.

---

## Stage 5 — macOS font discovery, shaping and glyph raster resources

Implement the macOS text backend behind the platform-neutral text contract.

Use system text APIs through tightly isolated Rust FFI as needed. The first implementation must support the characters in the basic fixture, but its ownership model must be extensible to fallback and Unicode shaping.

Required concerns:

- font identity/key with stable cache semantics;
- requested CSS font size → platform font metrics;
- shaping from Unicode text to glyph IDs/advances/offsets;
- line metrics returned to layout;
- glyph rasterization into alpha/color resources as appropriate;
- glyph atlas page allocation;
- bounded atlas growth/eviction or explicit trim policy;
- backing-scale-aware rasterization without changing CSS layout units;
- reuse unchanged shaped runs and glyphs across frames.

Avoid allocating/rasterizing every glyph on every redraw.

---

## Stage 6 — render text through Metal

Extend the scene/GPU pipeline so text from `basic.html` becomes visible glyph quads/resources.

Success criteria:

- heading and paragraph text are readable;
- spaces/wrapping agree with layout output;
- heading size differences are visible;
- `<br>` behavior including consecutive breaks is visually consistent with deterministic layout tests;
- no DOM access occurs inside GPU code;
- unchanged redraws reuse shaped/glyph resources;
- frame stats reveal when upload work occurred.

At this point the project has crossed from a CPU trace into actual HTML page rendering. Continue rather than asking for approval.

---

## Stage 7 — deterministic frame capture and visual regression

Add a first-class capture path rather than relying only on manual screenshots.

Prefer a deterministic raw RGBA/BGRA buffer plus explicit dimensions/stride as the core artifact. A PNG writer may be layered above it later; do not add a heavy dependency merely for the first capture if a simple deterministic format suffices.

Add:

- capture of the rendered `basic.html` frame;
- a checked-in visual fixture only after the output has been reviewed and explained;
- a comparison tool that reports pixel-difference counts/bounds;
- capture metadata including logical size, physical size and scale factor;
- a way for agents to save current output for human inspection.

For intentional visual changes, preserve the old capture until the difference has been understood. Never blindly replace the golden.

---

## Stage 8 — resize, scale and clipping correctness

Exercise actual rendering at several viewport sizes and scale factors.

At minimum verify:

- narrow viewport causes deterministic text wrapping;
- wider viewport removes that wrap as expected;
- canvas fills the full drawable;
- block geometry does not inherit physical-pixel scaling;
- text/glyph raster quality tracks scale while layout remains in logical units;
- clipping prevents drawing outside the viewport;
- no stale drawable/resource use after resize;
- obsolete large surface resources are released/trimmed.

Add deterministic CPU layout fixtures and native captures for the same viewport sizes so geometry and pixels can be correlated.

---

## Stage 9 — scrolling and tall-document rendering

Once basic static rendering is correct, make the page meaningfully browsable:

- add scroll input events to the platform contract;
- keep scroll offset separate from layout geometry;
- clip and transform scene content efficiently;
- avoid relayout on pure scrolling;
- add a tall HTML fixture;
- verify wheel/trackpad scrolling, bounds and resize interaction;
- instrument whether scrolling can avoid full scene/resource rebuilds.

Do not implement browser chrome/tabs before the document surface itself can scroll reliably.

---

## Stage 10 — grow visible HTML semantics

After the first native page renders, continue adding HTML behavior that visibly improves real pages. Prefer fixture-backed vertical increments in this order unless repository evidence suggests a dependency change:

1. complete numeric character references and then broaden named references;
2. implied `html/head/body` structure and common paragraph recovery;
3. `<b>/<strong>`, `<i>/<em>`, `<small>`, headings and `<br>` with text-style propagation;
4. lists and markers;
5. links with default visual styling and hit-test metadata;
6. basic replaced-element sizing hooks for images.

Every parser/tree-construction increment must have malformed-input fixtures and must not reintroduce recursive traversal on untrusted depth.

---

## Stage 11 — add the first author-CSS vertical slice

Do not attempt the entire CSS platform at once. Add a tokenizer/parser/cascade path whose architecture can grow, then make actual visible fixture pages use it.

A useful first continuous slice is:

- `<style>` extraction;
- type/class/id selectors;
- specificity and source order;
- inherited `color` and font properties;
- `background-color`;
- `display`;
- `font-size`/`font-weight`;
- margin/padding;
- width/height where the current layout model can support them correctly;
- simple units required by fixtures.

Add screenshot/capture fixtures showing each supported property. Keep CSS parsing, selector matching, computed values and layout algorithms separate.

Continue into box model and line-height once the initial cascade is trustworthy.

---

## Stage 12 — performance and memory proof for the first real renderer

Before considering the initial native renderer mature, instrument representative static and scrolling workloads.

Measure at least:

- parse/style/layout/paint duration;
- shaping duration and shaped-run count;
- glyph raster count;
- glyph atlas bytes/capacity;
- scene command/resource counts;
- per-frame uploaded bytes;
- draw/submission counts;
- retained surface/texture bytes where observable;
- allocations or a defensible proxy during repeated unchanged redraws;
- repeated resize memory behavior;
- repeated page reload memory behavior.

Desired direction for a static unchanged page after warmup:

- zero reparse/restyle/relayout;
- zero reshaping;
- zero glyph rerasterization;
- zero or minimal unavoidable heap allocation in the frame path;
- zero full-scene GPU upload if resources/generation did not change;
- bounded retained atlas/scene/surface memory.

Do not claim these goals are achieved without measurements.

---

# Commit and verification discipline for the next agent

For each coherent concern:

1. state the exact invariant being changed/preserved;
2. capture the before failure/output/count;
3. implement only that concern;
4. run targeted tests/checks;
5. run `./scripts/check-local.sh` when Cargo is available;
6. run `./scripts/render-smoke.sh` for CPU-pipeline changes;
7. once native rendering exists, capture before/after frames for visual changes;
8. inspect memory/resource counters when resource ownership changes;
9. inspect the full diff;
10. commit;
11. proceed immediately to the next reachable stage.

Do not combine unrelated formatting sweeps with behavior changes.

## Suggested first files to inspect

- `crates/acro-layout/src/lib.rs`
- `crates/acro-paint/src/lib.rs`
- `crates/acro-scene/src/lib.rs`
- `crates/acro-gpu/src/lib.rs`
- `crates/acro-platform/src/lib.rs`
- `crates/acro-engine/src/lib.rs`
- `docs/architecture/03-render-pipeline.md`
- `docs/architecture/04-platform-scene-gpu.md`
- `docs/platform/macos.md`
- `tests/fixtures/basic.html`
- `tests/fixtures/basic.trace`

## Specific architectural questions the agent should answer in code/tests, not by asking the user

- What exact self-contained text/glyph resource does a retained scene need?
- Who owns shaped runs and how are they invalidated?
- How can multiple fragments reuse one text/font resource without source-string cloning?
- How does glyph-atlas memory stay bounded?
- What information belongs in logical CSS pixels versus physical pixels?
- How is browser canvas background represented without corrupting body box geometry?
- What is the smallest deterministic frame-capture representation?
- Which scene changes require GPU upload, and which redraws can reuse all resources?
- How are resize and scale changes propagated without full application-state coupling?

Choose reasonable internal designs, prove them, commit them and continue. Do not send these questions back to the reviewer unless a truly irreversible product decision is encountered.

## Do not assume

- Do not assume PR #2 review commits have been compiled until the final Rust checks are actually run.
- Do not assume a CPU trace means text is GPU-renderable.
- Do not assume a blank native window or rectangle demo satisfies the rendering target.
- Do not assume CoreText/Metal source that compiles is correct without runtime lifecycle/capture tests.
- Do not assume a screenshot that looks plausible is sufficient; keep deterministic geometry/pixel evidence.
- Do not assume body box height is the browser canvas background area.
- Do not assume cache growth is acceptable because the initial fixture is small.
- Do not assume Windows/Linux implementation has been verified; only preserve platform-neutral contracts for them.

## Current execution record and next bounded target

### Changes and commits

- Added the first embedded author-CSS slice with type/class/id compound selectors, source order/specificity, inheritance, supported text styling, display, block/image dimensions and margin/padding. The CSS fixture now has before/after native captures and a strict-size visual-diff report.
- Added `PipelineMetrics` for parse/style/layout/paint durations and output/resource counts. Added scene, glyph-atlas, WGPU target, vertex-buffer, upload, draw and submission accounting to the native renderer.
- Added a repeated same-size reload measurement that reparses, replaces the retained scene and renders through the same Metal/WGPU renderer 16 times. The harness asserts retained scene and renderer capacities remain stable.
- Strengthened native smoke checks for a warmed unchanged redraw (zero upload, rebuild, text commands and glyph rasterization) and a pure scroll (16-byte transform upload, with no rebuild/text/glyph work).
- Captured all nine native frames and JSON sidecars, refreshed `performance/native-run.json`, and verified each generated PNG matches its checked-in counterpart byte-for-byte.
- Commits created for this continuation: `7a254c4` and `b07d0b0` above. No push or new PR was made.

### Verification performed

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed after the final Rust changes. This ran formatting, workspace checks, unit/doc tests, clippy with warnings denied, and the no-CI guard.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; the CPU trace matched its fixture.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed on macOS 14.7.1 arm64. It captured nine frames, validated all metadata equations and fixture dimensions, exercised the 16 reloads, and refreshed the checked-in JSON evidence.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- PR #2 was rechecked against GitHub and remains merged at `3fbc93e4bfe5215b53abf155633eb19a1548b775`.

### Before/after observations

- The CSS baseline displayed default text and the paragraph that is now hidden. The styled capture changed `110,997/1,040,000` pixels (`10.6728%`, threshold 8); MAE was `4.9276`, SSIM `0.910154`, and edge F1 `0.430839`. The panel, colors, text styles and hidden content account for the expected difference.
- In the recorded native run, the warmed unchanged redraw uploaded `0` bytes and reported no scene/text/glyph work. The 120-pixel scroll uploaded `16` bytes and also reported no scene/text/glyph work.
- Sixteen CSS reload-and-render cycles took `233,555,042` CPU nanoseconds in total. Scene storage stayed at 36 commands/capacity 218 and 13 text resources/213 source bytes. Glyph-map capacity stayed at 112 entries, CPU vertex scratch at 442,368 bytes, and renderer-accounted GPU capacity at `8,390,488` bytes before and after the cycle.
- For the eight scene-building captures, this single instrumented run measured parse at 25.7–60.7 μs, style at 10.9–90.1 μs, layout at 0.279–5.977 ms, paint at 1.1–4.3 μs, scene rebuild at 1.13–19.11 ms, and the per-codepoint renderer path at 0.92–8.13 ms. These are observations, not benchmark guarantees.

### Verification not performed and known limits

- The macOS renderer still processes codepoints with `ab_glyph`; it does not perform Unicode shaping. Therefore shaping duration/run count are not measured, and complex scripts, bidi, fallback and broad Unicode behavior remain unverified.
- Timings are from one instrumented run and include timer overhead. Allocator counts, GPU execution time, process RSS, WGPU/driver metadata, retained native surface memory, idle CPU use, repeated window open/close cycles, and many-cycle resize oscillation were not measured.
- GPU bytes are the renderer’s accounted fixed atlas, active offscreen target, transform uniform, document vertex buffer and presentation blit vertex buffer. They are not a driver/process memory measurement. The resize captures include repeated 320×480 target size, not a dedicated long resize loop.
- No hosted CI was run or added. Non-macOS runtime behavior remains unverified.

### Why this pass stopped

The initial author-CSS slice and the measurable Stage 12 counters for the renderer that currently exists are complete, with native output and repeated-reload evidence checked in. The next missing behavior is an actual shaped-text resource path; recording a “shaping” duration against the current character loop would be a false claim. Submit this completed slice for review and wait until it is merged before starting the bounded target below.

### Next bounded target and invariants

Replace the macOS renderer’s ad hoc codepoint walk with an owned shaped-run/glyph resource contract that layout and paint can reference and the GPU can consume without DOM access. Add the smallest CoreText-backed shaping slice needed by the existing fixtures, keeping unsafe FFI isolated in the macOS text boundary. Preserve readable current fixture output, logical CSS-pixel layout, scene-scoped resource ownership, shared text sources without per-word cloning, bounded atlas/cache accounting, and deterministic CPU tests. Capture before/after native frames and report measured shaping time/run counts only after that path exists. Then add dedicated repeated-resize and native window open/close memory checks.

## Current PR / CI constraints

- PR #2 is merged: https://github.com/acolium/acolium-dev/pull/2
- The user explicitly authorized a PR for the completed rendering slice on `codex/html-rendering-vertical-slice`; submit the verified branch and wait for review and merge before follow-on implementation.
- Do not add hosted CI or `.github/workflows/` without explicit human instruction.
- Recheck the latest `main` and PR merge state before a later continuation. Before every stop, update and commit this handover with exact state, verification, limitations, stop reason and next bounded target.
