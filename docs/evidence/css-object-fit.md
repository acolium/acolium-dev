# CSS object-fit evidence

## Target

Support a bounded CSS Images Level 3 `object-fit` subset for decoded raster `<img>` elements while preserving the element's used dimensions, layout contribution and hit target.

## Supported behavior and limits

`object-fit` is non-inherited and defaults to `fill`. The parser accepts `fill`, `contain`, `cover` and `none`. `contain` preserves the decoded image's intrinsic ratio, fits it inside the image fragment's content box and centers it with the initial `object-position` of `50% 50%`. `cover` preserves the ratio and fills the box, passing a centered normalized source rectangle to paint so the image is cropped without changing the destination or hit region. `none` uses the decoded intrinsic dimensions as the object size; paint centers that object, clips its destination to the content box and derives source UVs from the same intersection, preserving its intrinsic scale when only one axis overflows. The element box and image/link hit regions keep their full content-box rectangle. A missing or unresolved image keeps the existing full-box placeholder behavior.

This is limited to decoded raster `<img>` resources. `scale-down`, CSS-wide keywords, non-default `object-position`, backgrounds, SVG and other replaced elements, and clipping image contents to rounded borders are unsupported. No claim of general replaced-element conformance is made.

The contract follows [CSS Images Module Level 3, `object-fit`](https://www.w3.org/TR/css-images-3/#the-object-fit) and its [initial `object-position`](https://www.w3.org/TR/css-images-3/#the-object-position).

## Deterministic evidence

Parser and cascade tests cover the supported values, unsupported-value omission, non-inheritance, author rules, inline declarations and `!important`. Layout uses the 32×16 decoded PNG fixture with an 80×36 content box and verifies that `contain` produces a centered 72×36 object, `cover` produces an 80×40 object, and `none` keeps the 32×16 intrinsic object size while retaining the specified element rectangle. Paint verifies contained placement, the centered cover source rectangle (`v=0.05..0.95`), and both mixed-axis `none` crops (16×24 and 64×8 content boxes) without scaling the uncut axis. Image and link hits preserve the complete element rectangles. The WGPU quad test verifies that normalized source rectangles reach vertex UVs. The default `fill` path retains the existing element-sized image geometry and full source rectangle.

The CPU tests establish the geometry, cascade and UV-vertex contracts. The macOS native render smoke passed all nine checked-in frames and its resource/scroll probes at this revision. The image frame exercises both `cover` and a mixed-axis `none` crop from the 32×16 source; the centered crop retains both of the source's color columns and is visually discriminating. Comparing the old and regenerated 880×1080 frame with the visual-diff skill (threshold 8, same dimensions, no resize or padding, white alpha background) reports 119,864 changed pixels (12.61%), MAE 8.24 and SSIM 0.91484. The difference includes the new fixture row and its expected following-content shift. The cover-only vertical crop remains pixel-identical because the source rows are uniform. Physical input and browser interoperability were not verified.
