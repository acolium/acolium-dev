# Adjacent block margin collapse evidence

This slice implements vertical margin collapse between adjacent in-flow block siblings at the same layout depth. The calculation follows the CSS rule that adjoining margins combine the greatest positive value with the most negative value, independent of which sibling contributes either sign. Parent/child margin collapse, empty-block collapse, clearance, formatting contexts and fragmentation remain unsupported. See [CSS 2.2, section 8.3.1](https://www.w3.org/TR/CSS22/box.html#collapsing-margins).

## Before and after

The original deterministic case uses a 10-pixel-high block with `margin-bottom: 20px`, followed by a 10-pixel-high block with `margin-top: 30px`.

- Before the feature: the two margins were added, so the gap was 50 pixels and the second block began at y=60.
- After adjacent-sibling collapse: the gap is 30 pixels and the second block begins at y=40.
- Positive-first mixed signs `20` and `-5` collapse to `15` pixels; two negatives `-10` and `-20` collapse to `-20` pixels.
- PR #5 review found the first mixed-sign implementation was asymmetric: `-5` followed by `20` incorrectly produced `0`. Review commit `da2a66ac1a00a0b5c2ae10ca7b58ba00d1c9e3c5` makes the calculation order-independent and adds the reverse-order regression, which must also produce `15`.
- An intervening inline text run flushes the pending bottom margin instead of collapsing across that content; the fixed-measurer test places the following block at y=76.

The geometry is asserted in `adjacent_block_margins_collapse_and_inline_content_separates_them` in `crates/acro-layout/src/lib.rs`.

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
