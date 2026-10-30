# Absolute block positioning evidence

## Supported slice

The parser recognizes `position:absolute`. Style resolution keeps it only for ordinary
non-replaced `display:block` elements with finite, nonnegative definite width and height, required
`left` and `top` lengths, `right` and `bottom` set to `auto`, zero margins, and initial min/max size
constraints. The element must be a supported ordinary block tag and a direct child of its nearest
positioned block/flex ancestor, or a direct child of `html`/`body` when no positioned ancestor
exists. Replaced controls, media/embedded content, table participants and other special layout tags
reset to static. This narrow contract avoids approximating the static-position and ancestor
paint-layer rules for unsupported tree shapes.

Offsets are measured from the positioned ancestor's padding edge and include its existing relative
visual translation. With no positioned ancestor, the viewport origin is used. The absolute box and
its descendants lay out at the requested coordinates, but the parent flow cursor, pending margin,
in-flow flags and box size are restored when the box closes. Absolute flex children do not consume
flex-item space. The supported direct absolute siblings paint after normal direct siblings; paint
and scene hit testing use that same order. Visible out-of-flow extents contribute to the page size,
and absolute descendants extend supported block scroll ranges without changing the scrollport box.
The layout stack carries one optional out-of-flow bottom and one scrollport flag per active block;
two counters live on the transient flow state. No per-node DOM or computed-style storage was added
for the layout behavior.

CSS 2.2 defines absolute boxes as out of flow and resolves their offsets against a containing block
([§9.3.1–9.3.2](https://www.w3.org/TR/CSS22/visuren.html#position-props),
[§9.6](https://www.w3.org/TR/CSS22/visuren.html#absolute-positioning)). Its stack-level paint
model is specified in [§9.9.1](https://www.w3.org/TR/CSS22/visuren.html#z-index). Acrolium's direct
sibling order is a bounded implementation rule, not full stacking-context conformance. `right`,
`bottom`, auto/intrinsic sizing, percentages, margins, min/max sizing, replaced and table elements,
inline positioning, static intermediaries, general positioned descendants, `z-index`, fixed and
sticky positioning remain unsupported.

## Correctness evidence

- `tests/fixtures/absolute-position.html` covers a positioned parent with an absolute child among
  margin-collapsing siblings, a nested relative containing block, and a following normal-flow
  sibling.
- `acro-style` tests cover parsing and cascade plus acceptance of the bounded shape and rejection
  of auto-size, margin, unsupported parent and nested static-intermediary cases.
- `acro-layout` tests cover padding-edge coordinates, relative-parent translation, normal-flow
  restoration, parent sizing, page extents, scroll ranges and exclusion from flex sizing.
- `acro-scene` verifies that overlapping text from the direct absolute child is the topmost hit
  target, matching its paint order.
- The `unicode_layout` benchmark's `--positioning-only` mode compares static, relative and absolute
  layout at nesting depths 4, 16, 64, 256 and 1,024. It measures layout only after parsing and
  style computation; its output is a synthetic workload and does not establish real-page or
  renderer performance.

## Verification record

The absolute style, layout and scene tests passed, including direct and nested containing-block
geometry, normal-flow restoration, flex-item exclusion, scroll ranges, topmost overlapping text hit
order and the trailing-child visual-order scratch check. The positioning-only optimized benchmark
completed on Rust 1.87.0 on this host:

| Nesting depth | Relative median µs/layout | Absolute median µs/layout |
| ---: | ---: | ---: |
| 4 | 2.685 | 2.868 |
| 16 | 5.143 | 5.614 |
| 64 | 15.255 | 18.802 |
| 256 | 88.958 | 137.916 |
| 1,024 | 1,666.229 | 3,162.521 |

These synthetic nested-tree figures include one additional absolute block and text leaf; they are
single-run diagnostics rather than a general performance claim. They show higher cost in the
deepest absolute case and should guide a later targeted profile if deeply nested absolute content
becomes common. Parsing and style computation are outside the timed region.

The new deterministic render trace passed `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`. The
full `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh`
gate passed, including workspace tests, examples, doctests, formatting, strict Clippy and the
no-hosted-CI guard. `git diff --check` also passed. The macOS interactive demo compiled and started,
but the desktop reported that the Mac was locked and could not be unlocked automatically; native
visual rendering and physical input therefore remain unverified for this slice.
