# Next Agent Plan — Renderer Hardening and Web Fidelity

## Repository state

- Repository: `acolium/acolium-dev`.
- PR #3 was merged into `main` at `bebf7e3165c82e02f3bd2e035f5dd198714473f4`; the current `origin/main` tracking ref was refreshed and verified at that commit.
- Current local work branch: `codex/shaped-text-resource-path`, created from that same latest `origin/main` commit.
- The local branch is 18 commits ahead of `origin/main`, including this handover commit, with no commits behind it. All commits remain local and have not been pushed.
- PR #1 and PR #2 are also already merged.
- Hosted CI remains intentionally forbidden unless a human explicitly authorizes it.
- The user requested a PR for this work and also specified local commits without push. No remote branch or new PR was created; resolve this publication conflict before pushing. Do not add hosted CI.

The old PR #3 review sections below are historical context. Continue from the latest handover immediately below, not from the original pre-merge stop point.

---

## Latest handover — 2026-10-16

### Target and completed changes

Continued Stage 9 parser hardening after confirming PR #3 was merged and the local feature branch was based on the refreshed `origin/main`.

- `a988dc2 html: preserve raw style and script text` — `<style>` and `<script>` preserve markup-like source and entity references until a case-insensitive matching end tag; unclosed raw-text elements consume the rest of the input.
- `3a3d809 html: ignore duplicate attributes` — retain the first value for each ASCII case-insensitive attribute name.
- `147cff2 html: cover named character references` — add a reproducible generator and sorted static table for all 2,231 Python `html.entities.html5` entries; decode multi-codepoint replacements, longest prefixes and attribute-context semicolon ambiguity.
- `73a1314 html: recover table row and cell structure` — imply missing `tbody`/`tr` elements, close preceding sibling rows/cells, and keep nested-table scopes independent.
- `4e3c385 html: satisfy table parser lint` — use slice membership in the table-tag helper to satisfy the repository's warnings-as-errors Clippy check.

The parser previously treated `<` and named references in style/script contents as ordinary markup/entity input, retained later duplicate attributes, supported only a small handwritten named-reference list, and placed missing table sections/rows directly into the current tree. Tests now bind the changed results using raw-text, duplicate-attribute, exhaustive named-reference and table-recovery cases. The table work is a deliberate subset and does not claim WHATWG-complete tree construction.

### Verification performed

- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — 20 tests passed; the named-reference test checks all 2,231 generated entries.
- `cargo fmt --all -- --check` — passed.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed after correcting one Clippy finding in the table helper; it also reported no hosted CI configuration.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — render trace matched its fixture.
- Native rendering ran directly through the built macOS example on Metal and produced nine captures with a successful status (`capture_count: 9`, unchanged redraw upload 0 bytes, transform-only scroll upload 16 bytes, 16 reloads, trim idempotent). The exact embedded native validator then matched all nine checked-in pixel baselines and reported tracked evidence unchanged.
- `python3 scripts/generate-html-entities.py` was run twice; the generated table was byte-for-byte stable (SHA-256 `093aee1408e72afa11e2c3823391e9270427ca176c928acb23cec133e6ee9032`).
- `git diff --check` passed; `origin/main` remained the feature branch's base; `.github/workflows/` is absent.

### Verification not performed and known limits

- The regular native smoke launcher could not start its `.app` through LaunchServices (`NSOSStatusErrorDomain -10822`). A direct binary run completed once and its captures passed the embedded validator. A later direct-launch retry emitted LaunchServices/XPC errors and was stopped; do not claim the ordinary launcher completed successfully.
- A physical trackpad/wheel gesture was not exercised in this session. Native smoke injects document scroll offsets and does not prove device-wheel direction.
- `<script>` handling still lacks the WHATWG escaped and double-escaped tokenizer states. Table handling still lacks foster parenting and the broader insertion-mode/scope rules. Numeric-reference edge behavior also remains a separate conformance target.
- Windows/Linux runtime and GPU behavior remain unverified.

### Stop reason and next bounded target

The safe Stage 9 subset above is committed and passes local checks. Stop here with a current handover; the next bounded target is to replace the script end-tag scan with a small, explicit script-data tokenizer that covers escaped/double-escaped states, using spec-shaped cases where the first `</script>` in a double-escaped sequence remains text and the later appropriate end tag closes the element. Preserve the existing style raw-text behavior and keep script execution out of scope. After that, continue table-scope/foster-parenting recovery and numeric-reference conformance from the detailed Stage 9 checklist below.

Keep all traversal iterative/bounded, retain the DOM/renderer layer boundary, add deterministic before/after cases for parser changes, keep native evidence immutable during ordinary smoke runs, and preserve the no-CI/local-only publication constraints until the human resolves the conflicting push/PR instructions.

---

## Target pursued by the PR #3 review

Review the complete native HTML-rendering vertical slice for:

- correctness;
- robustness on malformed/adversarial inputs and platform edge cases;
- runtime performance;
- retained-memory effectiveness;
- rendering-test reliability;
- architecture boundaries that can survive future browser growth.

The review was required to make safe, independently justified corrections directly on PR #3 whenever possible without needing an emulator or real device, then leave a detailed continuous next-agent plan that minimizes agent/reviewer back-and-forth.

---

## Review outcome

The overall vertical slice is architecturally coherent enough to continue: HTML/DOM/style/layout/paint remain above retained scene/GPU/platform layers; text source resources are retained independently of the DOM; the native renderer has an unchanged-scene fast path; scroll is a transform-only update; logical and physical pixel concepts are separated; renderer resource accounting is explicit; and native visual evidence exists.

The review did **not** find a reason to discard or redesign the whole PR. It did find one user-visible platform bug, one test/evidence workflow weakness, one avoidable glyph-cache duplication, and several important follow-up performance/memory/standards debts described below.

### Corrections committed during review

1. **Normalize native wheel/trackpad scrolling into Acrolium document-offset semantics.**
   - Acrolium's platform contract defines positive scroll deltas as revealing content farther right/down in the document.
   - winit's wheel delta semantics describe positive deltas in terms of content movement, which is the opposite sign for document offsets.
   - The macOS adapter had forwarded the sign unchanged, so real device scrolling was reversed relative to Acrolium's own contract.
   - The adapter now negates line and pixel deltas while retaining logical-pixel scaling.
   - The deterministic mapping test was updated accordingly.

2. **Make native visual baselines immutable during ordinary verification.**
   - The original smoke script regenerated tracked evidence metadata during a normal run and did not itself enforce the checked-in visual baseline.
   - Ordinary `native-render-smoke.sh` runs now compare generated frames against checked-in visual baselines and leave `docs/evidence/native-render/` unchanged.
   - Intentional evidence regeneration requires `ACRO_UPDATE_NATIVE_EVIDENCE=1`.
   - This prevents an accidental golden-file update from masquerading as a passing visual regression test.

3. **Compare rendered pixels rather than compressed PNG bytes.**
   - PNG compression bytes may differ across zlib versions even when every rendered pixel is identical.
   - The smoke script now validates the simple checked-in PNG structure/CRC, decompresses its filter-0 RGB payload, and compares exact dimensions and RGB pixels.
   - Visual regression remains strict without coupling correctness to compressor output.

4. **Deduplicate equivalent system-font faces in the glyph cache key.**
   - `SystemFont::font_for` maps all weights below 600 to the same regular face and all weights at/above 600 to the same bold face.
   - The atlas had nevertheless keyed glyphs by the complete numeric weight, allowing identical glyphs from the same actual face to occupy separate cache entries for e.g. 600, 700, 800 and 900.
   - The cache key now records the selected regular/bold face rather than the equivalent numeric weight value, preserving output while avoiding redundant atlas entries/rasterization.
   - A deterministic key-equivalence test binds this behavior.

### Review commits added to PR #3

- `447a8f8b878c0b3e0e7db8cacebfa861836f8f20` — `macos: normalize scroll direction`
- `04c2cf3f0dc3bb09cdbb017dc98b7fbc27bff107` — `test: make native visual baselines immutable by default`
- `b120752293b02113212eac752881e0374f51c0b8` — `gpu: normalize glyph cache face key`
- `3151d41fa6076dd0134075c85ef2023a06462586` — `test: compare native baseline pixels`
- This handover is committed separately after those review commits.

---

## Verification performed during this review

The reviewer inspected:

- PR #3 metadata, base/head relationship and complete changed-file inventory;
- existing PR comments and reviews (none required resolution at review start);
- the retained text-resource boundary;
- scene replacement/resource statistics/link hit testing;
- frame/capture/GPU contracts;
- HTML tree construction and character-reference handling;
- initial author-CSS parser/cascade;
- iterative layout, box sizing, list markers, links and image placeholders;
- paint ordering, canvas clear, underlines and hit regions;
- macOS event adaptation and scroll mapping;
- WGPU Metal renderer state, scene caching, glyph atlas, frame targets, readback and surface-error handling;
- native smoke application, repeated reload checks and visual capture workflow;
- recorded native performance/resource evidence;
- the existing project/agent architecture and performance policies.

The reviewer also checked the external semantic rules needed for two findings:

- current winit 0.30 wheel-delta direction semantics before changing the adapter sign;
- the CSS `<length>` rule that non-zero lengths require a unit while zero may omit it.

The final branch comparison during review showed the PR branch directly ahead of `main` and not behind it, with no hosted workflow/CI configuration introduced.

### Verification that was **not** performed by this reviewer

This reviewer environment did not provide the PR checkout with a runnable Rust/macOS toolchain, native window, Metal device or real input device. Therefore the review commits above were source-reviewed but were **not** compiled or executed by this reviewer.

Do not misrepresent the original PR's successful native/Cargo evidence as verification of the later review commits. Before merging PR #3, run the final head on the macOS development machine.

Required pre-merge checks at the final PR head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
cargo test -p acro-platform-macos
cargo test -p acro-gpu-wgpu
git diff --check
git status --short
```

Expected properties of the last command after an ordinary native smoke run:

- no tracked evidence files should be modified;
- generated captures/performance output remain under `target/native-captures/`;
- native rendered pixels must match the checked-in baselines;
- no hosted CI files should appear.

Only when a visual change is intentional, understood and separately reviewed should evidence be regenerated with:

```sh
ACRO_UPDATE_NATIVE_EVIDENCE=1 CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

Inspect every changed baseline before committing it.

Also perform one real trackpad/wheel sanity check on the tall fixture: a normal downward scroll gesture must reveal content farther down the document. The unit test binds adapter sign conversion, but the PR's automated capture sequence injects a document offset directly and therefore does not exercise actual device-wheel direction.

---

## Important unresolved findings

These findings should guide the next implementation work. They are not permission to make speculative changes; each must retain before/after evidence and atomic commits.

### 1. `trim_memory()` does not release all CPU-retained renderer memory

Current WGPU trimming drops the GPU document vertex buffer and clears logical cache state, but:

- `GlyphAtlas::clear()` retains the full 2048×2048 CPU pixel backing allocation (4 MiB) and the `HashMap` capacity;
- `vertices.clear()` retains the CPU vertex scratch capacity, which can grow to tens of MiB under the current vertex limit;
- renderer GPU-capacity accounting is not recomputed immediately after dropping the vertex buffer;
- the active offscreen frame target is retained.

This means the memory-pressure API does not yet provide a trustworthy "release cold resources" path.

### 2. Every scene rebuild clears and rerasterizes the glyph atlas

`rebuild_scene()` currently calls `atlas.clear()` for every scene generation/viewport/scale rebuild. Consequently a same-page reload rerasterizes all visible glyphs even when font face, glyph IDs and pixel size are unchanged.

The current 16-reload native smoke actually requires non-zero glyph rasterization on every reload, so the test currently codifies expensive behavior rather than cache reuse.

The recorded native evidence reports roughly 233.6 ms total CPU time for those 16 reload-and-render cycles. Treat this as an observation from one instrumented run, not a benchmark threshold.

### 3. GPU vertex buffers are recreated on every scene rebuild

The renderer uses `create_buffer_init` for each scene rebuild instead of reusing a bounded grow-on-demand buffer and uploading only used bytes. This creates avoidable GPU allocation churn on navigation/reload/resize.

### 4. The offscreen frame target is always allocated and every frame is blitted

The native path renders to a full-size RGBA8 offscreen texture and then performs a second pass to the surface even when no capture is requested. At 2000×1200 physical pixels the recorded frame target alone is 9.6 MiB, in addition to the presentation surface managed by WGPU/Metal.

The offscreen target is useful for deterministic capture, but it should not automatically become a permanent memory/draw-call tax unless measurements show that tradeoff is worthwhile.

### 5. Ordered-list marker generation is quadratic

For each `<li>` in an ordered list, `list_marker_label` scans preceding siblings from the start to determine the ordinal. A flat list with N items therefore performs O(N²) sibling work. Replace this with linear traversal/state before relying on list rendering for untrusted large pages.

### 6. The CSS length subset accepts invalid non-zero unitless lengths

The current `parse_length` accepts `width: 10` as if it were 10px. CSS `<length>` syntax requires a unit for non-zero values; the unit may be omitted only for zero. The parser should also accept ASCII case-insensitive `px` consistently rather than only `px`/`PX` spellings.

This is deterministic CPU-only work and should be one of the first standards-correctness fixes after the PR head is verified.

### 7. Style matching scales as elements × rules

Every element currently scans every author rule and sorts matching declarations. This is acceptable for the intentionally tiny CSS subset, but will not scale to real pages. Do not prematurely over-engineer it, but add representative large-rule/large-DOM measurements before expanding selector coverage, then introduce tag/id/class/universal indexing when evidence shows the crossover.

### 8. Text is still codepoint rendering, not browser text shaping

`ab_glyph` lookup/kerning is sufficient for the present ASCII-oriented visual slice but does not establish:

- grapheme/cluster shaping;
- ligatures;
- combining marks;
- complex scripts;
- bidi;
- broad font fallback;
- Unicode line breaking.

The next text architecture must keep scene resources self-contained and GPU-independent from DOM/CSS ownership.

### 9. Images are still placeholders

Layout reserves explicit/default boxes and paint draws neutral rectangles. There is no fetch/decode/intrinsic size/aspect ratio/alt rendering/resource cache yet.

### 10. Browser canvas background propagation remains simplified

Paint clears white and the initial UA body style also uses a white background. Real HTML/CSS canvas background propagation between root/body and viewport is not implemented. Do not fake this by stretching body layout geometry to viewport height.

### 11. HTML `<style>` handling is not a complete raw-text state machine

The parser can collect ordinary style text for the current fixture, but the tokenizer/tree builder is still a deliberate subset. CSS text containing markup-like `<` sequences and broader HTML insertion-mode behavior need standards-shaped handling.

### 12. Checked-in evidence volume is large

The PR contains canonical captures plus many derived visual-diff reports/artifacts. Future agents should avoid continuously growing Git history with every temporary diff heatmap/overlay. Prefer:

- canonical visual baselines and compact metadata in the repository;
- generated exploratory diff artifacts under `target/` by default;
- checking in a derived report only when it documents an important architecture/behavior decision.

Do not rewrite PR #3 history merely to address this observation; apply the policy prospectively unless the human explicitly requests history cleanup.

---

# Next continuous target

## Goal

Turn the current successful native rendering slice into a **reusable, memory-disciplined rendering substrate**, then immediately advance real-page fidelity through standards-correct CSS, shaped text and decoded images.

This is one continuous target, not a sequence of approval checkpoints. Commit each coherent concern separately, verify it, inspect the diff, and continue. Do not ask the human whether to proceed between the stages below.

### Overall success condition

Continue until all work reachable in the available environment is completed and the following are true:

1. final PR #3 review commits have first been compiled/tested on macOS or, if already merged, current `main` is green;
2. renderer memory-pressure trimming actually releases cold CPU/GPU allocations and reports post-trim state honestly;
3. same-page/same-font scene rebuilds reuse glyph cache data rather than rerasterizing all glyphs;
4. scene vertex storage reuses bounded GPU allocations rather than recreating a buffer every rebuild;
5. ordinary non-capture presentation no longer pays avoidable full-frame offscreen memory/draw overhead unless measurement proves it beneficial;
6. large ordered lists lay out in linear rather than quadratic sibling work;
7. the current CSS length subset rejects invalid unitless non-zero lengths;
8. Unicode shaping is introduced behind the durable text-resource boundary with deterministic multilingual fixtures;
9. at least PNG/JPEG image resources can enter layout/paint/render with bounded cache ownership and correct intrinsic sizing/aspect behavior;
10. visual baselines and resource/performance evidence remain deterministic and ordinary smoke runs leave the working tree clean.

If native runtime is temporarily unavailable, complete all CPU/platform-neutral items and tests first, including CSS/list/text resource/data-model work. Stop only when remaining safe progress genuinely requires native evidence.

---

## Stage 0 — verify the reviewed head before new feature work

1. Read `AGENTS.md`, `docs/agents/MASTER_AGENT_PLAN.md`, this file and the renderer architecture/performance/testing docs.
2. Determine whether PR #3 is still open or already merged.
3. Run the complete final-head checks listed above.
4. Confirm ordinary native smoke leaves tracked evidence unchanged.
5. Confirm the tall page scrolls in the intuitive direction with a real trackpad/wheel.
6. If any reviewer commit fails compile/test/lint, repair that defect in its own commit before continuing.
7. Do not update visual baselines to hide an unexplained failure.

---

## Stage 1 — make memory-pressure trimming real

Implement a deliberate cold-memory release path.

### Required behavior

- release CPU glyph-atlas pixel backing storage rather than merely zero-filling it;
- release/shrink glyph map capacity;
- release the CPU vertex scratch allocation;
- drop the document vertex GPU buffer;
- decide explicitly whether the offscreen frame target should be dropped under memory pressure/background-tab suspension;
- recompute renderer resource accounting immediately after trim;
- invalidate only the cache state needed so the next render reconstructs correctly;
- make repeated trim calls idempotent.

Prefer an explicit `GlyphAtlas::trim_memory`/`release` operation rather than changing hot-path `clear()` into an allocation-heavy operation.

### Required proof

- resource/capacity metrics fall after trim;
- next render reproduces identical pixels;
- second trim is safe;
- no stale scene-generation cache suppresses the necessary rebuild;
- no capacity metric claims memory that was already dropped.

---

## Stage 2 — retain glyph resources across ordinary scene rebuilds

Stop treating every scene generation change as a reason to destroy the glyph cache.

### Design constraints

- key cached glyphs by actual selected face + pixel size + glyph ID/style dimensions that change raster output;
- retain atlas entries across page reload/resize where scale/font compatibility permits;
- track newly dirtied atlas regions/rows and upload only changed content when practical;
- maintain a hard capacity bound;
- on atlas exhaustion, use a deterministic eviction/reset strategy that cannot grow without bound and does not fail ordinary pages merely because many glyphs were seen;
- keep scale-factor changes correct: pixel-size changes naturally select different cache entries;
- `trim_memory()` must still be able to discard everything.

### Change the native reuse test

For a warmed identical page reload, the desirable expectation becomes:

- scene geometry may be rebuilt if the scene generation changes;
- already cached glyphs should have zero new rasterizations;
- no full atlas clear/fill should occur;
- atlas upload bytes should be zero when no new glyph appears;
- visual output remains identical.

Record before/after CPU and upload observations; do not claim broad benchmark results from one run.

---

## Stage 3 — reuse document vertex GPU storage

Replace per-rebuild `create_buffer_init` churn with a bounded reusable buffer policy.

Recommended direction:

- track used bytes separately from capacity bytes;
- grow capacity geometrically only when required, with a hard maximum matching the renderer's scene limit;
- use `queue.write_buffer` for current used data;
- retain capacity for active hot pages;
- release it through `trim_memory()` for cold/background pages;
- never expose stale vertices beyond the active vertex count.

Add resource metrics for used vs retained capacity and make repeated same-size reloads prove allocation stability.

---

## Stage 4 — remove unnecessary always-on offscreen presentation cost

Measure the current two-pass path, then implement the simplest safe split:

- normal presentation should render directly to the surface when no readback/capture requires the offscreen target;
- capture mode may allocate/reuse an offscreen target or use another WGPU-supported copy path if that is more robust;
- do not allocate/destroy a capture texture every frame during repeated capture sequences;
- preserve color-space semantics and exact visual output;
- preserve resize/backing-scale correctness.

Required evidence:

- ordinary frame target retained bytes decrease appropriately;
- ordinary presentation uses one document draw pass instead of mandatory document+blit when safe;
- capture pixels still match the canonical baseline;
- unchanged redraw and transform-only scroll remain allocation/upload efficient.

If direct surface rendering materially complicates deterministic capture or creates instability, keep the two-pass architecture and document measured reasons rather than forcing the optimization.

---

## Stage 5 — eliminate CPU algorithmic traps

### Ordered list numbering

Make ordered-list marker generation O(N) for N siblings. Preserve nested list semantics and marker numbering with fixtures including:

- thousands of flat `<li>` elements;
- nested ordered/unordered lists;
- non-`li` children;
- malformed list recovery already supported by the parser.

Use either traversal-carried ordinal state or a compact precomputed map; do not add a full DOM sibling scan per item.

### CSS lengths

Correct the current initial subset so:

- `0`, `+0`, `-0` are accepted where otherwise allowed without a unit;
- non-zero values require the supported `px` unit;
- `px` is ASCII case-insensitive;
- negative values are rejected for properties that forbid them;
- invalid declarations are ignored rather than partially applied.

Bind this with direct parser/style tests before touching broader units.

### CSS matching scalability

Add a representative benchmark/test corpus before optimizing rule lookup. When warranted, index simple selectors by ID/class/tag/universal buckets while preserving cascade source order/specificity exactly. Avoid making the tiny current stylesheet path more complex without evidence.

---

## Stage 6 — make text browser-grade behind the existing resource boundary

Do not continue extending the per-codepoint renderer into a pseudo-shaper.

Introduce a shaped-run abstraction that can represent:

- glyph IDs;
- advances and offsets;
- cluster/source ranges;
- font-face identity/fallback;
- direction;
- style attributes needed by paint;
- compact shared source ownership where still useful.

Keep DOM/CSS out of the GPU crate.

### Minimum next compatibility fixtures

Add deterministic fixtures for:

- Latin kerning and common ligature opportunities;
- combining marks;
- emoji/supplementary code points;
- Arabic or another joining script;
- mixed LTR/RTL text;
- fallback to a second installed font when the primary face lacks a glyph;
- line wrapping that respects shaped cluster boundaries.

Use a mature pure-Rust shaping/bidi/line-breaking dependency only after checking license, maintenance, binary/memory cost and architecture fit. Keep the dependency behind `acro-text`-level abstractions so it can be replaced without rewriting layout/GPU code.

Measure shaping cache reuse. Unchanged text must not be reshaped every frame.

---

## Stage 7 — replace image placeholders with real bounded resources

Implement image support incrementally:

1. decode local/in-memory PNG first;
2. add JPEG when the resource contract is stable;
3. expose intrinsic dimensions and aspect ratio to layout;
4. upload texture resources through retained scene/GPU IDs;
5. bound decoded-image and GPU texture caches;
6. release inactive image resources under memory pressure;
7. render `alt` text when loading/decoding fails where applicable to the supported subset.

Do not make layout own decoded pixel buffers.

Before networking exists, fixture resources can be local/embedded so decoding/layout/paint/GPU behavior is deterministic.

---

## Stage 8 — continue visible HTML/CSS fidelity without replacing the pipeline

Once the substrate above is stable, continue autonomously through the highest-value visible browser semantics:

- real root/body canvas background propagation;
- line-height and a real inline formatting context;
- borders and border radius only after box edges are modeled cleanly;
- percentage/relative units with explicit containing-block rules;
- inline `style` attributes and cascade origin handling;
- more selector syntax through the existing CSS module;
- overflow and scroll containers;
- positioning;
- flexbox;
- grid;
- tables/replaced elements.

For each feature, prefer small WPT/spec-shaped fixtures and screenshot/pixel evidence over ad hoc visual tuning.

Do not widen CSS syntax faster than layout can interpret it correctly.

---

## Stage 9 — harden HTML parsing where it directly affects rendering

Prioritize parser gaps that block common pages:

- proper raw-text handling for `<style>` and `<script>`;
- duplicate attributes according to HTML tokenizer behavior;
- more insertion-mode/implied-element recovery;
- table-related tree construction before table layout work;
- complete character-reference behavior through a generated/static lookup strategy rather than a long handwritten match table.

Keep traversal iterative/bounded for attacker-controlled depth.

---

## Stage 10 — evidence and benchmark discipline

Treat screenshots/performance artifacts as engineering evidence, not repository decoration.

Permanent baseline policy:

- ordinary native smoke compares exact rendered pixels and does not modify tracked baselines;
- baseline regeneration is explicit and every changed image is reviewed;
- canonical captures + compact metadata are preferred;
- exploratory heatmaps/overlays/large diff reports belong in `target/` unless they justify an important decision;
- performance samples record hardware/OS/build mode and are observations unless a repeatable benchmark methodology is established.

Add measurements that are currently missing when tooling is available:

- allocator allocation counts/bytes for parse/style/layout/paint and scene rebuild;
- process RSS/physical footprint over repeated reloads and tab-like scene retention;
- memory before/after `trim_memory()`;
- GPU upload bytes by resource class;
- repeated native window open/close footprint;
- idle CPU usage;
- scroll frame CPU/GPU timing;
- worst-case list/CSS/text fixtures.

Do not optimize a metric by retaining unbounded memory elsewhere.

---

## Decision defaults to minimize reviewer back-and-forth

For ordinary internal engineering decisions, do **not** ask the human to choose between reasonable implementations. Use these defaults:

1. choose the smallest design that preserves the documented long-lived layer boundary;
2. prefer deterministic correctness and bounded memory over feature breadth;
3. prefer a measurable Pareto improvement over a clever speculative optimization;
4. prefer a local pure-Rust dependency with a narrow abstraction boundary when reimplementing the domain would be large and error-prone;
5. do not introduce unsafe code into engine/layout/style/parser crates;
6. do not weaken a regression test simply to make a new implementation pass;
7. if a visual baseline changes, identify the exact semantic cause before updating it;
8. if two designs are equivalent, prefer fewer allocations/copies, smaller retained state and better data locality;
9. make one coherent concern per commit and keep every commit reversible;
10. continue immediately to the next stage while safe work remains.

Ask the human only for a genuine external blocker such as unavailable credentials/resources, an irreversible product/legal choice, destructive history operation, or runtime evidence that cannot be obtained or safely isolated.

---

## Invariants that must not regress

- HTML/DOM/CSS ownership never leaks into GPU/platform rendering contracts.
- Scene resources remain independently renderable after the parsed `Document` is dropped.
- untrusted tree depth does not map directly to recursive native stack depth.
- caches have explicit bounds and a real release path.
- logical CSS pixels remain distinct from physical/backing-scale pixels.
- unchanged frames do no avoidable scene/text rebuild or bulk upload.
- transform-only scroll does not force reparse/restyle/relayout/reshaping.
- native event loops remain idle when no redraw is requested.
- visual verification never silently overwrites its own expected output.
- macOS claims require macOS evidence; Windows/Linux behavior remains designed but unverified until those platforms are available.
- no hosted CI without explicit authorization.
- no new PR without explicit authorization.
- every stop updates this handover with the exact reason and next executable target.

---

## Original reviewer stop reason (historical)

The original PR #3 review stopped before merge because its environment lacked a runnable Rust/macOS toolchain, native window, Metal device and real input device. That reviewer left the implementation and verification checklist above for the author to complete.

That pre-merge state is superseded: PR #3 is now merged at `bebf7e3165c82e02f3bd2e035f5dd198714473f4`, and current local macOS checks and native pixel validation are recorded in the latest handover at the top of this file. Continue from that handover rather than repeating the pre-merge checklist.
