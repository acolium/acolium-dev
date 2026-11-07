# Absolute block positioning evidence

## Supported slice

The parser recognizes `position:absolute`, the physical `inset` shorthand, and logical inset
shorthands and longhands under the default horizontal-tb, LTR mapping. The physical shorthand
expands one to four `auto` or supported absolute-length values to `top`, `right`, `bottom`, and
`left` using the standard side-copy mapping; logical shorthands map block start/end to top/bottom
and inline start/end to left/right, and logical longhands map to the corresponding physical side.
Spaced absolute-length `calc()` expressions remain one component. Percentages, `direction` and
`writing-mode` remain unsupported. Style resolution keeps absolute positioning only for ordinary
non-replaced `display:block` elements with finite, nonnegative definite width and height, zero
margins, initial min/max size constraints, and at least one finite length inset per axis: `left` or
`right`, and `top` or `bottom`. When both horizontal insets are finite, `left` wins under the
current LTR-only direction model; when both vertical insets are finite, `top` wins. The element
must be a supported ordinary
block tag and a direct child of its nearest positioned block/flex ancestor, or a direct child of
`html`/`body` when no positioned ancestor exists. A bottom-only inset requires a definite height on
that positioned parent; viewport-root children use the viewport height. Replaced controls,
media/embedded content, table participants and other special layout tags reset to static. This
narrow contract avoids approximating the static-position and ancestor paint-layer rules for
unsupported tree shapes.

Left/top offsets are measured from the positioned ancestor's padding edge. Right/bottom resolve from
the corresponding padding edge minus the inset and the child's border-box size. Both forms include
the parent's existing relative visual translation; viewport-root children use the viewport origin
and dimensions. The absolute box and its descendants lay out at the requested coordinates, but the
parent flow cursor, pending margin, in-flow flags and box size are restored when the box closes.
Absolute flex children do not consume flex-item space. The supported direct absolute siblings paint
after normal direct siblings; paint and scene hit testing use that same order. Visible out-of-flow
extents contribute to the page size, and absolute descendants extend supported block scroll ranges
without changing the scrollport box. The layout stack carries one optional out-of-flow bottom and
one scrollport flag per active block; two counters live on the transient flow state. Right/bottom
edge selection uses a sorted sparse `StyleTree` sidecar, included in `StyleMemoryStats`; it adds no
`ComputedStyle` fields, and static, left/top, and over-constrained documents resolved to left/top
retain no sidecar allocation.

CSS 2.2 defines absolute boxes as out of flow and resolves their offsets against a containing block
([§9.3.1–9.3.2](https://www.w3.org/TR/CSS22/visuren.html#position-props),
[§9.6](https://www.w3.org/TR/CSS22/visuren.html#absolute-positioning)). For a fixed-size absolute
box, its horizontal over-constraint rule favors `left` in LTR ([§10.3.7](https://www.w3.org/TR/CSS22/visudet.html#abs-non-replaced-width)),
and its vertical rule ignores `bottom` when both vertical insets are specified
([§10.6.4](https://www.w3.org/TR/CSS22/visudet.html#abs-non-replaced-height)).
Its stack-level paint model is specified in [§9.9.1](https://www.w3.org/TR/CSS22/visuren.html#z-index).
Acrolium currently assumes LTR because `direction` is unsupported. Its direct sibling order is a
bounded implementation rule, not full stacking-context conformance. Auto/intrinsic sizing,
percentages, margins, non-initial min/max sizing, replaced and table elements, inline positioning,
static intermediaries, general positioned descendants and `z-index` remain unsupported. Fixed positioning has a separate
bounded direct-root subset in [fixed-positioning evidence](fixed-positioning.md), including simple
percentage insets. Absolute/relative percentage insets and sticky positioning remain unsupported.

## Correctness evidence

- `tests/fixtures/absolute-position.html` covers longhand-equivalent left/top and right/bottom
  placement through `inset`, opposing insets through `inset-block`/`inset-inline`, a nested relative
  containing block, margin-collapsing siblings and a following normal-flow sibling.
- `acro-style` tests cover physical one-to-four mapping, logical shorthand one/two-value mapping,
  and all four logical longhand aliases; they also cover repeated second values, `auto`, spaced
  absolute-length `calc()`, atomic invalid-value rejection, source order/`!important`, sparse edge
  metadata and memory accounting, acceptance of the bounded shape, opposing-inset precedence, and
  fallback for bottom-only placement in an auto-height parent.
- `acro-layout` tests cover both padding-edge axes, viewport-root dimensions, relative-parent
  translation, parent flow restoration, visible extents, scroll ranges and exclusion from flex
  sizing.
- `acro-scene` verifies that overlapping text from both a right/bottom and an over-constrained
  left/top absolute child is the topmost hit target, matching paint order.
- The `unicode_layout` benchmark's `--positioning-only` mode compares static, relative and absolute
  layout at nesting depths 4, 16, 64, 256 and 1,024, plus direct-root fixed siblings at the same
  block counts. It measures layout only after parsing and style computation; its output is a
  synthetic workload and does not establish real-page or renderer performance.

## Verification record

The absolute style, layout, scene and engine memory-accounting tests passed, including direct and
nested containing-block geometry on both inset axes, left/top precedence for fixed-size opposing
insets (including in an auto-height parent when `top` wins), normal-flow restoration, flex-item
exclusion, scroll ranges, topmost overlapping text hit order and the trailing-child visual-order
scratch check.
The positioning-only optimized benchmark completed on Rust 1.87.0 on this host. It compares the
same nested tree with 16px definite-height wrappers and one absolute text block; parsing and style
computation are outside the timed region:

| Nesting depth | Left/top µs/layout | Right/bottom µs/layout |
| ---: | ---: | ---: |
| 4 | 2.841 | 2.850 |
| 16 | 5.381 | 5.472 |
| 64 | 15.349 | 15.536 |
| 256 | 88.562 | 89.771 |
| 1,024 | 1,664.500 | 1,662.375 |

These synthetic nested-tree figures are single-run diagnostics, not a general performance claim.
The paired inset modes are close on this fixture; they do not establish page-level or renderer
latency. They guide later profiling if deeply nested absolute content becomes common.
The benchmark does not measure over-constrained declarations. Those cases resolve through the
existing left/top path and add no right/bottom sidecar entries; no timing claim is made for their
style-resolution branch.

The updated deterministic render trace passed `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`. The
full `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh`
gate passed, including workspace tests, examples, doctests, formatting, strict Clippy and the
no-hosted-CI guard. `git diff --check` also passed. The macOS interactive demo compiled and started,
but the desktop reported that the Mac was locked and could not be unlocked automatically; native
visual rendering and physical input therefore remain unverified for this slice.
