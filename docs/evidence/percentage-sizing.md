# Definite containing-block percentage sizing

## Scope and contract

This slice adds `width`, `min-width`, and `max-width` percentages for normal-flow block boxes and
replaced images when layout has a finite containing-block content width. The root basis is the
viewport width; nested block and table-cell content widths become the basis for their descendants.
The values remain percentages in computed style and are resolved in the active layout pass.

Block width percentages select the content width before padding and used border widths are added.
Min/max constraints resolve against the same containing width and constrain that content width;
the existing minimum-wins rule applies when the resolved minimum exceeds the maximum. Replaced
images resolve percentage width and width constraints against the containing content width before
the existing intrinsic-ratio sizing path runs.

`width:auto` and `height:auto` are accepted explicitly. For normal-flow blocks, width auto keeps the
existing fill-available behavior after margins, padding, and borders. For replaced images, explicit
CSS auto ignores the HTML width/height hint and uses intrinsic or existing fallback dimensions.
Without an author CSS dimension, HTML dimension attributes and intrinsic sizing retain their prior
behavior.

Resolution rejects non-finite f32 used sizes. An unrepresentable specified width falls through to
the existing auto-size path (fill-available for blocks, intrinsic/fallback sizing for images); an
unrepresentable minimum is ignored and an unrepresentable maximum is treated as unbounded. This
prevents invalid coordinates without allocating based on the value.

The behavior follows the CSS 2.2 containing-block percentage-width and min/max-width rules
([width and normal-flow sizing](https://www.w3.org/TR/CSS22/visudet.html#the-width-property),
[minimum and maximum widths](https://www.w3.org/TR/CSS22/visudet.html#min-max-widths)). The engine
does not implement percentage `height`, `min-height`, or `max-height`; CSS 2.2 resolves percentage
height only when its containing-block height is explicitly definite ([height](https://www.w3.org/TR/CSS22/visudet.html#the-height-property)).

## Before and after

Before this slice, nonzero percentages for dimensions were rejected by the CSS parser, and explicit
`width:auto`/`height:auto` did not participate in cascade. Block elements already used an implicit
auto width that filled their available content width. Replaced images already used HTML dimension
attributes, intrinsic dimensions/ratio, or the 300×150 fallback.

After this slice, computed style preserves width percentages and explicit auto state; layout resolves
them only at the known containing-width boundary. The new deterministic tests verify nested block
content-width resolution, min/max clamping, border/padding box geometry, explicit block auto after a
prior width declaration, replaced percentage sizing with intrinsic ratio, CSS auto overriding HTML
dimension hints, non-inheritance, and overflow-safe resolution. The pre-existing fixed-pixel,
intrinsic-image, table, and visible-overflow tests remain in place.

The render trace's `ComputedStyle` debug representation now shows the percentage-capable width type,
the explicit-auto flags, and a tagged zero min-width. Removing only the two new default-false flags
and converting `Length(0.0)` back to the old `0.0` representation made the generated trace match
the previous fixture byte-for-byte across all 99 lines. The checked-in fixture was then refreshed
with the new debug representation; paint-command count remains 18 and layout geometry is unchanged.

`ComputedStyle` measures 140 bytes on the current arm64 target, up from 132 bytes before this slice.
The percentage representation and explicit-auto flags add 8 bytes per stored style on that target.
This is not a cross-platform layout guarantee or a total-memory measurement. Width resolution adds
no scratch vector or allocation. No speedup is claimed.

## Layout benchmark comparison

`unicode_layout` was run twice at Stage 3 commit `8459610f6f3a281f98b824c7523be9ca6e97562f`
and twice with the Stage 4 changes. The before source was a clean archive of that commit. Each source
tree used its own fresh `CARGO_TARGET_DIR`; the initial comparison that reused one target directory
was discarded because Cargo artifact reuse could not be ruled out. The benchmark performs two
warmups, then takes seven medians from repeated integrated layouts, with a fixed unshaped measurer.
All displayed fragment counts were identical before and after.

| Workload | Stage 3 run 1 / 2 (µs/layout) | Stage 4 run 1 / 2 (µs/layout) |
| --- | ---: | ---: |
| Latin, 4 KiB | 470.871 / 472.164 | 467.789 / 471.993 |
| Mixed bidi, 64 KiB | 10,915.000 / 10,983.505 | 10,988.411 / 10,880.791 |
| Center aligned, 64 KiB | 9,742.119 / 10,009.224 | 9,937.828 / 9,987.078 |
| Relative blocks, depth 256 | 68.937 / 69.062 | 69.187 / 69.375 |
| Relative blocks, depth 1,024 | 1,083.583 / 1,130.625 | 1,134.187 / 1,114.083 |

The paired medians stayed close to their before runs; the direction of the small depth-1,024
relative-position difference changed between runs. This is observational evidence for the existing
layout workload, not a performance threshold or a speedup claim. The benchmark exercises automatic
and pixel widths rather than percentage-heavy documents; percentage behavior is established by the
deterministic sizing tests above.

The runs used macOS 14.7.1 arm64, `rustc 1.95.0 (59807616e 2026-04-14)`, the release benchmark
profile, and separate target directories for the before and after source trees.

## Deliberate limits

- Percentage heights and percentage min/max heights remain ignored.
- Width constraints on non-replaced inline elements remain ignored.
- Table cell width/min/max sizing is unchanged; current cells receive the table grid's assigned
  equal column width.
- Auto margins, floats, flex/grid, intrinsic table sizing, and general positioned containing blocks
  are not part of this slice.
- Overflow remains visible and contributes to page extent. Clipping and scroll-container ownership
  still require coherent scene hit-testing and scroll state.
- No fresh native screenshot or pixel comparison was captured. Layout geometry and CPU traces are
  the evidence for this change; the prior native launcher failure was `NSOSStatusErrorDomain -10822`.

## Verification record

Focused checks run during implementation:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo run -p acro-style --example style_size_probe
```

The style-size probe printed `ComputedStyle bytes: 140` and was removed after measurement. The
focused `acro-style` and `acro-layout` suites passed during implementation. Then
`CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the workspace checks, including unit/doc
tests, clippy and the no-hosted-CI assertion. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`,
`cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` also passed. The
two-run benchmark comparison above completed successfully. Native pixels were not captured as
stated above.
