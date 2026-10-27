# CSS object-fit evidence

## Target

Support a bounded CSS Images Level 3 `object-fit` subset for decoded raster `<img>` elements while preserving the element's used dimensions, layout contribution and hit target.

## Supported behavior and limits

`object-fit` is non-inherited and defaults to `fill`. The parser accepts `fill`, `contain` and `cover`. `contain` preserves the decoded image's intrinsic ratio, fits it inside the image fragment's content box and centers it with the initial `object-position` of `50% 50%`. `cover` preserves the ratio and fills the box, passing a centered normalized source rectangle to paint so the image is cropped without changing the destination or hit region. The element box and image/link hit regions keep their full content-box rectangle. A missing or unresolved image keeps the existing full-box placeholder behavior.

This is limited to decoded raster `<img>` resources. `none`, `scale-down`, CSS-wide keywords, non-default `object-position`, backgrounds, SVG and other replaced elements, and clipping image contents to rounded borders are unsupported. No claim of general replaced-element conformance is made.

The contract follows [CSS Images Module Level 3, `object-fit`](https://www.w3.org/TR/css-images-3/#the-object-fit) and its [initial `object-position`](https://www.w3.org/TR/css-images-3/#the-object-position).

## Deterministic evidence

Parser and cascade tests cover the supported values, unsupported-value omission, non-inheritance, author rules, inline declarations and `!important`. Layout uses the 32×16 decoded PNG fixture with an 80×36 content box and verifies that `contain` produces a centered 72×36 object and `cover` produces an 80×40 object while retaining the 80×36 element rectangle. Paint verifies the contained destination geometry and the centered cover source rectangle (`v=0.05..0.95`) while preserving the complete element rectangle for image and link hits. The WGPU quad test verifies that the source rectangle reaches vertex UVs. The default `fill` path retains the existing element-sized image geometry and full source rectangle.

The CPU tests establish the geometry, cascade and UV-vertex contracts. The macOS native render smoke passed all nine checked-in frames and its resource/scroll probes at this revision. The image fixture now exercises `cover`, but its 32×16 source has identical rows, so the 80×36 centered vertical crop is pixel-identical to the previous frame; the capture checks renderer integration and unchanged output, not a visibly discriminating crop. Physical input and browser interoperability were not verified.
