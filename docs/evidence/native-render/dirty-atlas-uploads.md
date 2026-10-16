# Dirty glyph-atlas upload evidence

## Scope

The WGPU renderer previously uploaded the atlas rectangle from `(0, 0)` through the maximum used width and height whenever any glyph was rasterized. The updated uploader groups newly rasterized glyphs by packing row and uploads only each dirty row span, including a one-texel gutter for linear-filter sampling. `WgpuFrameMetrics` distinguishes dirty glyph texels, uploaded region count and actual atlas bytes transferred.

## Measurement

The before sample was captured on the same branch and native fixtures immediately before changing the uploader. It used the prior used-rectangle upload path. The after sample used dirty-row uploads. Each value is one local macOS Metal capture; the existing smoke validator compared all nine resulting frames with the checked-in PNGs and reported exact matches with tracked evidence unchanged.

| Capture | Dirty glyph texels | Before atlas upload | After atlas upload | Bytes avoided | Upload regions |
| --- | ---: | ---: | ---: | ---: | ---: |
| `basic-800x600` | 13,925 | 27,236 | 27,236 | 0 | 1 |
| `tall-top-320x480` | 14,521 | 57,454 | 29,026 | 28,428 (49.5%) | 1 |
| `author-css-500x520` | 14,359 | 50,232 | 24,200 | 26,032 (51.8%) | 1 |

The complete native frame upload fell by the same avoided atlas bytes: 317,518 to 289,090 bytes for `tall-top-320x480`, and 86,088 to 60,056 bytes for `author-css-500x520`. The basic frame used a single packing row already, so its upload did not shrink. After trimming and restoring the author-CSS scene, the renderer reported 18,215 dirty glyph texels and uploaded 33,160 atlas bytes; the restored pixels matched the pre-trim capture.

The measured captures each used one upload region, so this sample demonstrates transfer reduction without additional per-glyph queue writes. A deterministic atlas test separately forces a packing-row wrap and verifies that it produces distinct upload regions. Timing values are single-run observations, not thresholds or a CPU performance claim; GPU execution time, driver staging cost and allocator/RSS impact were not measured.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu dirty_upload_regions` passed both row-merging and row-wrap tests.
- `CARGO_NET_OFFLINE=true cargo test -p acro-gpu-wgpu` passed all GPU crate tests.
- `CARGO_NET_OFFLINE=true cargo build -p acro-platform-macos --example native_render` succeeded.
- The native example executable ran against Metal. The `.app` launcher path remains separately known to fail with LaunchServices error `NSOSStatusErrorDomain -10822`.
- The Python validator embedded in `scripts/native-render-smoke.sh` passed nine exact visual baselines and confirmed tracked evidence was unchanged.

Native captures and their metadata are generated under ignored `target/native-captures/`; the table above preserves the reviewable before/after counters without adding generated images to the repository.
