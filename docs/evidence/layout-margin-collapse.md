# Adjacent block margin collapse evidence

This layout subset implements vertical margin collapse between adjacent in-flow block siblings, eligible parent/child edges, and empty blocks. A `MarginStrut` retains the greatest positive and most negative component across the entire adjoining chain instead of reducing each pair to one number. A nonzero `min-height` prevents the supported parent/last-child bottom edge from collapsing; parent/first-child top margins may still collapse. The remaining model assumes zero borders and excludes clearance, new block formatting contexts, fragmentation, and root-element margin collapse. See [CSS 2.2, section 8.3.1](https://www.w3.org/TR/CSS22/box.html#collapsing-margins).

## Before and after

The original deterministic case uses a 10-pixel-high block with `margin-bottom: 20px`, followed by a 10-pixel-high block with `margin-top: 30px`.

- Before the feature: the two margins were added, so the gap was 50 pixels and the second block began at y=60.
- After adjacent-sibling collapse: the gap is 30 pixels and the second block begins at y=40.
- Positive-first mixed signs `20` and `-5` collapse to `15` pixels; two negatives `-10` and `-20` collapse to `-20` pixels.
- PR #5 review found the first mixed-sign implementation was asymmetric: `-5` followed by `20` incorrectly produced `0`. Review commit `da2a66ac1a00a0b5c2ae10ca7b58ba00d1c9e3c5` makes the calculation order-independent and adds the reverse-order regression, which must also produce `15`.
- An intervening inline text run flushes the pending bottom margin instead of collapsing across that content; the fixed-measurer test places the following block at y=76.

The geometry is asserted in `adjacent_block_margins_collapse_and_inline_content_separates_them` in `crates/acro-layout/src/lib.rs`.

## Parent/child and empty-block cases

`parent_child_top_margins_collapse_only_when_adjoining`, `parent_bottom_margin_collapses_with_its_last_block_child`, `empty_block_margins_collapse_through_nested_margin_chains`, and `block_images_share_parent_and_sibling_margin_collapse` cover the added flow boundaries:

- A parent top margin of 20 and first-child top margin of 30 place both boxes at y=30. Parent top padding of 4 prevents that collapse; with parent y=20 and child top margin 30, the child begins at y=54.
- A preceding 16-pixel inline line separates a later child top margin; the child starts 46 pixels below the parent top (line height plus 30-pixel margin).
- An auto-height parent without bottom padding collapses its bottom margin with its last block child's bottom margin. A 30-pixel child margin, 20-pixel parent margin and 5-pixel following margin produce a 30-pixel gap. Four pixels of parent bottom padding keep the child margin inside the parent; the parent height becomes 44 and the following block begins at y=64.
- Empty blocks collapse their top and bottom margins through themselves. The chain `20, -10, -15, 5` resolves to 5 pixels because the strut preserves the 20-pixel positive and -15-pixel negative extrema. A nested empty child also propagates through its parent top/bottom margin chain.
- Root-element margins stay separate from child margins; `root_element_margins_do_not_collapse_with_children` pins that exception.
- Whitespace-only text and an empty inline element do not separate adjoining margins. Non-whitespace inline text, `<br>` and inline images do.
- A block-level image participates as an in-flow block child, including top collapse with its parent and bottom collapse with following siblings.

The main deterministic trace changes only the body box geometry: its origin moves from y=0 to y=12 and its height from 104.8 to 92.8. Its first block child already began at y=12; the trace therefore confirms that the parent and child now share the collapsed top edge without moving that child. The tracked trace fixture records this one intentional delta.

The layout flow now keeps a `Vec<BlockContext>` whose live length is the active block nesting depth. It is dropped at the end of each layout pass; allocator overhead and retained capacity are not separately measured. This is not a performance claim.

The current native capture attempt did not reach capture: `open -n -W` returned `NSOSStatusErrorDomain -10822` (`kLSServerCommunicationErr`). No canonical native image was updated, and pixel equivalence for this head remains unverified. The deterministic geometry tests and trace are the current behavior evidence; native verification should be retried before treating the visual result as verified.

## Verification history and final-head requirement

Before the review correction, the author ran:

- `CARGO_NET_OFFLINE=true cargo test -p acro-layout` — passed, 25 unit tests and 0 doc tests at that head.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; the trace matched its fixture.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — passed after refreshing the intentional screenshot changes; all nine captures matched exact RGB pixels.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed at that head.
- `cargo fmt --all -- --check` and `git diff --check` — passed at that head.

The PR #5 review environment that produced `da2a66a` does not have Cargo/Rust/macOS runtime access, so those historical results are **not** claimed for the new final head. The reverse-order unit case is deterministic and source-reviewed; run `cargo test -p acro-layout`, the local smoke scripts, formatting and diff checks before merge.

The first native comparison for the original margin-collapse feature showed expected vertical shifts. Exact RGB comparison counted changed pixels in `basic-800x600` 23,278/1,920,000 (1.212%), `basic-1000x600` 23,278/2,400,000 (0.970%), `basic-320x480` 23,239/614,400 (3.782%), `links-420x520` 15,465/873,600 (1.770%), `author-css-500x520` 90,845/1,040,000 (8.735%), `images-440x540` 99,265/950,400 (10.445%), `tall-top-320x480` 171,098/614,400 (27.848%), and `tall-scrolled-320x480` 185,419/614,400 (30.179%). `lists-400x500` remained pixel-identical. The basic fixture content height changed from 101.87412 to 93.87412 logical pixels; the tall fixture changed from 1000.61487 to 872.615. No text fragments or scene commands were added or removed in the basic fixture.

The reverse-order review correction should not alter those canonical fixtures unless one contains a negative-first mixed-sign adjacent pair. If final native smoke changes any tracked pixel unexpectedly, investigate rather than refreshing the baseline automatically.

This is a layout correctness change. No performance improvement is claimed or measured.
