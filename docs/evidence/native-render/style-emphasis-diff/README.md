# `<strong>` visual comparison

Compared `basic-800x600-pre-emphasis.png` against the current `basic-800x600.png`, both captured at 1600×1200 physical pixels and scale factor 2. The only fixture style change is that `flows` is inside `<strong>` and now selects the bold system sans-serif face.

The general-render comparison reports `4,429 / 1,920,000` changed pixels (`0.230677%`), MAE `0.2456`, SSIM `0.996178`, edge F1 `0.962717`, and edge changed ratio `0.080625%`. All detected pixel-difference regions fall on the text line containing `flows`; no page-background area changes. The top-level report preserves the inputs' SHA-256 digests, default `pad` size policy (no padding was needed), white alpha background, `diff_threshold=8`, region data and generated artifacts.

- [Full machine-readable report](report.json)
- [Overlay](visual_diff_overlay.png)
- [Heatmap](visual_diff_heatmap.png)
- [Signed residual](visual_diff_signed_residual.png)
- [Edge overlay](visual_diff_edge_overlay.png)

The comparison supports the intended localized visual change. The pixel and edge metrics are image differences, not text recognition.
