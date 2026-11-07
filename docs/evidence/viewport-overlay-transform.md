# Viewport overlay transform evidence

## Contract

Document-scene vertices use the frame's page-zoom and scroll transform. Fixed viewport overlays and viewport feedback must preserve their clip-space positions regardless of document scroll. The WGPU shader applies `position * scale + offset`; the viewport transform therefore uses zero offset and unit scale. The document transform remains derived from `FrameDescriptor`.

## Change

The viewport transform uniform previously used `SceneTransform::zeroed()`. After page zoom added an affine scale to the shader, this collapsed viewport overlay and feedback vertices to the clip-space origin. The renderer now initializes that uniform from `SceneTransform::identity()`.

The follow-up native comparison found a separate 61-pixel glyph-edge delta in the scrolled tall fixture. At unit zoom, the new document offset evaluated the zoom adjustment as `offset + 1 - page_zoom`, which rounded differently from the prior additive transform. Grouping the adjustment as `offset + (1 - page_zoom)` (and the corresponding x adjustment) preserves the original unit-zoom arithmetic while retaining the affine transform at other zoom values. The unit test now checks the exact unit-zoom offsets against the original formula.

## Verification

- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027 cargo +1.87.0 test -p acro-gpu-wgpu --locked` passed all 34 GPU crate tests after the identity-transform fix.
- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027-transformfix ./scripts/check-local.sh` passed workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard after the unit-zoom correction.
- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027-transformfix ./scripts/render-smoke.sh` matched render traces.
- Isolated native captures compared the pre-page-zoom source at `f03308d` with the current renderer. The pre-zoom scrolled tall frame matched its checked-in image exactly; the affine transform produced the same 61 one-level grayscale differences at x=20..85 and y=432..442 seen earlier. A shader-only unit-scale branch did not change those pixels, while grouping the CPU zoom adjustment restored the frame.
- The strict native smoke then passed all nine checked-in RGB baselines in a consistent isolated source copy. Canonical evidence in the repository was unchanged. No baseline was updated.
- A repository-local native attempt was discarded because the script's executable path did not use the external `CARGO_TARGET_DIR`; a default-target retry also encountered stale artifacts whose `acro-layout` metadata disagreed with source. The successful strict result is from a consistent isolated build tree.

The native capture was run on macOS with Metal. No physical pointer, keyboard or clipboard delivery, other-platform runtime, external-site comparison or page-zoomed native pixel capture was performed.
