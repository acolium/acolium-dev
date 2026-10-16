# Adjacent block margin collapse evidence

This slice implements vertical margin collapse between adjacent in-flow block siblings at the same layout depth. The calculation follows the CSS rule that adjoining margins combine the greatest positive value with the most negative value. Parent/child margin collapse, empty-block collapse, clearance, formatting contexts and fragmentation remain unsupported. See [CSS 2.2, section 8.3.1](https://www.w3.org/TR/CSS22/box.html#collapsing-margins).

## Before and after

The deterministic case uses a 10-pixel-high block with `margin-bottom: 20px`, followed by a 10-pixel-high block with `margin-top: 30px`.

- Before: `ExitBlock` added the first bottom margin and the next block added its top margin, so the gap was 50 pixels and the second block began at y=60.
- After: the adjacent margins collapse to 30 pixels, so the gap is 30 pixels and the second block begins at y=40.
- Mixed-sign margins of 20 and -5 pixels collapse to 15 pixels. Margins of -10 and -20 pixels collapse to -20 pixels.
- An intervening inline text run flushes the pending bottom margin instead of collapsing across that content; the fixed-measurer test places the following block at y=76.

The geometry is asserted in `adjacent_block_margins_collapse_and_inline_content_separates_them` in `crates/acro-layout/src/lib.rs`.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-layout` — passed, 25 unit tests and 0 doc tests.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; the trace matched its fixture.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — passed after refreshing the intentional screenshot changes; all nine captures matched exact RGB pixels, and the checked-in evidence was updated.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed after the lint correction; this runs workspace formatting, checks, tests and Clippy, and confirms hosted CI remains absent.
- `cargo fmt --all -- --check` and `git diff --check` — passed after the final whitespace-node adjustment.

The first native comparison against the prior baselines showed the expected vertical shifts. Exact RGB comparison counted changed pixels in `basic-800x600` 23,278/1,920,000 (1.212%), `basic-1000x600` 23,278/2,400,000 (0.970%), `basic-320x480` 23,239/614,400 (3.782%), `links-420x520` 15,465/873,600 (1.770%), `author-css-500x520` 90,845/1,040,000 (8.735%), `images-440x540` 99,265/950,400 (10.445%), `tall-top-320x480` 171,098/614,400 (27.848%), and `tall-scrolled-320x480` 185,419/614,400 (30.179%). `lists-400x500` remained pixel-identical. The basic fixture content height changed from 101.87412 to 93.87412 logical pixels; the tall fixture changed from 1000.61487 to 872.615. No text fragments or scene commands were added or removed in the basic fixture. These changes are captured in the refreshed files under `docs/evidence/native-render/`.

This is a layout correctness change. No performance improvement is claimed or measured.
