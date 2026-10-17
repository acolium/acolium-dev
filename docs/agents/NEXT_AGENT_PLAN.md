# Next Agent Plan — PR #10 Review Handover

Date: 2026-10-17

## Repository and pull-request state

- Repository: `acolium/acolium-dev`.
- Existing pull request: **PR #10 — Extend static rendering, parser recovery, and bounded resources**.
- Base: `main` at `d88bf97cb762a25e61393c8535906b871d230efa` (PR #9 merge).
- Branch: `codex/next-agent-plan-2026-10-17-after-pr9`.
- Review-start head: `6b989175fc496d0c5557d386b10ed76936708f96`.
- Reviewer accounting-contract commit: `9762a10fbffc955eb36b82a6a4a4a8cf9d32d299` — `engine: scope transient layout memory accounting`.
- Reviewer documentation-drift commit: `7f71d75c0ea4533008758388f913ebb75cdc041d` — `docs: align project status with PR 10 review`.
- Reviewer evidence-provenance commit: `65fc3e1e52635fe3b82f60ab69fe023bbec0227b` — `docs: scope baseline verification to historical head`.
- This file is the final PR #10 review handover commit on the same branch.
- Hosted CI remains prohibited. Keep `.github/workflows/` absent unless the human explicitly authorizes it.
- Do not merge PR #10; the human performs the final check and merge. Do not create another PR without explicit human instruction.

The pre-review handover said to stop implementation while PR #10 was open. That instruction is superseded by the human's explicit request to review and harden this existing PR. If PR #10 is still open, continue on this branch until the blocking item below is fixed and final local gates pass. Do not ask the reviewer/human routine architecture questions; use the defaults in this plan.

## Review target and outcome

The review covered correctness, malformed/adversarial robustness, CPU complexity, retained and transient memory accounting, ownership boundaries, evidence provenance, and documentation drift across the PR #10 rendering/parser/resource/profile work.

Most new boundaries are sound and deliberately bounded:

- table `colspan` placement uses sparse row/cell intervals rather than dense per-column storage and caps span values at 1,000;
- solid borders reuse the existing box/paint/scene path rather than adding renderer-specific ownership;
- definite percentage widths are resolved against finite containing-block content widths without percentage-driven allocation;
- active-formatting reconstruction is parser-local and explicitly a subset rather than an adoption-agency claim;
- incremental image snapshots share decoded pixel backing and preserve collection-scoped IDs;
- `PageResourceOwner` bounds accepted requests, queued plus in-flight encoded bytes, and decode leases, and rejects stale/cross-owner results;
- the profile ledger counts shared font/GPU values once and does not pretend a ledger transition itself frees memory;
- DOM/style/layout/paint/GPU ownership boundaries remain intact.

However, **PR #10 has one established platform-neutral layout correctness blocker that should be fixed before merge**. A second inline line-fitting limitation is also important but is a broader subset gap rather than the same internal inconsistency.

---

## Pre-merge blocker — decorated inline image fit double-counts the left edge

### Defect

In `crates/acro-layout/src/lib.rs`, `place_inline_image` currently derives:

```rust
let left_advance = style.margin_left + border_left + style.padding_left;
let outer_width = width + style.padding_left + style.padding_right + border_left + border_right;
let right_advance = border_right + style.padding_right + style.margin_right;
```

but tests whether the image fits with:

```rust
flow.x + space_width + left_advance + outer_width + style.margin_right > flow.width
```

`outer_width` already includes `border_left + padding_left`, while `left_advance` includes them again. The fit predicate therefore counts the image's left border and left padding twice. Actual placement later advances by:

```rust
left_advance + width + right_advance
```

which counts each edge once. A decorated inline image can therefore wrap to the next line even though the exact geometry that will be emitted fits on the current line.

### Required correction

Use the same horizontal advance in the fit predicate that placement actually consumes. The smallest correction is equivalent to:

```rust
if flow.x > flow.line_start_x
    && flow.x + space_width + left_advance + width + right_advance > flow.width
{
    flow.break_line(text_fragments, image_fragments);
}
```

Keep `outer_width` for the emitted outer box geometry if it is otherwise needed. Do not compensate by changing placement coordinates or widening the viewport.

### Required deterministic regression

Add a focused `acro-layout` case in the existing unit-test module or an equally direct test. Use a fixed measurer and an image whose true decorated margin-box fits while the old double-counted predicate does not. One minimal shape is:

- viewport content width: 24 CSS px;
- preceding text `x` at the existing fixed-measurer 16px font: 8 px advance;
- inline image content width: 8 px;
- `padding-left: 4px`;
- solid left border: 2 px; right border/padding/margins zero;
- no inter-item whitespace.

True line use is `8 + 2 + 4 + 8 = 22px`, so the image must remain on the first line and its content x coordinate should be `14px`. The old predicate treats the left edge twice and wraps. Assert same-line placement/source geometry rather than only a total page height.

Also retain the existing decorated-image, alignment and overflow tests. No native device/emulator is required for this fix.

### Why the reviewer did not push the source patch

The reviewer environment had GitHub file-level read/write access but no safe patch-style write for existing source files and no local network checkout. `crates/acro-layout/src/lib.rs` is about 210 KiB. Replacing that entire source file from chat text to change one predicate would create a much larger accidental-change risk than the bug itself and would violate the repository's proof discipline. All safe documentation/accounting corrections were pushed; the exact executable fix above is the first action for an agent with a normal local checkout/editor.

**Do not merge PR #10 while this defect remains.**

---

## Important non-blocking follow-up — closing inline right edges do not participate in line planning

The supported non-replaced inline wrapper model accounts its left margin/border/padding when the wrapper opens, but `finish_inline` appends the final right padding/border/margin after child text has already been selected for the line. The text planner therefore does not reserve the closing edge before committing the last word. A last word can fit by itself and then overflow once the wrapper closes, where a conforming formatter would often break before that word.

This is a semantic limitation of the current inline formatting subset, not the same arithmetic bug as the image predicate. After the image blocker is fixed, make closing-edge participation in line fitting the next layout-correctness target. Preserve shaped-cluster boundaries and bidi source ranges; do not solve it by post-hoc clipping or moving already-selected text without replanning.

Add tests for:

- a final right padding/border/margin that forces the last word to the next line;
- nested inline wrappers with both opening and closing edges;
- a wrapper split across multiple lines (left edge only first fragment, right edge only final fragment);
- mixed bidi/shaped text and an inline image near the closing edge;
- zero-width and overlong/unbreakable progress.

Only benchmark after semantics are correct.

---

## Review corrections already pushed

### `9762a10` — transient layout memory contract

`RenderOutputMemoryStats::peak_layout_scratch_bytes` previously read like a total peak layout-scratch measurement. In fact `LayoutOutput` currently instruments only table-grid, active-inline-context and pending-image-alignment vector buffers. The review commit documents that exact scope and explicitly excludes Unicode/text-planning scratch, the layout event vector, block/table traversal stacks, allocator metadata and other pass-scoped storage. No runtime behavior changed.

Do not rename a partial sum into a stronger claim. If full transient instrumentation is added later, keep it cold-path/low-overhead and account each buffer once.

### `7f71d75` — repository-wide documentation drift

The review aligned README, roadmap, architecture, performance/testing and evidence with the actual PR #10 implementation. Important corrections include:

- active-formatting reconstruction now exists as a bounded subset; the adoption agency algorithm and remaining reconstruction/insertion-mode rules do not;
- inline image horizontal margins/padding/borders and image `vertical-align: baseline|top|bottom` exist in the CPU layout slice;
- inline solid borders are no longer described as absent;
- `PageResourceOwner` exists as a bounded handoff for bytes supplied by a caller, but networking/URL loading/production execution still do not;
- `acro-profile` is an accounting/policy ledger, not tab ownership or resource eviction;
- immutable image snapshots share decoded pixel `Arc`s but clone source-name map/key metadata per snapshot;
- selected layout scratch is not total transient layout memory;
- checked-in native pixels predate the later PR #10 border/inline/percentage/resource/profile work.

### `65fc3e1` — historical baseline provenance

`docs/evidence/inline-baseline-contract.md` still called a much earlier 55-test/native-smoke result the “current branch.” The review scopes those results to the historical shared-baseline integration head and states explicitly that PR #10 needs a fresh successful native run before making new pixel claims.

---

## Performance and memory review findings

### Page-resource ownership

`PageResourceOwner` is intentionally bounded:

- at most 64 accepted image requests per navigation;
- at most 16 MiB encoded bytes per image and 32 MiB queued plus active encoded bytes through an RAII reservation shared across generations;
- at most two outstanding decode leases, including completed-but-unpublished work;
- current immutable image collection remains under the decoder's per-image/dimension and 32 MiB aggregate decoded-pixel bounds;
- stale/cross-owner generations cannot publish into the current navigation;
- navigation changes cancel queued/current work, while already-issued stale leases keep their byte/concurrency reservation until the worker drops/publishes them, so navigation cannot bypass backpressure.

Two bounded policy caveats should be kept explicit:

1. dropping/requeueing a source can consume another entry from the 64 accepted-request count; future retry semantics belong with the loader rather than being inferred from this substrate;
2. a failed decode remains a resolved request unless a future loader defines retry behavior.

### Immutable image snapshots

Existing image records share decoded pixel backing through `Arc`, which is good. The snapshot currently clones the `HashMap<Box<str>, ImageResourceId>` source index, so a history of retained snapshots can duplicate bounded source keys/table metadata even though pixels are shared. Old snapshots retained by scenes are also separate owners outside the current page owner's single-snapshot decoded-pixel bound.

Do not claim incremental publication is allocation-free. Before optimizing, add a retained-snapshot history measurement (1, 8, 32, 64 publications; current plus retained old snapshots) and distinguish pixel bytes from map/key/container overhead. A persistent/shared index is attractive only if it preserves immutable lookup and ID lifetime without unbounded structural sharing.

### Active-formatting parser cost

The three-equivalent-entry Noah's Ark rule bounds one duplicate pattern but does not bound total active-formatting-list length. Adding an entry scans the current marker scope and compares attributes; a long run of distinct formatting elements/attribute sets can produce increasing parser work. This is a robustness/performance hardening target, not a proven tree-correctness failure.

Before broad adoption-agency work, add a deterministic adversarial timing/capacity corpus across increasing distinct formatting-list lengths. Optimize only if measurement demonstrates the need and the design preserves exact parser semantics without permanent per-DOM-node overhead.

### Profile ledger

The lifecycle arithmetic is coherent: Active/Background retain all page categories, Suspended retains DOM/session, Discarded retains session metadata, and shared font/GPU values are profile-wide. But state changes do not free memory by themselves. Future application wiring must actually cancel/drop page resources and trim shared caches, then update the ledger from post-release measurements.

The recorded 1/10/50-tab scenario is structural accounting over identical snapshots, not process RSS, allocator, driver or real multi-tab runtime evidence.

---

## Final pre-merge verification required

After the inline-image fit blocker is fixed and its regression added, run on the final PR #10 head:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh

CARGO_NET_OFFLINE=true cargo test -p acro-dom
CARGO_NET_OFFLINE=true cargo test -p acro-html
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-text
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-paint
CARGO_NET_OFFLINE=true cargo test -p acro-image
CARGO_NET_OFFLINE=true cargo test -p acro-engine
CARGO_NET_OFFLINE=true cargo test -p acro-scene
CARGO_NET_OFFLINE=true cargo test -p acro-profile

CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout
CARGO_NET_OFFLINE=true cargo run -p acro-profile --example memory_scenarios

cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
git status --short
```

For the one-line image-fit correction, benchmark changes are not required to accept correctness, but existing inline/table benchmark output should remain sane and fragment/capacity changes must be explained if they differ.

On a working macOS renderer host also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

Ordinary native smoke must not rewrite tracked evidence. If any pixel changes after the image-wrap correction, first determine whether a canonical fixture actually exercises the corrected false-wrap case. Do not regenerate baselines merely to make the test pass.

A LaunchServices/HIServices failure blocks only native-pixel acceptance. It must not stop deterministic platform-neutral correctness, parser, resource or accounting work.

---

## Continuous target after the pre-merge blocker

After the blocker is corrected, keep work rendering-first rather than jumping directly to browser chrome. The next continuous target is:

> Make the current static-page pipeline materially more correct for real HTML/CSS while preserving bounded temporary state, immutable retained resources, zero unnecessary hot-frame work, and clear owned-memory accounting.

Proceed in this order while safe work remains; do not pause for routine reviewer approval.

### Stage 1 — finish inline line-fit correctness

Fix non-replaced closing-edge participation described above. Then broaden the inline model only behind deterministic tests: additional `vertical-align` values where the metric contract is clear, nested decorated inlines, empty decorated inline boxes, and block-in-inline splitting only when its durable representation is understood. Keep traversal iterative and avoid per-character/per-fragment heap objects when reusable vectors suffice.

### Stage 2 — table fidelity with bounded occupancy

Add `rowspan` only with a bounded sparse occupancy representation; never allocate directly from attacker-controlled column/span products. Define row-group scope and height distribution before painting. Then consider intrinsic/min-content table sizing and `col`/`colgroup` participation with explicit complexity bounds and synthetic wide/tall/span-heavy cases.

### Stage 3 — sizing/overflow foundations

Extend percentage/min/max/auto behavior where containing-block definiteness is well-defined. Add overflow clipping and scroll-container ownership only together with hit testing, scroll state and scene clipping so visual and pointer geometry cannot diverge. Do not add a clipping-only visual hack.

### Stage 4 — parser reconstruction hardening

Measure the active-formatting adversarial case first. Then expand reconstruction/insertion modes/adoption-agency behavior in standards-sized increments with exact deterministic malformed cases. Preserve the foster-parent predecessor fast path and compact DOM representation. Add coverage-guided fuzz infrastructure when available, but do not substitute random fuzzing for explicit state-machine tests.

### Stage 5 — page-resource loader integration

Keep the current owner as the bounded decode/publication boundary. When URL/network loading begins, integrate cancellation, response MIME/type checks, backpressure and worker scheduling without copying encoded bodies unnecessarily. Measure retained old snapshot metadata and consider sharing the source index only after evidence. Do not turn decoder jobs into unbounded detached tasks.

### Stage 6 — real memory-pressure lifecycle

Before introducing a large browser shell, connect a minimal tab/session owner to actual resources so Active→Background→Suspended→Discarded transitions can cancel jobs/drop derived data/trim renderer resources and be measured. Add allocator/RSS observations and repeated suspend/restore/discard cycles. Keep shared renderer/font resources global in accounting and avoid multiplying them by tab count.

### Stage 7 — browser application shell

Only after the release/restore contracts above are testable, add deterministic tab identity/session transitions above the document engine, then chrome/navigation/history/bookmark/settings pieces in independent modules. Browser chrome must not use the web DOM.

---

## Decision defaults — avoid agent/reviewer back-and-forth

Use these defaults without asking the human/reviewer unless genuinely blocked:

1. **Correctness before compatibility breadth.** Fix a demonstrated geometry/parser/ownership defect before adding another feature.
2. **Smallest durable design.** Extend existing boundaries rather than add a parallel special-case path.
3. **Bound untrusted dimensions.** Never size storage directly from attacker-controlled spans, dimensions, selector depth, encoded body size or tab count without an explicit policy.
4. **Measure performance work.** Do not add complexity solely because it appears faster; benchmark representative before/after workloads.
5. **Keep hot paths allocation-disciplined.** Reuse pass scratch and retained GPU buffers where practical; diagnostics may allocate only on cold paths and must say so.
6. **Do not weaken tests.** When a regression exposes an implementation bug, fix the implementation; update a fixture/golden only after proving the semantic change is intended.
7. **Prefer fewer copies when semantics are equal.** Especially encoded bytes, decoded pixels, shaped text, source maps and scene resources.
8. **Keep ownership explicit.** Distinguish current owner bytes, old immutable snapshots, renderer copies, allocator/RSS and driver memory.
9. **One concern per commit.** Run the most focused deterministic test after each concern, then the aggregate local gate at the end.
10. **No hosted CI, no unrequested PR, no merge.** The human owns merge decisions.
11. **macOS-only runtime claims.** CPU contracts are portable; native renderer evidence is only claimed where actually executed.
12. **Continue while safe work remains.** A native-capture failure is not a reason to ask what to do next.

Ask the human only for an external credential/service blocker, an irreversible product/legal decision, destructive history operation, or a runtime claim that cannot be established in the available environment and is itself required for acceptance.

## Permanent invariants

- Engine/DOM/style/layout/paint remain platform-independent and safe Rust.
- GPU/platform layers do not own DOM/CSS objects; a retained scene remains renderable after `Document` drop.
- Untrusted tree depth uses explicit heap work stacks rather than native recursion.
- Resource IDs are meaningful only with their immutable owning collection/generation.
- Caches/queues/worker leases have hard bounds and a real release path.
- Unchanged frames do not trigger avoidable scene rebuilds, text processing or bulk uploads; scroll stays transform-only when content is unchanged.
- CSS coordinates and physical backing pixels remain separate.
- Browser/tab lifecycle accounting distinguishes per-tab CPU owners from global font/GPU resources.
- Tests never silently overwrite expected output.
- `.github/workflows/` remains absent without explicit human authorization.
- Every stop updates this handover with the exact stop reason, verification boundary and next executable action.

## Why this review stops

The review itself is complete: the PR's code paths, ownership/performance/memory boundaries and documentation were audited, and all safe reviewer-side documentation/accounting corrections were committed. One concrete layout defect remains and is specified above with an exact one-line semantic correction and deterministic regression shape.

The reviewer did not apply that source edit only because the available integration lacked a patch-style write/local checkout and the affected source file is about 210 KiB; replacing the entire file through a chat-generated blob would not satisfy Acrolium's before/after proof discipline. This is a tooling boundary, not an architecture question and not a request for human design input.

**Next action: fix and test the inline-image wrap predicate on this PR branch, run the final platform-neutral gates, then let the human perform final review/merge.**
