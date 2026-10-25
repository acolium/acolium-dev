# CSS border-radius evidence

## Target

Support a bounded circular-radius subset of CSS Backgrounds and Borders Level 3 from declarations through layout, painting, clipping and box hit testing. The `border-radius` shorthand accepts one to four finite nonnegative `px` lengths or unitless zero and expands them in top-left, top-right, bottom-right, bottom-left order. Each of the four per-corner longhands accepts one such value. Radii are non-inherited and default to zero. Corner pairs are proportionally reduced when they would overlap. Solid border inner corners subtract the widths of their adjacent edges.

## Supported behavior and limits

Rounded backgrounds and solid border rings apply to boxes whose computed `overflow` is `visible`. The same normalized outer border shape determines box hit testing. Overflow boxes carry a rounded padding-edge clip through layout, painting, retained scene and pointer hit testing. In Acrolium's supported left-to-right inline flow, wrapped inline boxes curve only the first fragment's start corners and the final fragment's end corners; fragment boundaries remain square under the default `box-decoration-break: slice` behavior. Replaced-image contents remain square outside ancestor overflow clipping. The WGPU renderer tessellates each rounded corner with at most 32 line segments and respects the existing one-million-vertex frame limit.

Percentages, slash-separated elliptical radii, paired per-corner longhand values, replaced-image cropping, and RTL inline fragment progression remain unsupported. See [CSS Fragmentation Module Level 3, `box-decoration-break: slice`](https://www.w3.org/TR/css-break-3/#valdef-box-decoration-break-slice) and [CSS Backgrounds and Borders Module Level 3, corner clipping](https://www.w3.org/TR/css-backgrounds-3/#corner-clipping).

## Verification

The parser and cascade tests cover one-to-four shorthand expansion, single-value corner longhands, accepted and rejected syntax, priority and non-inheritance. Geometry tests cover per-corner normalization, asymmetric inner border radii, selective rounded corners and rounded containment. Layout, paint and scene tests check distinct corner values, rounded padding-edge clips, wrapped inline corner masks and shared paint/hit shape. GPU unit tests check tessellation bounds and reject a rounded mesh that would exceed the frame vertex limit without appending partial geometry.

The author-CSS fixture keeps the panel's former outer dimensions and text position while adding nonuniform solid borders and a rounded background. Native rendering passed all nine frame/resource checks, and the author-CSS RGB baseline was updated. Compared with the previous 1000×1040 capture, the pixel diff is `similar`: 10,657 changed pixels (1.0247%), MAE 1.6124, SSIM 0.98052, edge F1 0.96671 and changed-edge ratio 0.3631%. With per-channel threshold 3, strict size matching, no resizing or padding, and white alpha compositing, all changed pixels fall in `[24,224,712,352]` (exclusive coordinates). The report and visual artifacts are in [`css-border-radius-diff`](native-render/css-border-radius-diff/). On the four-corner implementation, a fresh native capture pass matched all nine canonical RGB baselines and left tracked native evidence unchanged. The fixture still exercises a uniform radius, so distinct-corner painting is established by deterministic layout and paint tests rather than native pixels.

The frame now contains 50 paint commands and 4 draw calls (previously 49 and 4), uses 58,968 vertex-buffer bytes (previously 48,816), and uploads 83,168 bytes (previously 73,016). Accounted GPU capacity remains 8,419,968 bytes because the existing vertex buffer had room. These single-fixture counts describe this capture; they are not a general performance result. Pixel verification does not establish native pointer or keyboard delivery.

Reference: [CSS Backgrounds and Borders Module Level 3, corner shaping](https://www.w3.org/TR/css-backgrounds-3/#corner-shaping).
