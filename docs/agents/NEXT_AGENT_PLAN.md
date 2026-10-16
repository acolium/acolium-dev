# Next Agent Plan — Rendering Correctness, Cold-Memory Release, and Standards Fidelity

## Current repository and PR state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #4 — `Advance native rendering and HTML/CSS fidelity`**.
- PR base: `main` at `bebf7e3165c82e02f3bd2e035f5dd198714473f4` when this review began.
- Working branch: `codex/shaped-text-resource-path`.
- PR #3 is already merged and is the base of this branch.
- Hosted CI remains intentionally forbidden unless the human explicitly authorizes it.
- Do **not** create a new pull request unless the human explicitly asks for one. Continue on the assigned PR branch when reviewing/fixing PR #4.
- Treat every stage in this document as one continuous task. Do not pause for ordinary design approval, milestone approval, or “continue?” confirmation. Ask the human only when a genuine product/policy/legal/secret/external-access decision cannot be inferred safely from repository policy and standards.

The PR #4 implementation materially advances the browser core: retained shaped-text resources, Unicode bidi/fallback foundations, bounded PNG/JPEG decoding, real decoded-image drawing, reusable GPU buffers, retained glyph resources, direct-surface presentation for normal frames, stricter CSS values, inline styles/line-height, canvas background propagation, linear ordered-list numbering, substantially broader HTML character references, raw style/script data, duplicate-attribute recovery, and a first table-recovery subset.

This handover intentionally replaces older PR #3 history. The next agent should start from the current PR #4 state and the priorities below, not replay completed stages.

---

## Review correction added to PR #4

### `4d336c1408c80cc4680a022e643939f92e98f2f9` — `image: scope resource ids to collections`

The review found a real cross-scene renderer correctness bug.

`ImageResourceId` was previously just a collection-local one-based slot. The WGPU renderer intentionally keeps decoded-image GPU textures across scene replacements and keyed them by `ImageResourceId`. Two independently built `ImageResources` collections could therefore both assign local slot `1` to different images. Replacing scene A with scene B could leave cache key `1` present and cause scene B to sample scene A's stale GPU texture.

The fix makes resource identity include the immutable collection identity while preserving O(1) local lookup and bounded storage:

- `ImageResourceId` is now an 8-byte packed nonzero handle;
- the low six bits store the zero-based local slot, matching the existing hard maximum of 64 image resources per collection;
- the remaining bits store a process-unique collection identity;
- `get()` still returns the existing one-based local slot value for diagnostics/tests;
- `ImageResources::get` rejects an ID from another collection;
- clones of the same immutable resource collection retain the same IDs, so true same-resource GPU texture reuse is preserved;
- separately built resource collections no longer compare/hash as the same texture identity;
- deterministic tests bind successful own-collection lookup and rejected cross-collection lookup.

No persistent browser storage, serialized format, URL identity, or network identity uses this handle. It remains an internal retained-render resource identifier.

### Verification boundary for the review correction

The reviewer environment did **not** provide `rustc`, `cargo`, a macOS window, or Metal runtime access. The correction above was source-reviewed but was not compiled or executed in this review environment. The original PR head had successful local/native evidence before this review commit; do not misrepresent that earlier evidence as verification of the later review head.

The first task of the next Rust-capable agent or the human final check is therefore to compile/test the final PR head before making any further semantic changes.

---

# Continuous execution protocol

For every stage below:

1. establish the exact invariant/bug and smallest durable architecture boundary;
2. add a deterministic failing test or measurable before-state whenever practical;
3. implement the smallest complete fix rather than a temporary special case;
4. run the strongest available local checks;
5. inspect the complete diff for unrelated changes;
6. commit one coherent concern with a descriptive message;
7. immediately continue to the next reachable stage without asking for approval.

Prefer standards/specification behavior over ad-hoc compatibility rules. Prefer bounded representations and explicit ownership over convenience cloning. Preserve the DOM/style/layout/paint/scene/GPU/platform layering. Do not push DOM/CSS ownership into GPU code. Do not introduce hosted CI.

If native macOS execution is unavailable, complete all platform-neutral code, unit tests, parsers, data structures, resource-lifetime proofs, and static review first. Stop only when the remaining claim genuinely requires unavailable native evidence, and record the exact command/manual action that must be run next.

---

## Stage 0 — verify the final PR #4 review head

Before new feature work, run:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
cargo test -p acro-image
cargo test -p acro-text
cargo test -p acro-layout
cargo test -p acro-html
cargo test -p acro-gpu-wgpu
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
```

On a macOS machine with the native renderer available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

If LaunchServices still returns `NSOSStatusErrorDomain -10822` for the generated `.app`, use the direct native example executable path documented by the current native-render evidence, but preserve the distinction between direct-binary success and `.app` launcher success.

After an ordinary smoke run:

- checked-in evidence must remain unchanged;
- the nine canonical visual baselines must match exact decoded RGB pixels;
- unchanged redraw must perform no scene rebuild/upload work;
- scroll should remain transform-only;
- normal non-capture frames must not regain a permanent full-size offscreen target;
- `.github/workflows/` must remain absent.

If the new collection-scoped image handle creates any compile/lint failure, repair that in a dedicated commit before continuing. Do not weaken the cross-collection identity invariant merely to restore compilation.

---

## Stage 1 — add an explicit cross-scene image-cache regression

The `acro-image` unit test proves collection identity, but the renderer-level failure mode should also be bound at the highest deterministic layer possible.

Add a test/harness case equivalent to:

1. construct scene A with decoded image A in local slot 1;
2. render/prepare/cache it;
3. construct a **different** `ImageResources` collection with different image B also in local slot 1;
4. replace scene A with scene B;
5. prove the renderer resolves/uploads/samples B rather than reusing A solely because the local slot matches.

If a GPU-independent cache-planning helper can express this invariant, test there. Otherwise add a native smoke capture with two deliberately different tiny images and exact pixel comparison. Do not solve this by clearing all image textures on every scene replacement unless measurement shows cross-scene reuse is worthless; the collection-scoped identity exists specifically to keep correct reuse available.

Also test that replacing a scene while retaining/cloning the exact same immutable image collection does **not** force duplicate image upload.

---

## Stage 2 — make `trim_memory()` a truthful cold-memory release path

The renderer has improved substantially, but “bounded” is not the same as “released under pressure.” Audit all retained CPU/GPU objects after realistic text/image use.

### Font memory

`SystemFont::trim_memory()` currently clears the shaping-run cache but retained fallback faces can remain resident. The fallback pool is bounded, but its configured retained font-data budget is large enough to matter for a browser with many tabs/renderers.

Implement and measure a cold-memory policy that can release nonessential fallback faces. Required proof:

- load at least one fallback face through a deterministic shaping case;
- observe retained fallback face count/bytes before trim;
- call trim;
- prove optional fallback cache memory reaches the intended cold state;
- reshape afterward and prove fallback can be lazily restored correctly;
- repeated trim remains idempotent.

Audit `FontFace` storage as well. It currently needs both shaping bytes and a raster face; determine whether raw font bytes are duplicated in memory by the chosen HarfRust/`ab_glyph` representation. Measure before redesigning. If duplication is real and materially large, choose an owned backing representation that both consumers can safely share or otherwise minimize copies without unsafe lifetime tricks.

### GPU atlas memory

The CPU glyph-atlas backing store can be released, but the fixed 2048×2048 R8 GPU texture remains allocated. That is a bounded ~4 MiB allocation per renderer even in a cold state.

Do not blindly make it lazy. First measure/reason about recreation cost and expected renderer/tab topology. Then choose one of:

- lazy GPU atlas recreation after pressure;
- shared atlas ownership across compatible renderers/tabs;
- keeping the fixed texture when measured simplicity/rebuild latency is preferable.

Whichever policy is chosen, metrics must distinguish logical used bytes, CPU retained capacity, GPU reserved capacity, and driver/RSS limitations. Never label renderer accounting as process RSS.

### Image memory

Keep both decoded CPU image resources and GPU image texture budgets explicit. A background/suspended/discarded tab policy must eventually release the appropriate layer without corrupting retained page/session state.

---

## Stage 3 — reduce retained-render rebuild bandwidth without breaking cache correctness

The glyph atlas now survives scene rebuilds, which is a major improvement. Continue with measured upload efficiency.

### Dirty atlas uploads

When new glyphs are rasterized, the renderer can still upload a large used atlas rectangle rather than only dirty regions. Add instrumentation for:

- new glyph count;
- dirty texel/byte extent;
- actual uploaded atlas bytes;
- total atlas used/reserved bytes.

Then implement dirty-row/rectangle uploads if the data shows meaningful avoidable bandwidth. Keep upload alignment/API constraints explicit.

### Vertex buffers

Retain the grow-on-demand GPU vertex buffer design. Verify:

- same/smaller scenes reuse the existing capacity;
- growth is bounded;
- a memory-pressure trim can release oversized capacity;
- a pathological page cannot request unbounded scratch/GPU vertices;
- metrics report capacity separately from used bytes.

Do not shrink-to-fit on routine navigation; that simply trades retained memory for allocation churn.

### Cross-tab/global budgets

Per-renderer bounds multiply with tab count. Before declaring memory behavior production-ready, introduce a browser-level accounting model for glyph/image/decoded-image/render scratch resources across many tabs and lifecycle states. Enforce global or profile-scoped pressure policy where appropriate.

---

## Stage 4 — fix bidi shaping at actual directional runs inside tokens

The current bidi work is useful but tokenization remains primarily word/whitespace based. Existing tests cover mixed-direction text separated by spaces; they do not prove a single non-whitespace token containing multiple directional levels.

Add deterministic cases such as:

- `abcאבג`
- `אבגabc`
- RTL text containing European numbers;
- punctuation/neutrals between LTR and RTL spans;
- combining marks at run boundaries;
- emoji adjacent to opposite-direction script;
- an RTL paragraph containing an embedded LTR URL-like token.

The layout/shaping boundary must split at the Unicode bidi algorithm's actual level/run boundaries rather than assigning an entire mixed token the direction of its first byte/character.

Preserve source byte/cluster mapping so hit testing, selection, caret movement, accessibility and future editing can be built without reconstructing lossy text positions later.

After directional-run correctness, continue into Unicode line-break opportunities and grapheme-aware behavior. Do not call current per-word layout a complete browser inline formatting context.

---

## Stage 5 — implement HTML RCDATA for `<title>` and `<textarea>`

This is a high-value CPU-only correctness fix.

`<style>`/`<script>` have special raw-data handling, but `<title>` and `<textarea>` currently fall through ordinary markup tokenization. In HTML they use RCDATA semantics: character references are decoded, but markup-looking start tags inside the content are text; the matching appropriate end tag terminates the element.

Add fixtures/tests covering at least:

- `<title>A &amp; B <b>x</b></title>` — `&amp;` decodes while `<b>x</b>` remains title text rather than creating body markup;
- case-insensitive matching closing tag;
- a non-matching `</not-title>` sequence remains text;
- unclosed title consumes the appropriate remaining RCDATA input under the current parser subset;
- `<textarea>&lt;b&gt;<b>x</b></textarea>` keeps markup-looking content as text while decoding references;
- textarea's initial newline handling per HTML parsing rules;
- markup after the real closing tag resumes normal parsing.

Reuse a tokenizer/data-mode abstraction rather than cloning another ad-hoc end-tag scanner if doing so keeps the code simpler and prepares for later full tokenizer states.

---

## Stage 6 — finish script-data tokenizer states without executing scripts

The current script handling is deliberately incomplete. Implement explicit tokenizer states for the standards-relevant script-data escaped/double-escaped behavior so literal `</script>`-looking sequences in double-escaped content do not prematurely terminate the element.

Keep scope narrow:

- tokenizer/tree correctness only;
- no JavaScript execution requirement;
- deterministic malformed/edge fixtures;
- bounded iterative scanning;
- no regex-based parser replacement.

Preserve style raw-text behavior and the new RCDATA behavior independently.

---

## Stage 7 — deepen table tree construction

Current implied `tbody`/`tr`/cell recovery is a useful subset, not a complete HTML tree builder.

Next implement standards-shaped table insertion behavior in small commits:

- foster parenting of inappropriate table content;
- row/cell/table scope handling;
- nested-table boundaries;
- implied end tags where relevant;
- malformed table text/phrasing content;
- interaction with paragraphs/forms only when the insertion-mode foundation requires it.

Use DOM structural fixtures, not screenshots, as the primary proof. The renderer should merely consume the corrected tree.

---

## Stage 8 — complete numeric and named character-reference edge behavior

The generated 2,231-entry named table is a good reproducible foundation. Continue conformance around tokenizer context rather than expanding handwritten exceptions.

Cover:

- numeric control replacements;
- invalid/surrogate/out-of-range references;
- missing semicolon cases;
- attribute ambiguity around ASCII alphanumeric/`=` following characters;
- longest matching named prefixes;
- multi-codepoint replacements;
- text versus attribute context differences.

Keep generator output deterministic. Do not introduce runtime Python dependence; generation remains a development-time artifact step.

---

## Stage 9 — grow image loading from fixture resources into a browser resource lifecycle

The current decoded-image path is intentionally bounded and much better than placeholders, but resource creation is still a local vertical-slice mechanism rather than a full browser fetch/decode lifecycle.

Build toward:

`URL/resource request → bounded encoded bytes → MIME/type validation → decode task → immutable decoded image resource → intrinsic sizing/layout invalidation → retained scene resource → bounded GPU texture`

Required architectural properties:

- no unbounded whole-response buffering;
- encoded and decoded size limits remain separate;
- decompression-bomb protection remains before large allocation;
- intrinsic dimensions/aspect ratio feed layout when available;
- width/height CSS/attributes override intrinsic size correctly;
- `alt`/broken-image behavior has an explicit model;
- decode/fetch does not block the UI/event loop;
- decoded/GPU caches have observable budgets and lifecycle eviction;
- identical resources can share immutable backing where safe;
- resource identity is never confused merely because two collections reuse a local slot number.

Color management, animation and advanced formats can remain later targets unless needed by a chosen compatibility fixture.

---

## Stage 10 — mature CSS/style/layout with measurements before selector-scale work

Preserve the corrected rule that nonzero lengths require units while unitless zero is allowed.

Near-term layout correctness priorities should include measured, testable foundations rather than many shallow properties:

- real inline formatting/baselines;
- margin collapsing;
- line-height and vertical metrics across mixed fonts;
- overflow/clipping/scroll containers;
- positioning;
- min/max sizing and percentage-resolution foundations;
- tables/flex/grid only after block/inline invariants are stable enough to compose.

The current style matcher broadly scales as elements × rules. Do not prematurely build a huge selector engine, but add representative DOM/rule-count benchmarks before expanding selector coverage substantially. When evidence shows the need, index candidates by ID/class/tag/universal buckets while preserving cascade/specificity/source-order correctness.

Keep browser canvas/background propagation separate from body/root layout geometry.

---

## Stage 11 — browser-level performance and memory gates

Every major representation/cache change should report before/after evidence appropriate to the layer:

- CPU time distributions, not one cherry-picked sample;
- allocation/owned-byte counts where available;
- scene command/resource counts and capacities;
- decoded-image bytes;
- shaping/glyph/cache hit/miss counts;
- GPU used/reserved/upload bytes;
- process RSS only when actually measured as RSS;
- idle redraw/upload behavior;
- 1/10/50-tab lifecycle scenarios when browser-model tabs reach this renderer.

Look specifically for Pareto improvements: lower memory without repeated CPU churn, or lower CPU/upload work without uncontrolled retention. If a tradeoff is unavoidable, document the measured tradeoff rather than silently optimizing one metric.

---

## Stage 12 — platform portability only behind stable contracts

macOS remains the only verified runtime. Continue to keep core geometry/events/text resources/scene/GPU contracts free of AppKit/Metal/winit-specific ownership.

Windows/Linux work may use public egui/GPUI source as architecture study material per project policy, but:

- do not use egui or GPUI as runtime dependencies;
- do not copy their implementation/comments/private names/shaders;
- do not claim runtime verification without actual platform execution;
- land portable contract/tests before backend-specific code where possible.

---

# Reviewer-facing execution rules

To minimize back-and-forth:

- choose the smallest standards-conformant design when normal engineering alternatives exist;
- use repository architecture/performance policy as the default decision rule;
- add deterministic tests before asking whether expected behavior is correct when a public web standard answers it;
- do not ask whether to proceed from one stage to the next;
- do not ask the reviewer to choose routine data structures, naming, helper boundaries or commit grouping;
- do ask only when the decision changes product policy, security policy, licensing/legal posture, secrets/credentials, or requires unavailable proprietary information;
- if a native-only proof is unavailable, complete everything else and leave the exact verification action rather than waiting for reviewer conversation;
- keep commits small enough to revert independently;
- inspect after every commit for unintended generated/evidence changes;
- never enable hosted CI or create another PR without explicit authorization.

---

# Exit criteria for the next handover

A future handover should state, with exact commit SHAs and commands actually run:

1. whether the final PR #4 review head compiled/tested cleanly;
2. whether the cross-scene different-image/same-slot regression is bound at renderer level;
3. which cold-memory allocations `trim_memory()` truly releases and which deliberately remain;
4. shaping/bidi cache memory before/after trim and restoration behavior;
5. whether bidi splitting is correct inside mixed-direction non-whitespace tokens;
6. whether title/textarea RCDATA and script-data states are covered;
7. which table/character-reference conformance cases were added;
8. before/after performance/memory evidence for any renderer/cache representation change;
9. native visual evidence status and whether any baseline changed intentionally;
10. exact unresolved blocker/stop reason and the first command/action for the following agent.

Do not claim macOS/native success for code that was only statically reviewed. Do not claim Windows/Linux runtime behavior without those platforms. Keep canonical evidence small and avoid checking in exploratory heatmaps/diff artifacts unless they document a durable engineering decision.

## Current review stop reason

The reviewer completed the source-level PR audit and landed the independently provable image-resource identity correction. The reviewer environment lacks the Rust toolchain and macOS/Metal runtime needed to compile or execute the changed final head. Remaining high-priority work above is intentionally structured so the next Rust-capable agent can continue autonomously without an architecture decision round-trip. The immediate next action is **Stage 0 final-head verification**, followed by the renderer-level cross-scene image regression and true cold-memory trimming.