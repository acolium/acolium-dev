# Viewport overlay transform evidence

## Contract

Document-scene vertices use the frame's page-zoom and scroll transform. Fixed viewport overlays and viewport feedback must preserve their clip-space positions regardless of document scroll. The WGPU shader applies `position * scale + offset`; the viewport transform therefore uses zero offset and unit scale. The document transform remains derived from `FrameDescriptor`.

## Change

The viewport transform uniform previously used `SceneTransform::zeroed()`. After page zoom added an affine scale to the shader, this collapsed viewport overlay and feedback vertices to the clip-space origin. The renderer now initializes that uniform from `SceneTransform::identity()`. A unit test applies the transform to representative clip-space positions and confirms they are unchanged. Existing document origin, scroll and page-zoom tests remain in place.

## Verification

- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027 cargo +1.87.0 test -p acro-gpu-wgpu --locked` passed all 34 GPU crate tests.
- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027 ./scripts/check-local.sh` passed workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard.
- `CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/private/tmp/acro-root-check-20261027 ./scripts/render-smoke.sh` matched render traces.
- The ordinary native smoke was run twice from an isolated source copy. Both runs restored the fixed banner and stopped at the `tall-scrolled-320x480` canonical comparison. Eight of nine captures match the checked-in RGB images exactly. The remaining capture differs at 61 grayscale pixels by one channel level within x=20..85 and y=432..442.
- `ACRO_UPDATE_NATIVE_EVIDENCE=1 CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed the full nine-capture renderer invariant suite in an isolated source copy. Its explicit evidence updates stayed in that temporary copy. Comparing those captures against the checked-in images found the same single 61-pixel discrepancy; no canonical evidence was changed in the working checkout.
- A zero-scale parent capture also showed 61 off-by-one grayscale pixels in that same region. Comparing identity and zero-scale captures of the scrolled tall frame showed the transform change affected its top 96 physical rows only. The full renderer invariant suite, including the fixed-band scroll invariant, passed in the isolated update-mode run. The residual scrolled-frame difference predates this change on this host.

The native capture was run on macOS with Metal. No physical pointer, keyboard or clipboard delivery, other-platform runtime, external-site comparison or page-zoomed native pixel capture was performed. The native smoke is not fully green on this host because of the reproducible pre-existing 61-pixel baseline delta.
